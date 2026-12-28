# font-glyphs

Loads the glyphs of fonts and turns them into pixels, in Rust. On Linux this takes the place of the
FreeType library, both for measuring text (`servo-fonts`) and for drawing it
(`wr_glyph_rasterizer`).

[skrifa](https://github.com/googlefonts/fontations) reads and hints the outlines. This crate adds
what a browser needs around that: sizes, bitmaps, bold, and the pixels themselves. Text should look
the same as with FreeType, so the numbers here are rounded in the same places. The way that
`raster.rs` finds how much of a pixel is covered, and `outline.rs` makes an outline bolder, follow
FreeType 2.13 (`ftgrays.c`, `ftoutln.c`), which is available under the
[FreeType License](LICENSE-FreeType):

> Portions of this software are copyright © 1996-2023 The FreeType Project
> (https://www.freetype.org). All rights reserved.
