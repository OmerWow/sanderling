//! Types, variables, uniform blocks and functions.

use std::fmt::Write;
use std::rc::Rc;

use super::expressions::Expr;
use super::qualifiers::Qualifiers;
use super::{
    Current, Direction, Function, MOST_BYTES, MOST_PRIVATE_BYTES, Output, Parameter, Parser,
    Storage, Symbol, Token, TokenKind, Variable,
};
use crate::Stage;
use crate::builtins;
use crate::constant::Value;
use crate::log::{Place, Result, error};
use crate::types::{Base, Dimension, Field, Precision, Sampler, Scalar, Type};

/// How deeply structs may nest, by a rule of WebGL.
const DEEPEST_STRUCT: u32 = 4;
const LONGEST_ARRAY: i64 = 65536;
const MOST_PARAMETERS: usize = 1024;

/// What `layout(...) uniform;` has set for the blocks that follow.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Defaults {
    row_major: bool,
}

/// The precisions that types have before a shader sets others.
pub(super) fn first_precisions(stage: Stage) -> Vec<(Type, Precision)> {
    let sampler = |dimension| -> Type {
        Base::Sampler(Sampler {
            dimension,
            scalar: Scalar::Float,
            shadow: false,
        })
        .into()
    };
    let mut found = vec![
        (sampler(Dimension::D2), Precision::Low),
        (sampler(Dimension::Cube), Precision::Low),
    ];
    match stage {
        Stage::Vertex => {
            found.push((Type::FLOAT, Precision::High));
            found.push((Type::INT, Precision::High));
        }
        // It has none for floats.
        Stage::Fragment => found.push((Type::INT, Precision::Medium)),
    }
    found
}

/// The brackets behind a type or a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Length {
    Known(u32),
    /// The value of the variable decides.
    Open,
}

/// A type as it stands before the names of variables.
#[derive(Clone, Copy, Debug)]
struct Specifier {
    place: Place,
    /// Without the length.
    ty: Type,
    length: Option<Length>,
    /// Whether it defines a struct.
    defines: bool,
}

impl<'a> Parser<'a, '_> {
    /// Whether a declaration begins here, and not an expression.
    pub(super) fn sees_declaration(&self) -> bool {
        match self.peek().kind {
            TokenKind::Keyword(word) => matches!(
                word,
                "const"
                    | "in"
                    | "out"
                    | "inout"
                    | "uniform"
                    | "attribute"
                    | "varying"
                    | "centroid"
                    | "lowp"
                    | "mediump"
                    | "highp"
                    | "struct"
                    | "invariant"
                    | "precision"
                    | "flat"
                    | "smooth"
                    | "layout"
            ),
            TokenKind::Type(_) => !self.sees_constructor(),
            TokenKind::Name(name) => {
                matches!(self.lookup(name), Some(Symbol::Struct(_))) && !self.sees_constructor()
            }
            _ => false,
        }
    }

    /// Whether the type here is followed by the arguments of its constructor.
    fn sees_constructor(&self) -> bool {
        let mut next = 1;
        let mut depth = 0;
        loop {
            match self.peek_at(next).kind {
                TokenKind::Sign("[") => depth += 1,
                TokenKind::Sign("]") => depth -= 1,
                TokenKind::End => return false,
                kind if depth == 0 => return kind == TokenKind::Sign("("),
                _ => {}
            }
            next += 1;
        }
    }

    pub(super) fn precision_statement(&mut self) -> Result<()> {
        let precision = match self.next().kind {
            TokenKind::Keyword("lowp") => Precision::Low,
            TokenKind::Keyword("mediump") => Precision::Medium,
            TokenKind::Keyword("highp") => Precision::High,
            _ => {
                self.position -= 1;
                return self.unexpected();
            }
        };
        let Token {
            kind: TokenKind::Type(ty),
            place,
        } = self.next()
        else {
            self.position -= 1;
            return self.unexpected();
        };
        if !matches!(ty, Type::FLOAT | Type::INT) && !matches!(ty.base, Base::Sampler(_)) {
            let reason = "illegal type argument for default precision qualifier";
            return error(place, self.types.describe(ty), reason);
        }
        if let Some(scope) = self.precisions.last_mut() {
            scope.push((ty, precision));
        }
        self.expect(";")
    }

    /// The precision of a variable of some type, whether it is given or not.
    fn precision(
        &self,
        place: Place,
        ty: Type,
        given: Option<Precision>,
    ) -> Result<Option<Precision>> {
        let kind = match ty.base {
            Base::Vector(Scalar::Float, _) | Base::Matrix { .. } => Type::FLOAT,
            Base::Vector(Scalar::Int | Scalar::Uint, _) => Type::INT,
            Base::Sampler(_) => ty.element(),
            _ if given.is_some() => {
                let reason = "illegal type for precision qualifier";
                return error(place, self.types.describe(ty), reason);
            }
            _ => return Ok(None),
        };
        let mut known = self
            .precisions
            .iter()
            .rev()
            .flat_map(|scope| scope.iter().rev());
        let default = || {
            known
                .find(|(ty, _)| *ty == kind)
                .map(|(_, precision)| *precision)
        };
        match given.or_else(default) {
            Some(precision) => Ok(Some(precision)),
            None => error(place, self.types.describe(ty), "No precision specified"),
        }
    }

    /// Reads the type that a constructor names. The length is there for arrays, and known if the
    /// constructor says it.
    pub(super) fn constructed_type(&mut self) -> Result<(Type, Option<Option<u32>>)> {
        let specifier = self.specifier()?;
        let length = specifier.length.map(|length| match length {
            Length::Known(length) => Some(length),
            Length::Open => None,
        });
        if length.is_some() && !self.es3 {
            let reason = "array constructor supported in GLSL ES 3.00 and above only";
            return error(specifier.place, "[]", reason);
        }
        Ok((specifier.ty, length))
    }

    fn array_length(&mut self) -> Result<Option<Length>> {
        let place = self.place();
        if !self.eat("[") {
            return Ok(None);
        }
        let length = if self.eat("]") {
            if !self.es3 {
                let reason = "implicitly sized array supported in GLSL ES 3.00 and above only";
                return error(place, "[]", reason);
            }
            Length::Open
        } else {
            let length = self.conditional()?;
            self.out.truncate(length.start);
            self.expect("]")?;
            let value = match length.value.as_deref() {
                Some(&[value]) => value.integer(),
                _ => None,
            };
            Length::Known(match value {
                None => {
                    return error(
                        place,
                        "",
                        "array size must be a constant integer expression",
                    );
                }
                Some(..0) => return error(place, "", "array size must be non-negative"),
                Some(0) => return error(place, "", "array size must be greater than zero"),
                Some(value) if value > LONGEST_ARRAY => {
                    return error(place, "", "array size too large");
                }
                Some(value) => value as u32,
            })
        };
        if self.sees("[") {
            let reason = "arrays of arrays supported in GLSL ES 3.10 and above only";
            return error(place, "[]", reason);
        }
        Ok(Some(length))
    }

    /// The type with the length behind the type or the one behind the name, one of which must be
    /// known.
    fn with_length(
        &self,
        place: Place,
        specifier: &Specifier,
        own: Option<Length>,
    ) -> Result<Type> {
        let length = match (specifier.length, own) {
            (Some(_), Some(_)) => {
                return error(place, "[]", "cannot declare arrays of arrays");
            }
            (first, second) => first.or(second),
        };
        match length {
            None => Ok(specifier.ty),
            Some(Length::Known(length)) => Ok(Type {
                length: Some(length),
                ..specifier.ty
            }),
            Some(Length::Open) => error(place, "[]", "an array without a size"),
        }
    }

    fn specifier(&mut self) -> Result<Specifier> {
        let place = self.place();
        let mut defines = false;
        let ty = match self.next().kind {
            TokenKind::Keyword("struct") => {
                defines = true;
                self.structure(place)?
            }
            TokenKind::Type(ty) => ty,
            TokenKind::Name(name) => match self.lookup(name) {
                Some(Symbol::Struct(index)) => Base::Struct(index).into(),
                Some(_) => {
                    self.position -= 1;
                    return self.unexpected();
                }
                None => return error(place, self.name_text(name), "undeclared identifier"),
            },
            _ => {
                self.position -= 1;
                return self.unexpected();
            }
        };
        let length = self.array_length()?;
        Ok(Specifier {
            place,
            ty,
            length,
            defines,
        })
    }

    /// Reads a struct after the word itself.
    fn structure(&mut self, place: Place) -> Result<Type> {
        let name = match self.peek().kind {
            TokenKind::Name(name) => {
                self.position += 1;
                self.check_name(place, self.name_text(name))?;
                Some(name)
            }
            _ => None,
        };
        let text = name.map(|name| self.name_text(name)).unwrap_or_default();
        let index = self.types.structs.len() as u32;
        // Those in functions move out of them, so they need names that nothing else has.
        let printed = if self.at_global_level() {
            format!("_u{text}")
        } else {
            format!("s{index}_{text}")
        };
        self.expect("{")?;
        let mut body = String::from("{\n");
        let fields = self.fields(false, &mut body)?;
        body.push('}');
        let mut made = self.types.make_struct(text, fields);
        if made.depth > DEEPEST_STRUCT {
            let reason = format!(
                "Reference of struct type exceeds maximum allowed nesting level of {DEEPEST_STRUCT}"
            );
            return error(place, text, reason);
        }
        if made.bytes > MOST_BYTES {
            return error(place, text, "the struct is too large");
        }
        if let Some(name) = name {
            if !self.define(name, Symbol::Struct(index)) {
                return error(place, text, "redefinition of a struct");
            }
            let _ = writeln!(self.globals, "struct {printed} {body};");
            made.printed = printed;
        } else {
            made.printed = format!("struct {body}");
        }
        self.types.structs.push(made);
        Ok(Base::Struct(index).into())
    }

    /// Reads the fields of a struct or block after the opening brace, and prints them.
    fn fields(&mut self, in_block: bool, body: &mut String) -> Result<Vec<Field<'a>>> {
        let mut fields: Vec<Field<'a>> = Vec::new();
        loop {
            let qualifiers = self.field_qualifiers(in_block)?;
            if self.peek().kind == TokenKind::Keyword("struct") {
                let reason = "Embedded struct definitions are not allowed";
                return error(self.place(), "struct", reason);
            }
            let specifier = self.specifier()?;
            if specifier.length.is_some() && !self.es3 {
                return error(specifier.place, "[]", "first-class array not supported");
            }
            let element = specifier.ty;
            let precision = self.precision(specifier.place, element, qualifiers.precision)?;
            let row_major = qualifiers.layout.and_then(|layout| layout.row_major);
            loop {
                let place = self.place();
                let name = self.name()?;
                let text = self.name_text(name);
                self.check_name(place, text)?;
                let own = self.array_length()?;
                let ty = self.with_length(place, &specifier, own)?;
                if ty.base == Base::Void {
                    return error(place, text, "illegal use of type 'void'");
                }
                if in_block && matches!(ty.base, Base::Sampler(_)) {
                    let kind = self.types.describe(ty);
                    let reason = format!("{kind} types are not allowed in interface blocks");
                    return error(place, kind, reason);
                }
                body.push_str("  ");
                if in_block && matches!(ty.base, Base::Matrix { .. } | Base::Struct(_)) {
                    let by_row = row_major.unwrap_or(self.defaults.row_major);
                    body.push_str(if by_row {
                        "layout(row_major) "
                    } else {
                        "layout(column_major) "
                    });
                }
                body.push_str(precision.map_or("", Precision::name));
                self.types.print(ty, body);
                let _ = write!(body, " _u{text}");
                print_length(ty, body);
                body.push_str(";\n");
                fields.push(Field {
                    name: text,
                    id: name,
                    ty,
                });
                if !self.eat(",") {
                    break;
                }
            }
            self.expect(";")?;
            if self.eat("}") {
                break;
            }
        }
        let mut names: Vec<&str> = fields.iter().map(|field| field.name).collect();
        names.sort_unstable();
        if let Some(twice) = names.windows(2).find(|pair| pair[0] == pair[1]) {
            return error(self.place(), twice[0], "duplicate field name in structure");
        }
        Ok(fields)
    }

    fn field_qualifiers(&mut self, in_block: bool) -> Result<Qualifiers> {
        let qualifiers = self.qualifiers()?;
        let layout = qualifiers.layout.unwrap_or_default();
        let fits = if in_block {
            !qualifiers.invariant
                && !qualifiers.flat
                && !qualifiers.smooth
                && matches!(qualifiers.storage[..], [] | ["uniform"])
                && !layout.std140
                && layout.location.is_none()
        } else {
            !qualifiers.says_more_than_precision()
        };
        if !fits {
            let word = qualifiers.storage.first().copied().unwrap_or("layout");
            let reason = if in_block {
                "invalid qualifier on interface block member"
            } else {
                "invalid qualifier on struct member"
            };
            return error(qualifiers.place, word, reason);
        }
        Ok(qualifiers)
    }

    pub(super) fn global_declaration(&mut self) -> Result<()> {
        if self.eat_word("precision") {
            return self.precision_statement();
        }
        let qualifiers = self.qualifiers()?;
        if qualifiers.invariant
            && qualifiers.storage.is_empty()
            && matches!(self.peek_at(1).kind, TokenKind::Sign(";" | ","))
        {
            return self.invariant_statement(&qualifiers);
        }
        if self.sees(";") {
            return self.set_defaults(&qualifiers);
        }
        if matches!(self.peek().kind, TokenKind::Name(_))
            && self.peek_at(1).kind == TokenKind::Sign("{")
            && !qualifiers.storage.is_empty()
        {
            return self.uniform_block(&qualifiers);
        }
        let specifier = self.specifier()?;
        if self.peek_at(1).kind == TokenKind::Sign("(") {
            return self.function(&qualifiers, specifier);
        }
        let storage = self.global_storage(&qualifiers)?;
        self.variables(&qualifiers, specifier, storage)?;
        self.expect(";")
    }

    /// `invariant` for variables that are there already.
    fn invariant_statement(&mut self, qualifiers: &Qualifiers) -> Result<()> {
        if qualifiers.flat
            || qualifiers.smooth
            || qualifiers.layout.is_some()
            || qualifiers.precision.is_some()
        {
            return self.unexpected();
        }
        loop {
            let place = self.place();
            let name = self.name()?;
            let text = self.name_text(name);
            let Some(id) = self.find_variable(name) else {
                return error(place, text, "undeclared identifier declared as invariant");
            };
            let fits = match self.variable(id).storage {
                Storage::VaryingOut | Storage::Output | Storage::Special => true,
                Storage::VaryingIn => !self.es3,
                Storage::Given => !self.es3 && matches!(text, "gl_FragCoord" | "gl_PointCoord"),
                _ => false,
            };
            if !fits {
                return error(place, text, "Cannot be qualified as invariant.");
            }
            self.out.push_str("invariant ");
            self.print_variable(id);
            self.out.push_str(";\n");
            if !self.eat(",") {
                return self.expect(";");
            }
        }
    }

    /// `layout(...) uniform;`
    fn set_defaults(&mut self, qualifiers: &Qualifiers) -> Result<()> {
        let (Some(layout), ["uniform"], None, false) = (
            qualifiers.layout,
            &qualifiers.storage[..],
            qualifiers.precision,
            qualifiers.invariant || qualifiers.flat || qualifiers.smooth,
        ) else {
            return error(
                qualifiers.place,
                ";",
                "Error during layout qualifier parsing.",
            );
        };
        if layout.location.is_some() {
            let reason = "invalid layout qualifier: only valid on program inputs and outputs";
            return error(qualifiers.place, "location", reason);
        }
        if let Some(row_major) = layout.row_major {
            self.defaults.row_major = row_major;
        }
        self.expect(";")
    }

    fn uniform_block(&mut self, qualifiers: &Qualifiers) -> Result<()> {
        let place = self.place();
        let name = self.name()?;
        let text = self.name_text(name);
        if !self.es3 {
            self.position -= 1;
            return self.unexpected();
        }
        if qualifiers.storage != ["uniform"] {
            let reason = "invalid qualifier: interface blocks must be uniform in version lower \
                          than GLSL ES 3.10";
            return error(place, qualifiers.storage.join(" "), reason);
        }
        if qualifiers.invariant || qualifiers.flat || qualifiers.smooth {
            return error(place, text, "invalid qualifier combination");
        }
        let layout = qualifiers.layout.unwrap_or_default();
        if layout.location.is_some() {
            let reason = "invalid layout qualifier: only valid on program inputs and outputs";
            return error(place, "location", reason);
        }
        self.check_name(place, text)?;
        if !self.define(name, Symbol::Block) {
            return error(place, text, "redefinition of an interface block name");
        }
        self.expect("{")?;
        let outer = self.defaults;
        if let Some(row_major) = layout.row_major {
            self.defaults.row_major = row_major;
        }
        let mut body = String::from("{\n");
        let fields = self.fields(true, &mut body)?;
        self.defaults = outer;
        let block = self.types.make_struct(text, fields);
        if block.bytes > MOST_BYTES {
            return error(place, text, "the block is too large");
        }
        let _ = write!(self.out, "layout(std140) uniform _u{text}{body}}}");
        let index = self.types.blocks.len() as u32;
        self.types.blocks.push(block);
        if self.eat(";") {
            self.out.push_str(";\n");
            for field in self.types.blocks[index as usize].fields.clone() {
                self.declare(place, field.id, field.ty, Storage::Block, None)?;
            }
            return Ok(());
        }
        let place = self.place();
        let instance = self.name()?;
        let own = self.array_length()?;
        let specifier = Specifier {
            place,
            ty: Base::Block(index).into(),
            length: None,
            defines: false,
        };
        let ty = self.with_length(place, &specifier, own)?;
        self.declare(place, instance, ty, Storage::Block, None)?;
        let _ = write!(self.out, " _u{}", self.name_text(instance));
        print_length(ty, &mut self.out);
        self.out.push_str(";\n");
        self.expect(";")
    }

    /// Gives a name to a variable that has been checked.
    fn declare(
        &mut self,
        place: Place,
        name: u32,
        ty: Type,
        storage: Storage,
        value: Option<Rc<[Value]>>,
    ) -> Result<u32> {
        let text = self.name_text(name);
        self.check_name(place, text)?;
        let id = self.variables.len() as u32;
        if !self.define(name, Symbol::Variable(id)) {
            return error(place, text, "redefinition");
        }
        self.variables.push(Variable {
            name: text,
            ty,
            storage,
            value,
            counts: false,
        });
        Ok(id)
    }

    /// Reads the declaration of locals without its semicolon. Returns the variable if there is
    /// just one and it begins with a known number.
    pub(super) fn local_variables(&mut self) -> Result<Option<u32>> {
        let qualifiers = self.qualifiers()?;
        let storage = match qualifiers.storage[..] {
            [] => Storage::Private,
            ["const"] => Storage::Const,
            _ => {
                let reason = "Local variables can only use the const storage qualifier.";
                return error(qualifiers.place, qualifiers.storage.join(" "), reason);
            }
        };
        let specifier = self.specifier()?;
        if self.peek_at(1).kind == TokenKind::Sign("(") {
            let reason = "local function prototype declarations are not allowed";
            return error(specifier.place, "function", reason);
        }
        self.variables(&qualifiers, specifier, storage)
    }

    /// Reads the variable that the condition of a loop declares.
    pub(super) fn condition_variable(&mut self) -> Result<()> {
        let qualifiers = self.qualifiers()?;
        let specifier = self.specifier()?;
        let place = self.place();
        if !matches!(qualifiers.storage[..], [] | ["const"])
            || specifier.ty != Type::BOOL
            || specifier.length.is_some()
        {
            return error(place, "", "boolean expression expected");
        }
        self.out.push_str("bool ");
        let declared = self.declarator(&specifier, Storage::Private)?;
        if self.variable(declared.id).ty != Type::BOOL || !declared.has_value {
            return error(place, "", "boolean expression expected");
        }
        Ok(())
    }

    fn variables(
        &mut self,
        qualifiers: &Qualifiers,
        specifier: Specifier,
        storage: Storage,
    ) -> Result<Option<u32>> {
        let layout = qualifiers.layout.unwrap_or_default();
        if layout.std140 || layout.row_major.is_some() {
            let reason = "layout qualifier only valid for interface blocks";
            return error(qualifiers.place, "layout", reason);
        }
        if let Some((place, _)) = layout.location
            && !(self.es3 && matches!(storage, Storage::Attribute | Storage::Output))
        {
            let reason = "invalid layout qualifier: only valid on program inputs and outputs";
            return error(place, "location", reason);
        }
        let place = specifier.place;
        let precision = self.precision(place, specifier.ty, qualifiers.precision)?;
        if specifier.length.is_some() && !self.es3 {
            return error(place, "first-class array", "not supported");
        }
        if self.sees(";") {
            // It declares a type, or nothing at all, but has to follow the rules.
            if specifier.length == Some(Length::Open) {
                let reason = "empty array declaration needs to specify a size";
                return error(place, "", reason);
            }
            let ty = self.with_length(place, &specifier, None)?;
            self.check_interface(place, ty, storage, qualifiers.flat)?;
            if !self.at_global_level() {
                // It can be all that an `if` has.
                self.out.push_str(";\n");
            }
            return Ok(None);
        }
        let prefix = self.variable_prefix(qualifiers, specifier.ty, precision);
        let mut printed = false;
        let mut count = 0;
        let mut first = None;
        loop {
            count += 1;
            let start = self.out.len();
            self.out.push_str(if printed { ", " } else { &prefix });
            let place = self.place();
            let declared = self.declarator(&specifier, storage)?;
            if !matches!(storage, Storage::Private | Storage::Const) {
                let ty = self.variable(declared.id).ty;
                self.check_interface(place, ty, storage, qualifiers.flat)?;
                self.add_interface(place, declared.id, layout.location)?;
            }
            // A constant that is a plain number stands for itself wherever it is used.
            let variable = self.variable(declared.id);
            if storage == Storage::Const
                && variable.value.is_some()
                && variable.ty.scalar().is_some()
            {
                self.out.truncate(start);
            } else {
                printed = true;
            }
            first.get_or_insert(declared);
            if !self.eat(",") {
                break;
            }
            if let Some((place, _)) = layout.location {
                let reason =
                    "location must only be specified for a single input or output variable";
                return error(place, "location", reason);
            }
        }
        self.out.push_str(";\n");
        let only = first.filter(|first| count == 1 && first.begins_with_constant);
        Ok(only.map(|only| only.id))
    }

    /// What stands before the names of variables.
    fn variable_prefix(
        &self,
        qualifiers: &Qualifiers,
        ty: Type,
        precision: Option<Precision>,
    ) -> String {
        let mut prefix = String::new();
        if let Some((_, location)) = qualifiers.layout.and_then(|layout| layout.location) {
            let _ = write!(prefix, "layout(location = {location}) ");
        }
        if qualifiers.invariant {
            prefix.push_str("invariant ");
        }
        if qualifiers.flat {
            prefix.push_str("flat ");
        }
        for word in &qualifiers.storage {
            prefix.push_str(word);
            prefix.push(' ');
        }
        prefix.push_str(precision.map_or("", Precision::name));
        self.types.print(ty, &mut prefix);
        prefix.push(' ');
        prefix
    }

    /// Reads a variable with its length and value.
    fn declarator(&mut self, specifier: &Specifier, storage: Storage) -> Result<Declared> {
        let place = self.place();
        let name = self.name()?;
        let text = self.name_text(name);
        self.check_name(place, text)?;
        let own = self.array_length()?;
        let global = self.at_global_level();
        let private = matches!(storage, Storage::Private | Storage::Const);
        if specifier.ty.base == Base::Void {
            return error(place, text, "illegal use of type 'void'");
        }
        if storage != Storage::Uniform && self.types.has_samplers(specifier.ty) {
            let kind = self.types.describe(specifier.ty);
            return error(place, kind.clone(), format!("{kind}s must be uniform"));
        }
        let print_name = |parser: &mut Self, ty| {
            let _ = write!(parser.out, "_u{text}");
            print_length(ty, &mut parser.out);
        };
        let equals = self.place();
        if !self.eat("=") {
            if storage == Storage::Const {
                let reason = "variables with qualifier 'const' must be initialized";
                return error(place, text, reason);
            }
            let ty = self.with_length(place, specifier, own)?;
            self.count_bytes(place, text, ty, private)?;
            print_name(self, ty);
            let id = self.declare(place, name, ty, storage, None)?;
            return Ok(Declared {
                id,
                begins_with_constant: false,
                has_value: false,
            });
        }
        if !private {
            return error(place, text, "cannot initialize this type of qualifier");
        }
        // The value can decide the length, which stands before it.
        let before = self.out.len();
        self.in_global_value = global;
        let value = self.assignment()?;
        self.in_global_value = false;
        let open = match (specifier.length, own) {
            (Some(_), Some(_)) => false,
            (first, second) => first.or(second) == Some(Length::Open),
        };
        let ty = if open && value.ty.is_array() {
            Type {
                length: value.ty.length,
                ..specifier.ty
            }
        } else {
            self.with_length(place, specifier, own)?
        };
        if (ty.is_array() || self.types.hides_array(ty)) && !self.es3 {
            return error(equals, "=", "Invalid operation for arrays");
        }
        if ty != value.ty {
            let [from, to] = [value.ty, ty].map(|ty| self.types.describe(ty));
            let reason = format!("cannot convert from '{from}' to '{to}'");
            return error(equals, "=", reason);
        }
        if storage == Storage::Const && value.value.is_none() {
            let to = self.types.describe(ty);
            return error(
                equals,
                "=",
                format!("assigning non-constant to 'const {to}'"),
            );
        }
        if global {
            self.check_global_value(equals, &value)?;
        }
        self.count_bytes(place, text, ty, private)?;
        let printed = self.out.split_off(before);
        print_name(self, ty);
        self.out.push_str(" = ");
        self.out.push_str(&printed);
        let begins_with_constant = value.value.is_some();
        let known = value.value.filter(|_| storage == Storage::Const);
        let id = self.declare(place, name, ty, storage, known)?;
        Ok(Declared {
            id,
            begins_with_constant,
            has_value: true,
        })
    }

    fn check_global_value(&mut self, place: Place, value: &Expr) -> Result<()> {
        if value.value.is_some() {
            return Ok(());
        }
        if self.es3 || value.effects {
            let reason = "global variable initializers must be constant expressions";
            return error(place, "=", reason);
        }
        let reason = "global variable initializers should be constant expressions (uniforms and \
                      globals are allowed in global initializers for legacy compatibility)";
        self.log.warn(place, "=", reason);
        Ok(())
    }

    /// Keeps variables within the memory that a shader may take for each vertex and pixel.
    fn count_bytes(&mut self, place: Place, name: &str, ty: Type, private: bool) -> Result<()> {
        let bytes = self.types.bytes(ty);
        if private {
            self.private_bytes = self.private_bytes.saturating_add(bytes);
            if bytes > MOST_PRIVATE_BYTES {
                let reason = "Size of declared private variable exceeds implementation-defined \
                              limit";
                return error(place, name, reason);
            }
        }
        if bytes > MOST_BYTES {
            let reason = "Size of declared variable exceeds implementation-defined limit";
            return error(place, name, reason);
        }
        Ok(())
    }

    /// Checks the type of a variable that goes into or out of the shader.
    fn check_interface(&self, place: Place, ty: Type, storage: Storage, flat: bool) -> Result<()> {
        let word = match storage {
            Storage::Attribute if self.es3 => "in",
            Storage::Attribute => "attribute",
            Storage::VaryingIn if self.es3 => "in",
            Storage::VaryingOut if self.es3 => "out",
            Storage::VaryingIn | Storage::VaryingOut => "varying",
            Storage::Output => "out",
            _ => return Ok(()),
        };
        let refuse = |reason: &str| error(place, word, reason);
        let scalar = ty.base.scalar();
        if scalar == Some(Scalar::Bool) {
            return refuse("cannot be bool");
        }
        if !self.es3 && scalar != Some(Scalar::Float) {
            return refuse("must be a float, or a vector or matrix of floats");
        }
        match storage {
            Storage::Attribute if ty.is_array() => return refuse("cannot be array"),
            Storage::Output if matches!(ty.base, Base::Matrix { .. }) => {
                return refuse("cannot be matrix");
            }
            Storage::Attribute | Storage::Output => {
                return match scalar {
                    None => refuse("cannot be a structure"),
                    Some(_) => Ok(()),
                };
            }
            _ => {}
        }
        let mut integers = matches!(scalar, Some(Scalar::Int | Scalar::Uint));
        if let Base::Struct(index) = ty.base {
            if ty.is_array() {
                return refuse("cannot declare arrays of structs of this qualifier");
            }
            for field in &self.types.structure(index).fields {
                if field.ty.is_array() {
                    return refuse("cannot be a structure containing an array");
                }
                match field.ty.scalar() {
                    None => return refuse("cannot be a structure containing a structure"),
                    Some(Scalar::Bool) => {
                        return refuse("cannot be a structure containing a bool");
                    }
                    Some(Scalar::Float) => {}
                    Some(Scalar::Int | Scalar::Uint) => integers = true,
                }
            }
        }
        if integers && !flat {
            return refuse("must use 'flat' interpolation here");
        }
        Ok(())
    }

    /// Notes what the end of the shader has to check about a variable that goes in or out.
    fn add_interface(
        &mut self,
        place: Place,
        id: u32,
        location: Option<(Place, u32)>,
    ) -> Result<()> {
        let Variable {
            name, ty, storage, ..
        } = *self.variable(id);
        let location = location.map(|(_, location)| location);
        match storage {
            Storage::Uniform => self.uniforms.push(ty),
            Storage::Output => self.outputs.push(Output {
                name,
                place,
                location,
                length: ty.length.unwrap_or(1),
            }),
            Storage::Attribute => {
                let columns = match ty.base {
                    Base::Matrix { columns, .. } => columns,
                    _ => 1,
                };
                let end = location.map(|location| location.saturating_add(columns.into()));
                if end.is_some_and(|end| end > self.settings.limits.vertex_attributes) {
                    let reason = "attribute location is out of range";
                    return error(place, name, reason);
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Reads a function from its name on, with or without a body.
    fn function(&mut self, qualifiers: &Qualifiers, specifier: Specifier) -> Result<()> {
        let place = self.place();
        let name = self.name()?;
        let text = self.name_text(name);
        self.check_name(place, text)?;
        if qualifiers.says_more_than_precision() {
            let word = qualifiers.storage.first().copied().unwrap_or("invariant");
            return error(place, word, "no qualifiers allowed for function return");
        }
        let precision = self.precision(specifier.place, specifier.ty, qualifiers.precision)?;
        let result = self.with_length(place, &specifier, None)?;
        if self.types.has_samplers(result) {
            let kind = self.types.describe(result);
            let reason = format!("{kind}s can't be function return values");
            return error(place, kind, reason);
        }
        let whole = !result.is_array() && !self.types.hides_array(result);
        if !whole && (!self.es3 || result.base == Base::Void) {
            let reason = "arrays can't be function return values";
            return error(place, self.types.describe(result), reason);
        }
        let mut header = String::from(precision.map_or("", Precision::name));
        self.types.print(result, &mut header);
        print_length(result, &mut header);
        let _ = match text {
            "main" => write!(header, " main("),
            _ => write!(header, " _u{text}("),
        };
        self.expect("(")?;
        // The parameters and the body share a scope.
        self.scoped(|parser| {
            let parameters = parser.parameters(&mut header)?;
            header.push(')');
            if text == "main" && !parameters.is_empty() {
                return error(place, text, "function cannot take any parameter(s)");
            }
            if text == "main" && result != Type::VOID {
                return error(place, text, "main function cannot return a value");
            }
            let id = parser.add_function(place, name, result, parameters)?;
            if parser.eat(";") {
                return Ok(());
            }
            if !parser.sees("{") {
                return parser.unexpected();
            }
            if parser.functions[id as usize].text.is_some() {
                return error(place, text, "function already has a body");
            }
            parser.current = Current {
                result: Some(result),
                ..Current::default()
            };
            parser.out.push_str(&header);
            parser.out.push(' ');
            parser.block()?;
            let current = std::mem::take(&mut parser.current);
            if result != Type::VOID && !current.returns {
                return error(place, text, "function does not return a value:");
            }
            let function = &mut parser.functions[id as usize];
            function.text = Some(std::mem::take(&mut parser.out));
            function.calls = current.calls;
            function.calls.sort_unstable();
            function.calls.dedup();
            Ok(())
        })
    }

    /// Reads parameters after the opening bracket, up to the closing one.
    fn parameters(&mut self, header: &mut String) -> Result<Vec<Parameter>> {
        let mut found = Vec::new();
        if self.eat(")") {
            return Ok(found);
        }
        if self.peek().kind == TokenKind::Type(Type::VOID)
            && self.peek_at(1).kind == TokenKind::Sign(")")
        {
            self.position += 2;
            return Ok(found);
        }
        loop {
            let qualifiers = self.qualifiers()?;
            let (direction, constant) = match qualifiers.storage[..] {
                [] | ["in"] => (Direction::In, false),
                ["const"] | ["const", "in"] => (Direction::In, true),
                ["out"] => (Direction::Out, false),
                ["inout"] => (Direction::InOut, false),
                _ => {
                    let word = qualifiers.storage.join(" ");
                    return error(qualifiers.place, word, "invalid parameter qualifier");
                }
            };
            let specifier = self.specifier()?;
            let place = specifier.place;
            if specifier.defines {
                let reason = "Function parameter type cannot be a structure definition";
                return error(place, "struct", reason);
            }
            let precision = self.precision(place, specifier.ty, qualifiers.precision)?;
            let name = match self.peek().kind {
                TokenKind::Name(_) => Some(self.name()?),
                _ => None,
            };
            let own = self.array_length()?;
            let ty = self.with_length(place, &specifier, own)?;
            if ty.base == Base::Void {
                return error(
                    place,
                    "void",
                    "cannot be a parameter type except for '(void)'",
                );
            }
            if direction != Direction::In && self.types.has_samplers(ty) {
                let kind = self.types.describe(ty);
                return error(place, kind, "opaque types cannot be output parameters");
            }
            self.count_bytes(place, "", ty, false)?;
            if !found.is_empty() {
                header.push_str(", ");
            }
            header.push_str(match direction {
                Direction::In => "in ",
                Direction::Out => "out ",
                Direction::InOut => "inout ",
            });
            header.push_str(precision.map_or("", Precision::name));
            self.types.print(ty, header);
            if let Some(name) = name {
                let storage = if constant {
                    Storage::ConstIn
                } else {
                    Storage::Private
                };
                self.declare(place, name, ty, storage, None)?;
                let _ = write!(header, " _u{}", self.name_text(name));
            }
            print_length(ty, header);
            found.push(Parameter { ty, direction });
            if found.len() > MOST_PARAMETERS {
                return error(place, "", "function has too many parameters");
            }
            if self.eat(")") {
                return Ok(found);
            }
            self.expect(",")?;
        }
    }

    /// Finds the function that a header names, or adds it.
    fn add_function(
        &mut self,
        place: Place,
        name: u32,
        result: Type,
        parameters: Vec<Parameter>,
    ) -> Result<u32> {
        let text = self.name_text(name);
        let types: Vec<Type> = parameters.iter().map(|parameter| parameter.ty).collect();
        if self.es3 && builtins::is_builtin(text, self.caller) {
            let reason = "Name of a built-in function cannot be redeclared as function";
            return error(place, text, reason);
        }
        if builtins::result(text, &types, self.caller).is_some() {
            return error(place, text, "built-in functions cannot be redefined");
        }
        match self.symbols[name as usize].first() {
            Some((1, Symbol::Function)) => {}
            // The scope of the parameters is open already.
            Some((1, _)) => return error(place, text, "redefinition of a function"),
            _ => {
                self.symbols[name as usize].insert(0, (1, Symbol::Function));
                self.scopes[0].push(name);
            }
        }
        self.spend(self.overloads.get(text).map_or(0, Vec::len) * (types.len() + 1))?;
        let overloads = self.overloads.get(text).into_iter().flatten();
        let known = overloads.copied().find(|id| {
            let known = &self.functions[*id as usize].parameters;
            known
                .iter()
                .map(|parameter| parameter.ty)
                .eq(types.iter().copied())
        });
        if let Some(id) = known {
            let function = &self.functions[id as usize];
            if function.result != result {
                let reason = "function must have the same return type in all of its declarations";
                return error(place, text, reason);
            }
            let same = |(a, b): (&Parameter, &Parameter)| a.direction == b.direction;
            if !function.parameters.iter().zip(&parameters).all(same) {
                let reason = "function must have the same parameter qualifiers in all of its \
                              declarations";
                return error(place, text, reason);
            }
            if !self.es3 && self.sees(";") {
                let reason = "duplicate function prototype declarations are not allowed";
                return error(place, text, reason);
            }
            return Ok(id);
        }
        if text == "main" && self.overloads.contains_key("main") {
            return error(place, text, "function cannot be overloaded");
        }
        let id = self.functions.len() as u32;
        self.functions.push(Function {
            name: text,
            result,
            parameters,
            text: None,
            calls: Vec::new(),
        });
        self.overloads.entry(text).or_default().push(id);
        Ok(id)
    }
}

/// A variable that has just been read.
struct Declared {
    id: u32,
    /// Whether its value is a known number, though it may change later.
    begins_with_constant: bool,
    has_value: bool,
}

/// Prints the length of an array, which goes behind the name.
fn print_length(ty: Type, out: &mut String) {
    if let Some(length) = ty.length {
        // Writing to a string cannot fail.
        let _ = write!(out, "[{length}]");
    }
}
