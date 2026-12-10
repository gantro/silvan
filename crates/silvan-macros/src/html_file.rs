use crate::asset::{Asset, Input};
use proc_macro2::TokenStream;
use quote::quote;
use std::collections::BTreeMap;
use syn::{
    Expr, Ident, Token,
    parse::{Parse, ParseStream},
};

struct FileInput {
    asset: Input,
    bindings: BTreeMap<String, Expr>,
}

impl Parse for FileInput {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let asset = input.parse()?;
        let mut bindings = BTreeMap::new();
        while !input.is_empty() {
            input.parse::<Token![,]>()?;
            if input.is_empty() {
                break;
            }
            let name: Ident = input.parse()?;
            input.parse::<Token![=]>()?;
            if bindings.insert(name.to_string(), input.parse()?).is_some() {
                return Err(syn::Error::new(name.span(), "duplicate template binding"));
            }
        }
        Ok(Self { asset, bindings })
    }
}

pub fn expand(tokens: proc_macro::TokenStream) -> syn::Result<TokenStream> {
    let FileInput {
        asset: Input { facade, literal },
        bindings,
    } = syn::parse(tokens)?;
    let Asset {
        source,
        label,
        dependency,
    } = Asset::load(&literal, true)?;
    let html = silvan_compiler::compile_html_file(&source, &bindings)
        .map_err(|e| syn::Error::new(literal.span(), format!("{label}{e}")))?;
    let view = crate::emit_html(&facade, html);
    Ok(quote!({ #dependency #view }))
}
