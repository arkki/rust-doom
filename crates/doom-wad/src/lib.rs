//! WAD container, lump directory and classic DOOM data parsers.
//!
//! Reads classic IWAD/PWAD files: header and lump directory, reverse-order
//! lookup across multiple files, and field-by-field parsers for map lumps,
//! textures, patches, palettes and colormaps. All reads are bounds-checked;
//! malformed input is an error, never a panic (ADR 0001, decisions 6 and 11).

#![forbid(unsafe_code)]
