# Bundled assets

| Shipped asset | Provenance | License |
| --- | --- | --- |
| `fonts/InterVariable.ttf` | Unmodified Inter Variable fixture from `cosmic-text` 0.19.0. Copyright 2020 The Inter Project Authors. | SIL Open Font License 1.1. Keep [the complete notice](fonts/Inter-LICENSE) with distributions embedding the font. |
| `fonts/NotoSansHebrew.ttf` | Unmodified Noto Sans Hebrew from the same pinned archive. | SIL Open Font License 1.1. [Complete notice](fonts/NotoSans-LICENSE) |
| `fonts/SilvanColorTile.ttf` | Original two-color sbix/PNG fixture. Rebuild with [the fixture generator](../tools/make_bitmap_fixture.py). | [MIT](../LICENSE) |
| `leaf.svg` | Original Silvan leaf artwork in the Text Rendering commit. | [MIT](../LICENSE) |
| [Vector gallery marker](../examples/vector_gallery/marker.svg) | Original Silvan shapes and gradient, introduced in revision `306e51b`. | [MIT](../LICENSE) |
| [Downstream template icon](../tests/downstream_assets/icon.svg) | Original Silvan even-odd path fixture, introduced in revision `81448ee`. | [MIT](../LICENSE) |

The source package contains all three fonts, three SVG assets and their applicable notices. The library crates embed their own WGSL paint shaders and control stylesheet. The contour field, rosette and overprint are generated from Silvan code. The Slug encoder and WGSL coverage shader entered the repository as Rust and WGSL sources. The release carries no reference implementation archive or third-party shader file.

Run `python tools/verify_assets.py` to check the complete asset inventory, SHA-256 digests, and MIT notices in the crate archives' source directories. The font and notice were compared with the pinned registry tarball. To repeat the independent check, pass `--upstream /path/to/cosmic-text-0.19.0.crate`. The verifier checks that archive's SHA-256 before reading the font and notice entries. It compares font bytes exactly and treats LF and CRLF notices as equivalent.

[Upstream fixture and notice](https://docs.rs/crate/cosmic-text/0.19.0/source/fonts/) · [Inter project license](https://github.com/rsms/inter/blob/master/LICENSE.txt)
