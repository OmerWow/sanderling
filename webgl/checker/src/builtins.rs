//! The functions that the language brings along.

use crate::types::{Base, Dimension, Scalar, Type};
use crate::{Extensions, Stage};

/// Who asks for a function, which decides what there is.
#[derive(Clone, Copy, Debug)]
pub struct Caller {
    pub stage: Stage,
    pub es3: bool,
    pub extensions: Extensions,
}

/// The arguments and the result of a function, a letter for each, with the result first.
///
/// `F`, `I`, `U` and `B` are scalars or vectors, of floats, ints, uints and bools, and small
/// letters are only scalars. `V`, `J`, `K` and `L` are the same without the scalars. All
/// capital letters in a signature have the same size. `M` is a matrix, always the same, and `S` a
/// square one. `2`, `3` and `4` are vectors of floats.
type Signature = &'static str;

/// The signatures of a function that does not read textures. Those that only GLSL ES 3.00 has are
/// the second.
fn signatures(name: &str) -> Option<(&'static [Signature], &'static [Signature])> {
    Some(match name {
        "radians" | "degrees" | "sin" | "cos" | "tan" | "asin" | "acos" | "exp" | "log"
        | "exp2" | "log2" | "sqrt" | "inversesqrt" | "floor" | "ceil" | "fract" | "normalize" => {
            (&["FF"], &[])
        }
        "abs" | "sign" => (&["FF"], &["II"]),
        "atan" => (&["FF", "FFF"], &[]),
        "pow" | "reflect" => (&["FFF"], &[]),
        "mod" => (&["FFF", "FFf"], &[]),
        "min" | "max" => (&["FFF", "FFf"], &["III", "IIi", "UUU", "UUu"]),
        "clamp" => (&["FFFF", "FFff"], &["IIII", "IIii", "UUUU", "UUuu"]),
        "mix" => (&["FFFF", "FFFf"], &["FFFB"]),
        "step" => (&["FFF", "FfF"], &[]),
        "smoothstep" => (&["FFFF", "FffF"], &[]),
        "length" => (&["fF"], &[]),
        "distance" | "dot" => (&["fFF"], &[]),
        "cross" => (&["333"], &[]),
        "faceforward" => (&["FFFF"], &[]),
        "refract" => (&["FFFf"], &[]),
        "matrixCompMult" => (&["MMM"], &[]),
        "lessThan" | "lessThanEqual" | "greaterThan" | "greaterThanEqual" => {
            (&["LVV", "LJJ"], &["LKK"])
        }
        "equal" | "notEqual" => (&["LVV", "LJJ", "LLL"], &["LKK"]),
        "any" | "all" => (&["bL"], &[]),
        "not" => (&["LL"], &[]),
        "sinh" | "cosh" | "tanh" | "asinh" | "acosh" | "atanh" | "trunc" | "round"
        | "roundEven" => (&[], &["FF"]),
        "modf" => (&[], &["FFF"]),
        "isnan" | "isinf" => (&[], &["BF"]),
        "floatBitsToInt" => (&[], &["IF"]),
        "floatBitsToUint" => (&[], &["UF"]),
        "intBitsToFloat" => (&[], &["FI"]),
        "uintBitsToFloat" => (&[], &["FU"]),
        "packSnorm2x16" | "packUnorm2x16" | "packHalf2x16" => (&[], &["u2"]),
        "unpackSnorm2x16" | "unpackUnorm2x16" | "unpackHalf2x16" => (&[], &["2u"]),
        "determinant" => (&[], &["fS"]),
        "inverse" => (&[], &["SS"]),
        "dFdx" | "dFdy" | "fwidth" => (&[], &["FF"]),
        _ => return None,
    })
}

/// What a signature has in common so far.
#[derive(Default)]
struct Shape {
    size: Option<u8>,
    matrix: Option<Type>,
}

impl Shape {
    fn takes(&mut self, letter: u8, ty: Type) -> bool {
        if ty.is_array() {
            return false;
        }
        match (letter, ty.base) {
            (b'M' | b'S', Base::Matrix { columns, rows }) => {
                (letter == b'M' || columns == rows) && *self.matrix.get_or_insert(ty) == ty
            }
            (b'2'..=b'4', _) => ty == Type::sized(Scalar::Float, letter - b'0'),
            (_, Base::Vector(scalar, size)) => {
                let Some((wanted, least)) = letter_type(letter) else {
                    return false;
                };
                let fits = if letter.is_ascii_lowercase() {
                    size == 1
                } else {
                    size >= least && *self.size.get_or_insert(size) == size
                };
                scalar == wanted && fits
            }
            _ => false,
        }
    }

    fn result(&self, letter: u8) -> Option<Type> {
        Some(match letter {
            b'M' | b'S' => self.matrix?,
            b'2'..=b'4' => Type::sized(Scalar::Float, letter - b'0'),
            _ => {
                let size = if letter.is_ascii_lowercase() {
                    1
                } else {
                    self.size?
                };
                Type::sized(letter_type(letter)?.0, size)
            }
        })
    }
}

/// The scalar that a letter stands for, and the least size.
fn letter_type(letter: u8) -> Option<(Scalar, u8)> {
    Some(match letter {
        b'F' | b'f' => (Scalar::Float, 1),
        b'I' | b'i' => (Scalar::Int, 1),
        b'U' | b'u' => (Scalar::Uint, 1),
        b'B' | b'b' => (Scalar::Bool, 1),
        b'V' => (Scalar::Float, 2),
        b'J' => (Scalar::Int, 2),
        b'K' => (Scalar::Uint, 2),
        b'L' => (Scalar::Bool, 2),
        _ => return None,
    })
}

/// Whether the language has a function of this name, whatever its arguments are.
pub fn is_builtin(name: &str, caller: Caller) -> bool {
    let known = match signatures(name) {
        Some((old, _)) => caller.es3 || !old.is_empty(),
        None => {
            matches!(name, "outerProduct" | "transpose" | "textureSize") && caller.es3
                || Lookup::from_name(name, caller).is_some()
        }
    };
    known && !(is_derivative(name) && caller.stage == Stage::Vertex)
}

fn is_derivative(name: &str) -> bool {
    matches!(name, "dFdx" | "dFdy" | "fwidth")
}

/// The type of what a function returns. None if it does not take these arguments.
pub fn result(name: &str, arguments: &[Type], caller: Caller) -> Option<Type> {
    if is_derivative(name) {
        let has = caller.es3 || caller.extensions.derivatives;
        if caller.stage == Stage::Vertex || !has {
            return None;
        }
        return match arguments {
            [only] if Shape::default().takes(b'F', *only) => Some(*only),
            _ => None,
        };
    }
    if let Some((old, new)) = signatures(name) {
        let new = if caller.es3 { new } else { &[] };
        return old.iter().chain(new).find_map(|signature| {
            let (&result, letters) = signature.as_bytes().split_first()?;
            let mut shape = Shape::default();
            let mut pairs = letters.iter().zip(arguments);
            let fits = letters.len() == arguments.len()
                && pairs.all(|(&letter, &ty)| shape.takes(letter, ty));
            fits.then(|| shape.result(result))?
        });
    }
    match (name, arguments) {
        ("outerProduct", &[column, row]) if caller.es3 => {
            let fits = |ty: Type| ty.is_vector() && ty.scalar() == Some(Scalar::Float);
            (fits(column) && fits(row)).then(|| Type::matrix(row.components(), column.components()))
        }
        ("transpose", &[ty]) if caller.es3 && !ty.is_array() => match ty.base {
            Base::Matrix { columns, rows } => Some(Type::matrix(rows, columns)),
            _ => None,
        },
        ("textureSize", &[ty, Type::INT]) if caller.es3 && !ty.is_array() => match ty.base {
            Base::Sampler(sampler) => {
                let size = match sampler.dimension {
                    Dimension::D2 | Dimension::Cube => 2,
                    Dimension::D3 | Dimension::D2Array => 3,
                };
                Some(Type::sized(Scalar::Int, size))
            }
            _ => None,
        },
        _ => Lookup::from_name(name, caller)?.result(arguments, caller),
    }
}

/// The index of the argument that is an offset in texels, if the function takes one.
pub fn offset_argument(name: &str) -> Option<usize> {
    if !name.starts_with("te") || !name.ends_with("Offset") {
        return None;
    }
    Some(match name {
        "textureOffset" | "textureProjOffset" => 2,
        "textureGradOffset" | "textureProjGradOffset" => 4,
        _ => 3,
    })
}

/// What the name of a function that reads a texture asks for.
struct Lookup {
    /// The dimension in the names of GLSL ES 1.00.
    dimension: Option<Dimension>,
    projected: bool,
    offset: bool,
    level: Level,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Level {
    Automatic,
    Explicit,
    Gradient,
    Fetch,
}

impl Lookup {
    fn from_name(name: &str, caller: Caller) -> Option<Lookup> {
        use Level::*;
        let rest = name.strip_prefix("tex")?;
        let (dimension, projected, offset, level) = if caller.es3 {
            let (projected, offset, level) = match rest {
                "ture" => (false, false, Automatic),
                "tureProj" => (true, false, Automatic),
                "tureLod" => (false, false, Explicit),
                "tureOffset" => (false, true, Automatic),
                "elFetch" => (false, false, Fetch),
                "elFetchOffset" => (false, true, Fetch),
                "tureProjOffset" => (true, true, Automatic),
                "tureLodOffset" => (false, true, Explicit),
                "tureProjLod" => (true, false, Explicit),
                "tureProjLodOffset" => (true, true, Explicit),
                "tureGrad" => (false, false, Gradient),
                "tureGradOffset" => (false, true, Gradient),
                "tureProjGrad" => (true, false, Gradient),
                "tureProjGradOffset" => (true, true, Gradient),
                _ => return None,
            };
            (None, projected, offset, level)
        } else {
            let (dimension, projected, level, extended) = match rest {
                "ture2D" => (Dimension::D2, false, Automatic, false),
                "ture2DProj" => (Dimension::D2, true, Automatic, false),
                "tureCube" => (Dimension::Cube, false, Automatic, false),
                "ture2DLod" => (Dimension::D2, false, Explicit, false),
                "ture2DProjLod" => (Dimension::D2, true, Explicit, false),
                "tureCubeLod" => (Dimension::Cube, false, Explicit, false),
                "ture2DLodEXT" => (Dimension::D2, false, Explicit, true),
                "ture2DProjLodEXT" => (Dimension::D2, true, Explicit, true),
                "tureCubeLodEXT" => (Dimension::Cube, false, Explicit, true),
                "ture2DGradEXT" => (Dimension::D2, false, Gradient, true),
                "ture2DProjGradEXT" => (Dimension::D2, true, Gradient, true),
                "tureCubeGradEXT" => (Dimension::Cube, false, Gradient, true),
                _ => return None,
            };
            let fragment = caller.stage == Stage::Fragment;
            let has = match (extended, level) {
                (true, _) => fragment && caller.extensions.texture_lod,
                (false, Explicit) => !fragment,
                (false, _) => true,
            };
            if !has {
                return None;
            }
            (Some(dimension), projected, false, level)
        };
        Some(Lookup {
            dimension,
            projected,
            offset,
            level,
        })
    }

    fn result(&self, arguments: &[Type], caller: Caller) -> Option<Type> {
        use Dimension::*;
        let float = |size| Type::sized(Scalar::Float, size);
        let int = |size| Type::sized(Scalar::Int, size);
        let (&sampler, arguments) = arguments.split_first()?;
        let Base::Sampler(sampler) = sampler.base else {
            return None;
        };
        let dimension = sampler.dimension;
        if self.dimension.is_some_and(|wanted| wanted != dimension) {
            return None;
        }
        // The components that select a texel, and those along which it has neighbours.
        let size: u8 = if dimension == D2 { 2 } else { 3 };
        let flat: u8 = if matches!(dimension, D2 | D2Array) {
            2
        } else {
            3
        };
        let (&coordinate, mut rest) = arguments.split_first()?;
        let fits = match (self.level, self.projected, sampler.shadow) {
            (Level::Fetch, _, shadow) => !shadow && dimension != Cube && coordinate == int(size),
            (_, true, false) => match dimension {
                D2 => coordinate == float(3) || coordinate == float(4),
                D3 => coordinate == float(4),
                _ => false,
            },
            (_, true, true) => dimension == D2 && coordinate == float(4),
            (_, false, shadow) => coordinate == float(size + u8::from(shadow)),
        };
        // Some have no function, since they would need too many numbers.
        let missing = match (dimension, sampler.shadow) {
            (Cube, true) => self.level == Level::Explicit,
            (D2Array, true) => {
                self.level == Level::Explicit || self.offset && self.level != Level::Gradient
            }
            _ => false,
        };
        if !fits || missing || self.offset && dimension == Cube {
            return None;
        }
        let mut take = |wanted: Type| match rest.split_first() {
            Some((&found, after)) if found == wanted => {
                rest = after;
                true
            }
            _ => false,
        };
        let has_level = match self.level {
            Level::Automatic => true,
            Level::Explicit => take(Type::FLOAT),
            Level::Fetch => take(Type::INT),
            Level::Gradient => take(float(flat)) && take(float(flat)),
        };
        if !has_level || self.offset && !take(int(flat)) {
            return None;
        }
        // Only a fragment shader has a level of its own that this could shift.
        if self.level == Level::Automatic
            && caller.stage == Stage::Fragment
            && !(sampler.shadow && dimension == D2Array)
        {
            take(Type::FLOAT);
        }
        let result = if sampler.shadow {
            Type::FLOAT
        } else {
            Type::sized(sampler.scalar, 4)
        };
        rest.is_empty().then_some(result)
    }
}
