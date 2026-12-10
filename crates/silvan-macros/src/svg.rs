use crate::asset::{Asset, Input};
use proc_macro2::TokenStream;
use quote::quote;
use silvan_schema::{FillRule, PathEl, Point, Rect};

pub fn expand(tokens: proc_macro::TokenStream, file: bool) -> syn::Result<TokenStream> {
    let Input { facade, literal } = syn::parse(tokens)?;
    let Asset {
        source,
        label,
        dependency,
    } = Asset::load(&literal, file)?;
    let (path, bands) = silvan_compiler::compile_svg(&source)
        .map_err(|e| syn::Error::new(literal.span(), format!("{label}{e}")))?;
    let api = quote!(#facade::__private);
    let point = |Point { x, y }| quote!(#api::Point::new(#x, #y));
    let elements = path.curves().iter().map(|el| match el {
        PathEl::MoveTo(p) => {
            let p = point(p);
            quote!(#api::PathEl::MoveTo(#p))
        }
        PathEl::LineTo(p) => {
            let p = point(p);
            quote!(#api::PathEl::LineTo(#p))
        }
        PathEl::QuadTo(a, b) => {
            let [a, b] = [a, b].map(point);
            quote!(#api::PathEl::QuadTo(#a,#b))
        }
        PathEl::CurveTo(a, b, c) => {
            let [a, b, c] = [a, b, c].map(point);
            quote!(#api::PathEl::CurveTo(#a,#b,#c))
        }
        PathEl::ClosePath => quote!(#api::PathEl::ClosePath),
    });
    let Rect {
        x,
        y,
        width,
        height,
    } = path.bounds();
    let rule = match path.rule() {
        FillRule::NonZero => quote!(#facade::FillRule::NonZero),
        FillRule::EvenOdd => quote!(#facade::FillRule::EvenOdd),
    };
    let bands = bands.iter().map(|band| quote!([#(#band),*]));
    Ok(quote!({
        #dependency
        static ICON: ::std::sync::LazyLock<#facade::Outline> = ::std::sync::LazyLock::new(||
            #facade::Outline::from_compiled(&[#(#elements),*], #facade::Rect::new(#x,#y,#width,#height), #rule, &[#(#bands),*])
        );
        (*ICON).clone()
    }))
}
