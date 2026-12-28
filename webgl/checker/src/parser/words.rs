//! The words of the language, and those that it keeps for later.

use crate::types::Type;

/// What a word is, whatever a shader has declared.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Word {
    Keyword(&'static str),
    Type(Type),
    Reserved,
    Name,
}

const KEYWORDS: [&str; 26] = [
    "attribute",
    "const",
    "uniform",
    "varying",
    "break",
    "continue",
    "do",
    "for",
    "while",
    "if",
    "else",
    "in",
    "out",
    "inout",
    "true",
    "false",
    "lowp",
    "mediump",
    "highp",
    "precision",
    "invariant",
    "discard",
    "return",
    "struct",
    // The next are reserved in GLSL ES 1.00.
    "switch",
    "default",
];

/// More of them, which are names like any other in GLSL ES 1.00, except for the last.
const NEW_KEYWORDS: [&str; 5] = ["layout", "centroid", "smooth", "case", "flat"];

const OLD_TYPES: [&str; 18] = [
    "void",
    "float",
    "int",
    "bool",
    "vec2",
    "vec3",
    "vec4",
    "ivec2",
    "ivec3",
    "ivec4",
    "bvec2",
    "bvec3",
    "bvec4",
    "mat2",
    "mat3",
    "mat4",
    "sampler2D",
    "samplerCube",
];

/// Reserved in both versions of the language.
const RESERVED: [&str; 44] = [
    "asm",
    "class",
    "union",
    "enum",
    "typedef",
    "template",
    "this",
    "goto",
    "inline",
    "noinline",
    "volatile",
    "public",
    "static",
    "extern",
    "external",
    "interface",
    "long",
    "short",
    "double",
    "half",
    "fixed",
    "unsigned",
    "superp",
    "input",
    "output",
    "hvec2",
    "hvec3",
    "hvec4",
    "dvec2",
    "dvec3",
    "dvec4",
    "fvec2",
    "fvec3",
    "fvec4",
    "sampler1D",
    "sampler1DShadow",
    "sampler2DRectShadow",
    "sizeof",
    "cast",
    "namespace",
    "using",
    // These belong to extensions that WebGL does not have.
    "sampler2DRect",
    "samplerExternalOES",
    "sampler3DRect",
];

/// Reserved in GLSL ES 1.00 only.
const OLD_RESERVED: [&str; 4] = ["packed", "flat", "sampler3D", "sampler2DShadow"];

/// Reserved in GLSL ES 3.00 only.
const NEW_RESERVED: [&str; 56] = [
    "coherent",
    "restrict",
    "readonly",
    "writeonly",
    "resource",
    "atomic_uint",
    "noperspective",
    "patch",
    "sample",
    "subroutine",
    "common",
    "partition",
    "active",
    "filter",
    "image1D",
    "image2D",
    "image3D",
    "imageCube",
    "iimage1D",
    "iimage2D",
    "iimage3D",
    "iimageCube",
    "uimage1D",
    "uimage2D",
    "uimage3D",
    "uimageCube",
    "image1DArray",
    "image2DArray",
    "iimage1DArray",
    "iimage2DArray",
    "uimage1DArray",
    "uimage2DArray",
    "image1DShadow",
    "image2DShadow",
    "image1DArrayShadow",
    "image2DArrayShadow",
    "imageBuffer",
    "iimageBuffer",
    "uimageBuffer",
    "sampler1DArray",
    "sampler1DArrayShadow",
    "isampler1D",
    "isampler1DArray",
    "usampler1D",
    "usampler1DArray",
    "isampler2DRect",
    "usampler2DRect",
    "samplerBuffer",
    "isamplerBuffer",
    "usamplerBuffer",
    "sampler2DMS",
    "isampler2DMS",
    "usampler2DMS",
    "sampler2DMSArray",
    "isampler2DMSArray",
    "usampler2DMSArray",
];

pub fn classify(word: &str, es3: bool) -> Word {
    let find = |words: &[&'static str]| words.iter().copied().find(|known| *known == word);
    let new = es3.then(|| find(&NEW_KEYWORDS)).flatten();
    if let Some(keyword) = new.or_else(|| find(&KEYWORDS)) {
        let reserved = if es3 {
            matches!(keyword, "attribute" | "varying")
        } else {
            matches!(keyword, "switch" | "default")
        };
        return if reserved {
            Word::Reserved
        } else {
            Word::Keyword(keyword)
        };
    }
    if (es3 || find(&OLD_TYPES).is_some())
        && let Some(ty) = Type::from_name(word)
    {
        return Word::Type(ty);
    }
    let more: &[&str] = if es3 { &NEW_RESERVED } else { &OLD_RESERVED };
    if find(&RESERVED).is_some() || find(more).is_some() {
        Word::Reserved
    } else {
        Word::Name
    }
}
