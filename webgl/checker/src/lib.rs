//! Checks the shaders of web pages.
//!
//! A page can hand in anything as a shader. [`check`] reads it as GLSL ES 1.00 or 3.00, refuses
//! whatever breaks the rules of the language or of WebGL, and prints the rest in a plain form:
//! without macros, with constants worked out, with a precision for every variable, and with
//! `_u` before the names of the page, which keeps them apart from those of the language.
//! `sanderling-shader` reads that form.
//!
//! It is as strict as ANGLE, the library that does this in other browsers, with the same messages
//! where that is sensible. It stops at the first error, where ANGLE goes on.

#![forbid(unsafe_code)]

mod builtins;
mod constant;
mod folding;
mod log;
mod numbers;
mod packing;
mod parser;
mod preprocessor;
mod types;

use log::Log;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Vertex,
    Fragment,
}

/// The extensions of WebGL 1 that change its language.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Extensions {
    /// `OES_standard_derivatives`
    pub derivatives: bool,
    /// `EXT_shader_texture_lod`
    pub texture_lod: bool,
    /// `EXT_frag_depth`
    pub frag_depth: bool,
}

/// What the graphics card can do, as `getParameter` tells pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub vertex_attributes: u32,
    pub vertex_uniform_vectors: u32,
    pub fragment_uniform_vectors: u32,
    pub varying_vectors: u32,
    pub vertex_output_vectors: u32,
    pub fragment_input_vectors: u32,
    pub vertex_textures: u32,
    pub fragment_textures: u32,
    pub combined_textures: u32,
    pub draw_buffers: u32,
    pub least_texel_offset: i32,
    pub greatest_texel_offset: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub stage: Stage,
    /// Whether the page has a context of WebGL 2, which takes both versions of the language.
    pub webgl2: bool,
    /// The extensions that the page has turned on for its context. The shader still has to turn
    /// them on for itself.
    pub extensions: Extensions,
    pub limits: Limits,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    /// The shader in its plain form, or None if it is refused.
    pub text: Option<String>,
    /// Errors and warnings for the page, a line for each.
    pub log: String,
}

/// Checks a shader of a page.
pub fn check(source: &str, settings: &Settings) -> Report {
    let mut log = Log::default();
    let source = preprocessor::join_lines(source);
    let text = preprocessor::preprocess(&source, settings, &mut log)
        .and_then(|source| parser::parse(&source, settings, &mut log));
    let text = match text {
        Ok(text) => Some(text),
        Err(error) => {
            log.fail(&error);
            None
        }
    };
    Report {
        text,
        log: log.text,
    }
}
