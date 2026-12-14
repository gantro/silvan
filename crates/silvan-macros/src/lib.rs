//! Host-side procedural macro entry points for Silvan templates and assets.
//!
//! Delegate validation and compilation to `silvan-compiler`. Generated code
//! refers to the application-facing facade.

use proc_macro::TokenStream;
mod asset;
mod component;
mod css;
mod html_file;
mod svg;

/// Turn named function parameters into a typed properties struct. Rust checks
/// the field types at each call site, including when the facade is renamed.
#[proc_macro_attribute]
pub fn component(args: TokenStream, item: TokenStream) -> TokenStream {
    component::expand(args.into(), item.into())
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

#[proc_macro]
pub fn expand_css(input: TokenStream) -> TokenStream {
    css::expand(input, false)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}
#[proc_macro]
pub fn expand_css_file(input: TokenStream) -> TokenStream {
    css::expand(input, true)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}
use proc_macro2::TokenStream as Tokens;
use quote::quote;
use silvan_compiler::{Html, SlotExpression};
use silvan_schema::template::{SlotKind, TemplateKind};
use syn::{
    Expr, Path, Result, bracketed,
    parse::{Parse, ParseStream},
    parse_macro_input,
};

struct Input {
    facade: Path,
    html: Html,
}

impl Parse for Input {
    fn parse(input: ParseStream) -> Result<Self> {
        let path;
        bracketed!(path in input);
        Ok(Self {
            facade: path.parse()?,
            html: input.parse()?,
        })
    }
}

fn index(value: Option<usize>) -> Tokens {
    match value {
        Some(i) => quote!(::core::option::Option::Some(#i)),
        None => quote!(::core::option::Option::None),
    }
}

fn is_closure(expr: &Expr) -> bool {
    match expr {
        Expr::Closure(_) => true,
        Expr::Paren(paren) => is_closure(&paren.expr),
        Expr::Group(group) => is_closure(&group.expr),
        _ => false,
    }
}

fn reactive_value(expr: Expr) -> (Tokens, Tokens) {
    if is_closure(&expr) {
        (quote!(let __silvan_read = #expr;), quote!(__silvan_read()))
    } else {
        (quote!(), quote!(#expr))
    }
}

fn boolean_attribute(kind: SlotKind, strings: &[String]) -> bool {
    let SlotKind::Attribute(i) = kind else {
        return false;
    };
    matches!(
        strings[i].as_str(),
        "disabled" | "readonly" | "checked" | "selected"
    )
}

/// Invoked by the facade's html! wrapper, which supplies its hygienic crate path.
#[proc_macro]
pub fn expand_html(input: TokenStream) -> TokenStream {
    let Input { facade, html } = parse_macro_input!(input as Input);
    emit_html(&facade, html).into()
}

fn emit_html(facade: &Path, html: Html) -> Tokens {
    let api = quote!(#facade::__private);
    let strings = &html.strings;
    let nodes = html.nodes.iter().map(|node| {
        let kind = match node.kind {
            TemplateKind::Element(i) => quote!(#api::TemplateKind::Element(#i)),
            TemplateKind::Literal(i) => quote!(#api::TemplateKind::Literal(#i)),
            TemplateKind::BoundText => quote!(#api::TemplateKind::BoundText),
            TemplateKind::Fragment => quote!(#api::TemplateKind::Fragment),
        };
        let parent = index(node.parent);
        let first_child = index(node.first_child);
        let next_sibling = index(node.next_sibling);
        let start = node.attributes.start;
        let end = node.attributes.end;
        quote!(#api::TemplateNode { kind: #kind, parent: #parent, first_child: #first_child,
                next_sibling: #next_sibling, attributes: #start..#end })
    });
    let attributes = html.attributes.iter().map(|attr| {
        let (name, value) = (attr.name, attr.value);
        quote!(#api::TemplateAttribute { name: #name, value: #value })
    });
    let inline_styles = html.inline_styles.iter().map(|(node, decls)| {
        let declarations = decls.iter().map(css::declaration);
        quote!(#api::InlineStyle { node:#node, declarations: || {
            use #api::css::*;
            #[allow(unused_imports)] // Only color declarations need this generated binding.
            use #facade::Color as Rgba;
            static DECLS: ::std::sync::LazyLock<::std::vec::Vec<Declaration>> =
                ::std::sync::LazyLock::new(|| vec![#(#declarations),*]);
            DECLS.as_slice()
        }})
    });
    let slots = html.slots.iter().map(|slot| {
        let node = slot.node;
        let kind = match slot.kind {
            SlotKind::Text => quote!(#api::SlotKind::Text),
            SlotKind::Attribute(i) => quote!(#api::SlotKind::Attribute(#i)),
            SlotKind::Click => quote!(#api::SlotKind::Click),
            SlotKind::Event(i) => quote!(#api::SlotKind::Event(#i)),
            SlotKind::Conditional => quote!(#api::SlotKind::Conditional),
            SlotKind::Keyed => quote!(#api::SlotKind::Keyed),
        };
        quote!(#api::TemplateSlot { node: #node, kind: #kind })
    });
    // A 0.4.0 facade can resolve this macro too. Keep the diagnostic local to
    // the expansion so plain text never depends on a newer facade helper.
    let text_diagnostic = html.slots.iter().any(|s| s.kind == SlotKind::Text).then(|| quote! {
        #[diagnostic::on_unimplemented(
            message = "a Silvan text binding requires `ToString`, but got `{Self}`",
            note = "to insert a View, use `child {{ panel() }}` in html! or `{{child:panel}}` in html_file!"
        )]
        trait __SilvanText {
            fn silvan_text(&self) -> ::std::string::String;
        }
        #[diagnostic::do_not_recommend]
        impl<T: ::std::string::ToString + ?::core::marker::Sized> __SilvanText for T {
            fn silvan_text(&self) -> ::std::string::String {
                ::std::string::ToString::to_string(self)
            }
        }
    });
    let bindings =
        html.expressions
            .into_iter()
            .zip(&html.slots)
            .map(|(binding, slot)| match binding {
                SlotExpression::Click(expr) => quote!(#api::Binding::click(#expr)),
                SlotExpression::Event(expr) => quote!(#api::Binding::event(#expr)),
                SlotExpression::Value(expr) if slot.kind == SlotKind::Conditional => {
                    quote!(#api::Binding::child(#expr))
                }
                SlotExpression::Value(expr) if boolean_attribute(slot.kind, strings) => {
                    let (setup, value) = reactive_value(expr);
                    quote!({
                        use #api::BooleanAttribute as _;
                        #setup
                        #api::Binding::Attribute(::std::boxed::Box::new(
                            move || (&(#value)).silvan_boolean_attribute()
                        ))
                    })
                }
                SlotExpression::Value(expr) if slot.kind == SlotKind::Text => {
                    let (setup, value) = reactive_value(expr);
                    quote!({
                        #setup
                        #api::Binding::Value(::std::boxed::Box::new(
                            move || __SilvanText::silvan_text(&(#value))
                        ))
                    })
                }
                SlotExpression::Value(expr) if is_closure(&expr) => {
                    quote!(#api::Binding::value(#expr))
                }
                SlotExpression::Value(expr) => quote!(#api::Binding::Value(::std::boxed::Box::new(
                    move || ::std::string::ToString::to_string(&(#expr))
                ))),
                SlotExpression::Conditional { condition, body } => {
                    quote!(#api::Binding::conditional(move || #condition, move || #body))
                }
                SlotExpression::Keyed { key, keys, body } => {
                    quote!(#api::Binding::keyed(move || #keys, move |#key| #body))
                }
            });
    quote!({
        #text_diagnostic
        #api::View::from_template({
            static TEMPLATE: #api::DomTemplate = #api::DomTemplate {
                strings: &[#(#strings),*], nodes: &[#(#nodes),*],
                attributes: &[#(#attributes),*], slots: &[#(#slots),*], inline_styles:&[#(#inline_styles),*],
            };
            &TEMPLATE
        }, ::std::vec![#(#bindings),*])
    })
}

#[proc_macro]
pub fn expand_html_file(input: TokenStream) -> TokenStream {
    html_file::expand(input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

#[proc_macro]
pub fn expand_svg(input: TokenStream) -> TokenStream {
    svg::expand(input, false)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

#[proc_macro]
pub fn expand_svg_file(input: TokenStream) -> TokenStream {
    svg::expand(input, true)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}
