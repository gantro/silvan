use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{FnArg, ItemFn, Pat, Result, parse_quote, spanned::Spanned};

pub fn expand(args: TokenStream, item: TokenStream) -> Result<TokenStream> {
    let mut f: ItemFn = syn::parse2(item)?;
    let props = if args.is_empty() {
        let name = f.sig.ident.to_string();
        let name = name
            .trim_start_matches("r#")
            .split('_')
            .filter(|p| !p.is_empty())
            .map(|p| {
                let mut chars = p.chars();
                format!("{}{}", chars.next().unwrap().to_uppercase(), chars.as_str())
            })
            .collect::<String>();
        format_ident!("{name}Props")
    } else {
        syn::parse2(args)?
    };
    let mut fields = Vec::new();
    let mut patterns = Vec::new();
    for arg in &f.sig.inputs {
        let FnArg::Typed(arg) = arg else {
            return Err(syn::Error::new(
                arg.span(),
                "components require named properties",
            ));
        };
        let Pat::Ident(pat) = &*arg.pat else {
            return Err(syn::Error::new(
                arg.pat.span(),
                "a component property must be a named parameter",
            ));
        };
        if pat.subpat.is_some() {
            return Err(syn::Error::new(
                pat.span(),
                "a component property must be a named parameter",
            ));
        }
        let ident = &pat.ident;
        let ty = &arg.ty;
        let attrs = &arg.attrs;
        fields.push(quote!(#(#attrs)* pub #ident:#ty));
        let gates = attrs.iter().filter(|a| a.path().is_ident("cfg"));
        patterns.push(quote!(#(#gates)* #pat));
    }
    let gates = f.attrs.iter().filter(|a| a.path().is_ident("cfg"));
    let vis = &f.vis;
    let generics = &f.sig.generics;
    let (_, ty_generics, where_clause) = generics.split_for_impl();
    f.sig.inputs = parse_quote!(#props { #(#patterns),* } : #props #ty_generics);
    Ok(quote! {#(#gates)* #vis struct #props #generics #where_clause {#(#fields),*} #f})
}
