# Example assets and licenses

| Shipped asset | Provenance | License |
| --- | --- | --- |
| `fonts/InterVariable.ttf` | Unmodified Inter Variable fixture from `cosmic-text` 0.19.0. Copyright 2020 The Inter Project Authors. | SIL Open Font License 1.1. Keep [the complete notice](fonts/Inter-LICENSE) with distributions embedding the font. |
| `fonts/NotoSansHebrew.ttf` | Unmodified Noto Sans Hebrew from the same pinned archive. | SIL Open Font License 1.1. [Complete notice](fonts/NotoSans-LICENSE) |
| `fonts/SilvanColorTile.ttf` | Original two-color sbix/PNG font. | [MIT](../LICENSE) |
| `leaf.svg` | Original Silvan leaf artwork. | [MIT](../LICENSE) |
| [Vector gallery marker](../examples/vector_gallery/marker.svg) | Original Silvan shapes and gradient. | [MIT](../LICENSE) |
| [Downstream template icon](../tests/downstream_assets/icon.svg) | Original Silvan even-odd path fixture. | [MIT](../LICENSE) |

The source kit contains all three fonts and SVG assets with their applicable notices. Library crates include the WGSL paint shaders and control stylesheet. Applications supply their own fonts. Keep the relevant font copyright and license text with your application when embedding Inter or Noto Sans Hebrew.

[Upstream font sources](https://docs.rs/crate/cosmic-text/0.19.0/source/fonts/) · [Inter license](https://github.com/rsms/inter/blob/master/LICENSE.txt)
