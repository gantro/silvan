use proc_macro2::TokenStream;
use quote::quote;
use syn::{
    LitStr, Path, bracketed,
    parse::{Parse, ParseStream},
};

pub struct Input {
    pub facade: Path,
    pub literal: LitStr,
}
impl Parse for Input {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let path;
        bracketed!(path in input);
        Ok(Self {
            facade: path.parse()?,
            literal: input.parse()?,
        })
    }
}

pub struct Asset {
    pub source: String,
    pub dependency: TokenStream,
    pub label: String,
}
impl Asset {
    pub fn load(literal: &LitStr, file: bool) -> syn::Result<Self> {
        if !file {
            return Ok(Self {
                source: literal.value(),
                dependency: TokenStream::new(),
                label: String::new(),
            });
        }
        let caller = literal.span().unwrap().local_file().ok_or_else(|| {
            syn::Error::new(
                literal.span(),
                "expected an asset path at a source file call site",
            )
        })?;
        let path = caller.with_file_name(literal.value());
        let label = format!("{}:", path.display());
        let source = std::fs::read_to_string(&path)
            .map_err(|e| syn::Error::new(literal.span(), format!("{label} {e}")))?;
        let dependency = quote!(
            const _: &str = ::core::include_str!(#literal);
        );
        Ok(Self {
            source,
            dependency,
            label,
        })
    }
}
