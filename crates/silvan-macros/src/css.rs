use crate::asset::{Asset, Input};
use proc_macro2::{Ident, Span, TokenStream};
use quote::quote;
use silvan_schema::css::*;
fn variant(v: impl std::fmt::Debug) -> Ident {
    Ident::new(&format!("{v:?}"), Span::call_site())
}
fn value(v: &Value) -> TokenStream {
    match v {
        Value::Image(s) => quote!(Value::Image(#s.into())),
        Value::Angle(n) => {
            let bits = n.to_bits();
            quote!(Value::Angle(f32::from_bits(#bits)))
        }
        Value::Rotate(n) => {
            let bits = n.to_bits();
            quote!(Value::Rotate(f32::from_bits(#bits)))
        }
        Value::Skew(s) => {
            let bits = s.map(f32::to_bits);
            quote!(Value::Skew([#(f32::from_bits(#bits)),*]))
        }
        Value::Matrix(m) => {
            let bits = m.map(f32::to_bits);
            quote!(Value::Matrix([#(f32::from_bits(#bits)),*]))
        }
        Value::Scale(s) => quote!(Value::Scale([#(#s),*])),
        Value::Translate(pair) => {
            let p = pair.iter().map(value);
            quote!(Value::Translate(Box::new([#(#p),*])))
        }
        Value::Gradient { radians, stops } => {
            let stops = stops.iter().map(|s| {
                let offset = s.offset;
                let rgba = s.color.0;
                quote!(ColorStop{offset:#offset,color:Rgba([#(#rgba),*])})
            });
            let bits = radians.to_bits();
            quote!(Value::Gradient{radians:f32::from_bits(#bits),stops:vec![#(#stops),*]})
        }
        Value::GradientWithCurrentColor { radians, stops } => {
            let stops = stops.iter().map(|s| {
                let offset = s.offset;
                let color = match s.color {
                    Some(c) => {
                        let rgba = c.0;
                        quote!(Some(Rgba([#(#rgba),*])))
                    }
                    None => quote!(None),
                };
                quote!(CssColorStop{offset:#offset,color:#color})
            });
            let bits = radians.to_bits();
            quote!(Value::GradientWithCurrentColor{radians:f32::from_bits(#bits),stops:vec![#(#stops),*]})
        }
        Value::Quoted(s) => quote!(Value::Quoted(#s.into())),
        Value::Tokens(s) => quote!(Value::Tokens(#s.into())),
        Value::Slash => quote!(Value::Slash),
        Value::Comma => quote!(Value::Comma),
        Value::Word(s) => quote!(Value::Word(#s.into())),
        Value::Number(n) => quote!(Value::Number(#n)),
        Value::NegativeTime(duration) | Value::Time(duration) => {
            let kind = if matches!(v, Value::Time(_)) {
                "Time"
            } else {
                "NegativeTime"
            };
            let kind = Ident::new(kind, Span::call_site());
            let secs = duration.as_secs();
            let nanos = duration.subsec_nanos();
            quote!(Value::#kind(::std::time::Duration::new(#secs,#nanos)))
        }
        Value::Layers(xs) => {
            let xs = xs.iter().map(value);
            quote!(Value::Layers(vec![#(#xs),*]))
        }
        Value::Function(name, args) => {
            let xs = args.iter().map(value);
            quote!(Value::Function(#name.into(),vec![#(#xs),*]))
        }
        Value::Math(op, args) => {
            let name = variant(op);
            let xs = args.iter().map(value);
            quote!(Value::Math(MathOp::#name,vec![#(#xs),*]))
        }
        Value::Calc { percent, px } => quote!(Value::Calc {percent:#percent, px:#px}),
        Value::Length(n, u) => {
            let u = variant(u);
            quote!(Value::Length(#n,Unit::#u))
        }
        Value::Color(silvan_schema::Color(rgba)) => quote!(Value::Color(Rgba([#(#rgba),*]))),
        Value::Var(name, fallback) => {
            let fallback = match fallback {
                Some(xs) => {
                    let xs = xs.iter().map(value);
                    quote!(Some(vec![#(#xs),*]))
                }
                None => quote!(None),
            };
            quote!(Value::Var(#name.into(),#fallback))
        }
        Value::List(xs) => {
            let xs = xs.iter().map(value);
            quote!(Value::List(vec![#(#xs),*]))
        }
    }
}
fn test(t: &Test) -> TokenStream {
    match t {
        Test::Tag(s) => quote!(Test::Tag(#s.into())),
        Test::Class(s) => quote!(Test::Class(#s.into())),
        Test::Id(s) => quote!(Test::Id(#s.into())),
        Test::Has(s) => quote!(Test::Has(#s.into())),
        Test::Equals(a, b) => quote!(Test::Equals(#a.into(),#b.into())),
        Test::State(s) => {
            let s = variant(s);
            quote!(Test::State(State::#s))
        }
        Test::Adjacent => quote!(Test::Adjacent),
        Test::Child => quote!(Test::Child),
        Test::Descendant => quote!(Test::Descendant),
    }
}
pub(super) fn declaration(d: &Declaration) -> TokenStream {
    let property = match &d.property {
        Property::Custom(s) => quote!(Property::Custom(#s.into())),
        p => {
            let name = variant(p);
            quote!(Property::#name)
        }
    };
    let values = d.value.iter().map(value);
    let important = d.important;
    quote!(Declaration{property:#property,value:vec![#(#values),*],important:#important})
}
fn rule(rule: &Rule) -> TokenStream {
    let media = rule.media.iter().map(|m| match m {
        Media::PrefersReducedMotion(reduce) => quote!(Media::PrefersReducedMotion(#reduce)),
        Media::PrefersColorScheme(c) => {
            let c = variant(c);
            quote!(Media::PrefersColorScheme(ColorScheme::#c))
        }
        Media::MinWidth(n) => quote!(Media::MinWidth(#n)),
        Media::MinHeight(n) => quote!(Media::MinHeight(#n)),
        Media::MaxWidth(n) => quote!(Media::MaxWidth(#n)),
        Media::MaxHeight(n) => quote!(Media::MaxHeight(#n)),
    });
    let selectors = rule.selectors.iter().map(|s| {
        let parts = s.parts.iter().map(test);
        let specificity = s.specificity;
        let pseudo = match s.pseudo {
            Some(p) => {
                let name = variant(p);
                quote!(Some(PseudoElement::#name))
            }
            None => quote!(None),
        };
        quote!(Selector{pseudo:#pseudo,specificity:#specificity,parts:vec![#(#parts),*]})
    });
    let declarations = rule.declarations.iter().map(declaration);
    quote!(Rule {
        media: vec![#(#media),*],
        selectors: vec![#(#selectors),*],
        declarations: vec![#(#declarations),*]
    })
}
pub fn expand(tokens: proc_macro::TokenStream, file: bool) -> syn::Result<TokenStream> {
    let Input { facade, literal } = syn::parse(tokens)?;
    let Asset {
        source,
        dependency,
        label,
    } = Asset::load(&literal, file)?;
    let sheet = silvan_compiler::compile_css(&source)
        .map_err(|e| syn::Error::new(literal.span(), format!("{label}{e}")))?;
    let rules = sheet.rules.iter().map(rule);
    Ok(quote!({#dependency
        use #facade::__private::css::*;
        #[allow(unused_imports)]
        use #facade::Color as Rgba;
        static SHEET: ::std::sync::LazyLock<Stylesheet> = ::std::sync::LazyLock::new(|| Stylesheet{rules:vec![#(#rules),*]});
        &*SHEET
    }))
}
