//! The types of GLSL.

use std::fmt::Write;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Scalar {
    Float,
    Int,
    Uint,
    Bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Dimension {
    D2,
    D3,
    Cube,
    D2Array,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Sampler {
    pub dimension: Dimension,
    pub scalar: Scalar,
    pub shadow: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Base {
    Void,
    /// A scalar, or a vector if the size is not 1.
    Vector(Scalar, u8),
    Matrix {
        columns: u8,
        rows: u8,
    },
    Sampler(Sampler),
    /// An index into the structs of the shader.
    Struct(u32),
    /// An index into its uniform blocks.
    Block(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Type {
    pub base: Base,
    /// The length if it is an array. GLSL ES 3.00 has no arrays of arrays.
    pub length: Option<u32>,
}

impl From<Base> for Type {
    fn from(base: Base) -> Type {
        Type { base, length: None }
    }
}

impl Type {
    pub const VOID: Type = Type::of(Base::Void);
    pub const BOOL: Type = Type::sized(Scalar::Bool, 1);
    pub const INT: Type = Type::sized(Scalar::Int, 1);
    pub const FLOAT: Type = Type::sized(Scalar::Float, 1);

    const fn of(base: Base) -> Type {
        Type { base, length: None }
    }

    /// A vector, or a scalar if `size` is 1.
    pub const fn sized(scalar: Scalar, size: u8) -> Type {
        Type::of(Base::Vector(scalar, size))
    }

    pub const fn matrix(columns: u8, rows: u8) -> Type {
        Type::of(Base::Matrix { columns, rows })
    }

    pub fn is_array(self) -> bool {
        self.length.is_some()
    }

    pub fn element(self) -> Type {
        self.base.into()
    }

    /// The scalar that a scalar, vector or matrix consists of. None for all else.
    pub fn scalar(self) -> Option<Scalar> {
        match self {
            Type {
                length: Some(_), ..
            } => None,
            Type { base, .. } => base.scalar(),
        }
    }

    /// The number of scalars in a scalar, vector or matrix, and 1 for all else.
    pub fn components(self) -> u8 {
        self.base.components()
    }

    pub fn is_matrix(self) -> bool {
        matches!(self.base, Base::Matrix { .. }) && !self.is_array()
    }

    /// Whether it is a vector, and not a scalar.
    pub fn is_vector(self) -> bool {
        matches!(self.base, Base::Vector(_, size) if size > 1) && !self.is_array()
    }

    pub fn is_single(self) -> bool {
        matches!(self.base, Base::Vector(_, 1)) && !self.is_array()
    }

    pub fn is_integer(self) -> bool {
        matches!(self.scalar(), Some(Scalar::Int | Scalar::Uint))
    }

    /// Finds the type that a word of GLSL ES 3.00 stands for.
    pub fn from_name(name: &str) -> Option<Type> {
        let size = |digits: &str| match digits.as_bytes() {
            [size @ b'2'..=b'4'] => Some(size - b'0'),
            _ => None,
        };
        let vectors = [
            ("vec", Scalar::Float),
            ("ivec", Scalar::Int),
            ("uvec", Scalar::Uint),
            ("bvec", Scalar::Bool),
        ];
        for (prefix, scalar) in vectors {
            if let Some(digits) = name.strip_prefix(prefix) {
                return Some(Type::sized(scalar, size(digits)?));
            }
        }
        if let Some(digits) = name.strip_prefix("mat") {
            let (columns, rows) = digits.split_once('x').unwrap_or((digits, digits));
            return Some(Type::matrix(size(columns)?, size(rows)?));
        }
        Some(match name {
            "void" => Type::VOID,
            "float" => Type::FLOAT,
            "int" => Type::INT,
            "uint" => Type::sized(Scalar::Uint, 1),
            "bool" => Type::BOOL,
            _ => Base::Sampler(Sampler::from_name(name)?).into(),
        })
    }
}

impl Base {
    pub fn scalar(self) -> Option<Scalar> {
        match self {
            Base::Vector(scalar, _) => Some(scalar),
            Base::Matrix { .. } => Some(Scalar::Float),
            _ => None,
        }
    }

    pub fn components(self) -> u8 {
        match self {
            Base::Vector(_, size) => size,
            Base::Matrix { columns, rows } => columns * rows,
            _ => 1,
        }
    }
}

impl Sampler {
    fn from_name(name: &str) -> Option<Sampler> {
        let (scalar, rest) = match name.split_once("sampler")? {
            ("", rest) => (Scalar::Float, rest),
            ("i", rest) => (Scalar::Int, rest),
            ("u", rest) => (Scalar::Uint, rest),
            _ => return None,
        };
        let (rest, shadow) = match rest.strip_suffix("Shadow") {
            Some(rest) => (rest, true),
            None => (rest, false),
        };
        let dimension = match rest {
            "2D" => Dimension::D2,
            "3D" if !shadow => Dimension::D3,
            "Cube" => Dimension::Cube,
            "2DArray" => Dimension::D2Array,
            _ => return None,
        };
        (!shadow || scalar == Scalar::Float).then_some(Sampler {
            dimension,
            scalar,
            shadow,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Precision {
    Low,
    Medium,
    High,
}

impl Precision {
    pub fn name(self) -> &'static str {
        match self {
            Precision::Low => "lowp ",
            Precision::Medium => "mediump ",
            Precision::High => "highp ",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Field<'a> {
    pub name: &'a str,
    /// The number of the name.
    pub id: u32,
    pub ty: Type,
}

/// A struct or a uniform block.
#[derive(Clone, Debug)]
pub struct Struct<'a> {
    /// Empty if it has none.
    pub name: &'a str,
    /// What stands for its type in the printed shader.
    pub printed: String,
    pub fields: Vec<Field<'a>>,
    /// How deeply structs nest in it, itself included.
    pub depth: u32,
    /// The number of scalars in it. Samplers count as one.
    pub count: usize,
    pub has_arrays: bool,
    pub has_samplers: bool,
    /// Its size as std140 lays it out.
    pub bytes: u64,
}

impl Struct<'_> {
    pub fn field(&self, name: &str) -> Option<(usize, Type)> {
        let index = self.fields.iter().position(|field| field.name == name)?;
        Some((index, self.fields[index].ty))
    }
}

/// The structs and uniform blocks of a shader.
#[derive(Debug, Default)]
pub struct Types<'a> {
    pub structs: Vec<Struct<'a>>,
    pub blocks: Vec<Struct<'a>>,
}

impl<'a> Types<'a> {
    pub fn structure(&self, index: u32) -> &Struct<'a> {
        &self.structs[index as usize]
    }

    fn base_structure(&self, base: Base) -> Option<&Struct<'a>> {
        match base {
            Base::Struct(index) => Some(self.structure(index)),
            Base::Block(index) => Some(&self.blocks[index as usize]),
            _ => None,
        }
    }

    /// The struct or block that a type is, unless it is an array.
    pub fn members(&self, ty: Type) -> Option<&Struct<'a>> {
        self.base_structure(ty.base).filter(|_| !ty.is_array())
    }

    pub fn has_samplers(&self, ty: Type) -> bool {
        match ty.base {
            Base::Sampler(_) => true,
            Base::Struct(index) => self.structure(index).has_samplers,
            _ => false,
        }
    }

    /// Whether it is a struct with an array in it.
    pub fn hides_array(&self, ty: Type) -> bool {
        matches!(ty.base, Base::Struct(index) if self.structure(index).has_arrays)
    }

    /// The number of scalars in it. Samplers count as one.
    pub fn count(&self, ty: Type) -> usize {
        let one = match self.base_structure(ty.base) {
            Some(found) => found.count,
            None => ty.components().into(),
        };
        one.saturating_mul(ty.length.unwrap_or(1) as usize)
    }

    /// Its size and alignment in bytes as std140 lays it out.
    fn layout(&self, ty: Type) -> (u64, u64) {
        let (size, align) = match ty.base {
            Base::Void | Base::Sampler(_) => (0, 1),
            Base::Vector(_, 1) => (4, 4),
            Base::Vector(_, 2) => (8, 8),
            Base::Vector(_, size) => (u64::from(size) * 4, 16),
            Base::Matrix { columns, .. } => (u64::from(columns) * 16, 16),
            Base::Struct(_) | Base::Block(_) => (
                self.base_structure(ty.base).map_or(0, |found| found.bytes),
                16,
            ),
        };
        match ty.length {
            Some(length) => (size.next_multiple_of(16).saturating_mul(length.into()), 16),
            None => (size, align),
        }
    }

    pub fn bytes(&self, ty: Type) -> u64 {
        self.layout(ty).0
    }

    /// Puts together a struct out of its fields.
    pub fn make_struct(&self, name: &'a str, fields: Vec<Field<'a>>) -> Struct<'a> {
        let mut made = Struct {
            name,
            printed: String::new(),
            fields: Vec::new(),
            depth: 1,
            count: 0,
            has_arrays: false,
            has_samplers: false,
            bytes: 0,
        };
        for field in &fields {
            let (size, align) = self.layout(field.ty);
            made.bytes = (made.bytes.min(u64::MAX / 4))
                .next_multiple_of(align)
                .saturating_add(size);
            made.count = made.count.saturating_add(self.count(field.ty));
            made.has_arrays |= field.ty.is_array() || self.hides_array(field.ty);
            made.has_samplers |= self.has_samplers(field.ty);
            if let Base::Struct(index) = field.ty.base {
                made.depth = made.depth.max(self.structure(index).depth + 1);
            }
        }
        made.bytes = made.bytes.min(u64::MAX / 4).next_multiple_of(16);
        made.fields = fields;
        made
    }

    /// Prints a type without the length of the array that it may be.
    pub fn print(&self, ty: Type, out: &mut String) {
        let prefix = |scalar| match scalar {
            Scalar::Float => "",
            Scalar::Int => "i",
            Scalar::Uint => "u",
            Scalar::Bool => "b",
        };
        // Writing to a string cannot fail.
        let _ = match ty.base {
            Base::Void => write!(out, "void"),
            Base::Vector(scalar, 1) => write!(
                out,
                "{}",
                match scalar {
                    Scalar::Float => "float",
                    Scalar::Int => "int",
                    Scalar::Uint => "uint",
                    Scalar::Bool => "bool",
                }
            ),
            Base::Vector(scalar, size) => write!(out, "{}vec{size}", prefix(scalar)),
            Base::Matrix { columns, rows } if columns == rows => write!(out, "mat{columns}"),
            Base::Matrix { columns, rows } => write!(out, "mat{columns}x{rows}"),
            Base::Sampler(sampler) => write!(
                out,
                "{}sampler{}{}",
                prefix(sampler.scalar),
                match sampler.dimension {
                    Dimension::D2 => "2D",
                    Dimension::D3 => "3D",
                    Dimension::Cube => "Cube",
                    Dimension::D2Array => "2DArray",
                },
                if sampler.shadow { "Shadow" } else { "" }
            ),
            Base::Struct(_) | Base::Block(_) => {
                if let Some(found) = self.base_structure(ty.base) {
                    out.push_str(&found.printed);
                }
                Ok(())
            }
        };
    }

    /// How a type looks in a message.
    pub fn describe(&self, ty: Type) -> String {
        let mut text = String::new();
        match self.base_structure(ty.base) {
            Some(found) => text.push_str(found.name),
            None => self.print(ty, &mut text),
        }
        if let Some(length) = ty.length {
            let _ = write!(text, "[{length}]");
        }
        text
    }
}
