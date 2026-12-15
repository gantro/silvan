use crate::asset::{Asset, Input};
use proc_macro2::TokenStream;
use quote::quote;
use silvan_schema::{FillRule, Outline, PathEl, Point, Rect, canvas::Paint};

pub fn expand(tokens: proc_macro::TokenStream, file: bool) -> syn::Result<TokenStream> {
    let Input { facade, literal } = syn::parse(tokens)?;
    let Asset {
        source,
        label,
        dependency,
    } = Asset::load(&literal, file)?;
    let icon = silvan_compiler::compile_svg(&source)
        .map_err(|e| syn::Error::new(literal.span(), format!("{label}{e}")))?;
    let api = quote!(#facade::__private);
    let asset = match icon.layers.as_slice() {
        [(layer, bands)] if layer.paint.is_none() => outline(&facade, &api, &layer.outline, bands),
        _ => {
            let Rect {
                x,
                y,
                width,
                height,
            } = icon.bounds;
            let emit_stops = |stops: &[silvan_schema::canvas::ColorStop]| {
                stops.iter().map(|stop|{
                            let rgba=stop.color.0;
                            let offset=stop.offset;
                            quote!(#api::canvas::ColorStop { offset: #offset, color: #facade::Color([#(#rgba),*]) })
                        }).collect::<Vec<_>>()
            };
            let layers=icon.layers.iter().map(|(layer,bands)|{
                let path=outline(&facade,&api,&layer.outline,bands);
                let paint=match &layer.paint {
                    None=>quote!(None),
                    Some(Paint::Solid(color))=>{
                        let rgba=color.0;
                        quote!(Some(#api::canvas::Paint::Solid(#facade::Color([#(#rgba),*]))))
                    }
                    Some(Paint::Radial(gradient))=>{
                        let [x,y]=gradient.center();
                        let radius=gradient.radius();
                        let stops=emit_stops(gradient.stops());
                        quote!(Some(#api::canvas::Paint::Radial(
                            #api::canvas::RadialGradient::new([#x,#y], #radius, vec![#(#stops),*])
                                .expect("compiled SVG gradient")
                        )))
                    }
                    Some(Paint::Linear(gradient))=>{
                        let projection=gradient.projection();
                        let stops=emit_stops(gradient.stops());
                        quote!(Some(#api::canvas::Paint::Linear(
                            #api::canvas::LinearGradient::from_projection([#(#projection),*], vec![#(#stops),*])
                                .expect("compiled SVG gradient")
                        )))
                    }
                };
                quote!(#api::IconLayer {outline: #path, paint: #paint})
            });
            quote!(#facade::Outline::from_layers(#facade::Rect::new(#x,#y,#width,#height), vec![#(#layers),*]))
        }
    };
    Ok(quote!({
        #dependency
        #[allow(clippy::approx_constant)] // Numeric literals reproduce host-prepared curves.
        static ICON: ::std::sync::LazyLock<#facade::Outline> = ::std::sync::LazyLock::new(|| #asset);
        (*ICON).clone()
    }))
}

fn outline(
    facade: &impl quote::ToTokens,
    api: &TokenStream,
    path: &Outline,
    bands: &[[f32; 4]],
) -> TokenStream {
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
    quote!(#facade::Outline::from_compiled(&[#(#elements),*], #facade::Rect::new(#x,#y,#width,#height), #rule, &[#(#bands),*]))
}
