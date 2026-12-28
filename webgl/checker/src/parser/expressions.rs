//! Expressions, apart from calls.

use std::fmt::Write;
use std::rc::Rc;

use super::{DEEPEST, Parser, Storage, Symbol, TokenKind, Variable};
use crate::Stage;
use crate::constant::{self, Value};
use crate::log::{Place, Result, error, whole_error};
use crate::numbers::{read_float, read_integer};
use crate::types::{Base, Field, Scalar, Type};

/// The most values that a constant may consist of. A larger one goes beyond what variables may
/// take, so nothing can keep it.
const MOST_VALUES: usize = 1 << 18;
/// How many steps the values of constants and the search for names in structs and overloads may
/// take in a whole shader, so that none takes long to check.
const MOST_WORK: usize = 1 << 26;

/// What is known about an expression that has been printed.
#[derive(Clone, Debug)]
pub(super) struct Expr {
    pub ty: Type,
    /// Where it begins in what is printed.
    pub start: usize,
    /// Its value if it is constant.
    pub value: Known,
    /// Whether it has nothing in it but constants and variables that count loops. Only such an
    /// expression can be an index in GLSL ES 1.00.
    pub is_index: bool,
    /// Whether it writes to variables or calls functions of the shader.
    pub effects: bool,
    /// The variable if it is nothing else.
    pub variable: Option<u32>,
    pub target: Target,
    pub depth: u32,
    pub shape: Shape,
}

/// Whether an expression can be written to.
#[derive(Clone, Copy, Debug)]
pub(super) enum Target {
    /// It is a part of this variable.
    Variable(u32),
    /// It names a component of a vector twice.
    Twice,
    None,
}

/// What the head of a loop can consist of in GLSL ES 1.00.
#[derive(Clone, Copy, Debug)]
pub(super) enum Shape {
    Other,
    /// A comparison whose left side may be a variable, and whose right side may be constant.
    Comparison {
        left: Option<u32>,
        constant: bool,
    },
    /// `++`, `--`, `+=` or `-=`, by an amount that may be constant.
    Step {
        target: Option<u32>,
        constant: bool,
    },
}

/// How strongly an operator between two operands binds. None for all other signs.
fn strength(sign: &str) -> Option<u8> {
    Some(match sign {
        "||" => 1,
        "^^" => 2,
        "&&" => 3,
        "|" => 4,
        "^" => 5,
        "&" => 6,
        "==" | "!=" => 7,
        "<" | ">" | "<=" | ">=" => 8,
        "<<" | ">>" => 9,
        "+" | "-" => 10,
        "*" | "/" | "%" => 11,
        _ => return None,
    })
}

/// The type of an operation on each component, where one side may be a single scalar.
fn mixed_type(left: Type, right: Type) -> Option<Type> {
    let scalar = left.scalar()?;
    if scalar == Scalar::Bool || right.scalar()? != scalar {
        None
    } else if left == right || right.is_single() {
        Some(left)
    } else {
        left.is_single().then_some(right)
    }
}

fn product_type(left: Type, right: Type) -> Option<Type> {
    let float = |size| Type::sized(Scalar::Float, size);
    match (left.base, right.base) {
        (
            Base::Matrix { columns, rows },
            Base::Matrix {
                columns: more,
                rows: inner,
            },
        ) => (columns == inner).then(|| Type::matrix(more, rows)),
        (Base::Matrix { columns, rows }, Base::Vector(Scalar::Float, size)) if size > 1 => {
            (columns == size).then(|| float(rows))
        }
        (Base::Vector(Scalar::Float, size), Base::Matrix { columns, rows }) if size > 1 => {
            (rows == size).then(|| float(columns))
        }
        _ => mixed_type(left, right),
    }
}

impl<'a> Parser<'a, '_> {
    /// Reads an expression, with commas.
    pub(super) fn expression(&mut self) -> Result<Expr> {
        let mut result = self.assignment()?;
        loop {
            let place = self.place();
            if !self.eat(",") {
                return Ok(result);
            }
            self.out.push_str(", ");
            let last = self.assignment()?;
            for ty in [result.ty, last.ty] {
                self.check_not_block(place, ",", ty)?;
                let whole = !ty.is_array() && !self.types.hides_array(ty) && ty != Type::VOID;
                if self.settings.webgl2 && !whole {
                    let reason = "sequence operator is not allowed for void, arrays, or structs \
                                  containing arrays";
                    return error(place, ",", reason);
                }
            }
            // GLSL ES 3.00 has no constants with commas.
            let known = !self.es3 && result.value.is_some();
            let value = last.value.clone().filter(|_| known);
            result = self.join(last.ty, value, &[&result, &last])?;
        }
    }

    pub(super) fn assignment(&mut self) -> Result<Expr> {
        self.nested(|parser| {
            let target = parser.conditional()?;
            let TokenKind::Sign(sign) = parser.peek().kind else {
                return Ok(target);
            };
            let op = match sign.strip_suffix('=') {
                Some("") => "",
                Some(op) if strength(op).is_some_and(|strength| strength != 8) => op,
                _ => return Ok(target),
            };
            // `==` ends with the sign of an assignment too.
            if sign == "==" {
                return Ok(target);
            }
            let place = parser.next().place;
            parser.check_writable(place, sign, &target)?;
            let _ = write!(parser.out, " {sign} ");
            let value = parser.assignment()?;
            let ty = if op.is_empty() {
                parser.check_copy(place, sign, target.ty)?;
                Some(value.ty)
            } else {
                parser.check_operator(place, op)?;
                parser.binary_type(op, target.ty, value.ty)
            };
            if ty != Some(target.ty) {
                return parser.mismatch(place, sign, target.ty, value.ty);
            }
            let shape = match sign {
                "+=" | "-=" => Shape::Step {
                    target: target.variable,
                    constant: value.value.is_some(),
                },
                _ => Shape::Other,
            };
            Ok(Expr {
                effects: true,
                is_index: false,
                shape,
                ..parser.join(target.ty, None, &[&target, &value])?
            })
        })
    }

    fn mismatch<T>(&self, place: Place, sign: &str, left: Type, right: Type) -> Result<T> {
        let [left, right] = [left, right].map(|ty| self.types.describe(ty));
        let reason = format!(
            "wrong operand types - no operation '{sign}' exists that takes a left-hand operand of \
             type '{left}' and a right operand of type '{right}' (or there is no acceptable \
             conversion)"
        );
        error(place, sign, reason)
    }

    /// Checks that values of a type can be copied or compared as a whole.
    fn check_copy(&self, place: Place, sign: &str, ty: Type) -> Result<()> {
        self.check_not_block(place, sign, ty)?;
        if ty == Type::VOID {
            return error(place, sign, "operation with void operands");
        }
        if self.types.has_samplers(ty) {
            return error(
                place,
                sign,
                "Invalid operation for variables with an opaque type",
            );
        }
        if !self.es3 && (ty.is_array() || self.types.hides_array(ty)) {
            return error(place, sign, "Invalid operation for arrays");
        }
        Ok(())
    }

    fn check_not_block(&self, place: Place, sign: &str, ty: Type) -> Result<()> {
        if matches!(ty.base, Base::Block(_)) {
            return error(place, sign, "Invalid operation for interface blocks");
        }
        Ok(())
    }

    /// Refuses operators that GLSL ES 1.00 only reserves.
    fn check_operator(&self, place: Place, op: &str) -> Result<()> {
        if !self.es3 && matches!(op, "%" | "&" | "|" | "^" | "~" | "<<" | ">>") {
            let reason = "operator supported in GLSL ES 3.00 and above only";
            return error(place, op, reason);
        }
        Ok(())
    }

    pub(super) fn check_writable(&mut self, place: Place, sign: &str, target: &Expr) -> Result<()> {
        let refuse = |reason: &str| error(place, sign, format!("l-value required ({reason})"));
        let id = match target.target {
            Target::Variable(id) => id,
            Target::Twice => {
                return refuse("illegal use of a swizzle that names a component twice");
            }
            Target::None => return refuse("this is not a variable"),
        };
        let variable = self.variable(id);
        match variable.storage {
            Storage::Private | Storage::VaryingOut | Storage::Output | Storage::Special => {}
            Storage::Const | Storage::ConstIn => return refuse("can't modify a const"),
            Storage::Uniform | Storage::Block => return refuse("can't modify a uniform"),
            Storage::Attribute => return refuse("can't modify an attribute"),
            Storage::VaryingIn => return refuse("can't modify a varying"),
            Storage::Given => return refuse("can't modify a value of the language"),
        }
        if variable.counts {
            let reason = "Loop index cannot be statically assigned to within the body of the loop";
            return error(place, variable.name, reason);
        }
        Ok(())
    }

    /// Puts together what is known about an expression from its parts, the first of which stands
    /// first. If its value is known, this takes the place of what has been printed.
    pub(super) fn join(&mut self, ty: Type, value: Known, parts: &[&Expr]) -> Result<Expr> {
        let start = parts.first().map_or(self.out.len(), |first| first.start);
        let deepest = parts.iter().map(|part| part.depth).max();
        let mut depth = deepest.unwrap_or(0) + 1;
        if value.is_some() {
            depth = 1;
        }
        if self.depth + depth > DEEPEST {
            return whole_error("Expression too complex.");
        }
        let result = Expr {
            ty,
            start,
            is_index: parts.iter().all(|part| part.is_index),
            effects: parts.iter().any(|part| part.effects),
            value,
            variable: None,
            target: Target::None,
            depth,
            shape: Shape::Other,
        };
        self.print_value(&result);
        Ok(result)
    }

    /// Lets the value of an expression take the place of what has been printed for it, if it is
    /// known and simple.
    fn print_value(&mut self, expr: &Expr) {
        let (Some(values), Some(scalar)) = (&expr.value, expr.ty.scalar()) else {
            return;
        };
        self.out.truncate(expr.start);
        if let [value] = values[..] {
            let start = self.out.len();
            value.print(&mut self.out);
            if self.out[start..].starts_with('-') {
                self.out.insert(start, '(');
                self.out.push(')');
            }
            return;
        }
        self.types.print(expr.ty, &mut self.out);
        self.out.push('(');
        // One is enough for a vector of the same.
        let same = values.iter().all(|value| *value == values[0]);
        let count = if same && expr.ty.is_vector() && scalar != Scalar::Bool {
            1
        } else {
            values.len()
        };
        for (index, value) in values[..count].iter().enumerate() {
            if index > 0 {
                self.out.push_str(", ");
            }
            value.print(&mut self.out);
        }
        self.out.push(')');
    }

    /// Gives a value to an expression if it is constant.
    pub(super) fn with_value(&mut self, expr: Expr, value: Known) -> Result<Expr> {
        let result = Expr {
            depth: if value.is_some() { 1 } else { expr.depth },
            value,
            ..expr
        };
        self.print_value(&result);
        Ok(result)
    }

    /// Notes how much work it takes to know a value, and forgets values that are too large.
    pub(super) fn keep(&mut self, count: usize, value: Option<Vec<Value>>) -> Result<Known> {
        self.spend(count)?;
        Ok(value.map(Rc::from))
    }

    /// Notes work that grows faster than the shader, and refuses the shader if it is too much.
    pub(super) fn spend(&mut self, count: usize) -> Result<()> {
        self.work = self.work.saturating_add(count);
        if self.work > MOST_WORK {
            return whole_error("The shader is too complex.");
        }
        Ok(())
    }

    /// Whether so many values are too many for a constant.
    pub(super) fn is_too_large(count: usize) -> bool {
        count > MOST_VALUES
    }

    pub(super) fn conditional(&mut self) -> Result<Expr> {
        let condition = self.binary(1)?;
        let place = self.place();
        if !self.eat("?") {
            return Ok(condition);
        }
        if condition.ty != Type::BOOL {
            return error(place, "?:", "boolean expression expected");
        }
        self.out.push_str(" ? ");
        let accept = self.nested(Self::expression)?;
        self.expect(":")?;
        self.out.push_str(" : ");
        let reject = self.assignment()?;
        let ty = accept.ty;
        if ty != reject.ty {
            let [first, second] = [ty, reject.ty].map(|ty| self.types.describe(ty));
            let reason =
                format!("mismatching ternary operator operand types '{first}' and '{second}'");
            return error(place, "?:", reason);
        }
        if ty.scalar().is_none() && (ty != Type::VOID || self.settings.webgl2) {
            let kind = self.types.describe(ty);
            return error(
                place,
                "?:",
                format!("ternary operator is not allowed for '{kind}'"),
            );
        }
        let value = match (&condition.value, &accept.value, &reject.value) {
            (Some(condition), Some(accept), Some(reject)) => {
                let chosen = if condition[0].truth() { accept } else { reject };
                Some(chosen.clone())
            }
            _ => None,
        };
        self.join(ty, value, &[&condition, &accept, &reject])
    }

    /// Reads operators that bind at least as strongly as `weakest`.
    fn binary(&mut self, weakest: u8) -> Result<Expr> {
        let mut left = self.unary()?;
        while let TokenKind::Sign(sign) = self.peek().kind
            && let Some(strength) = strength(sign)
            && strength >= weakest
        {
            let place = self.next().place;
            self.check_operator(place, sign)?;
            let _ = write!(self.out, " {sign} ");
            let right = self.binary(strength + 1)?;
            left = self.combine(place, sign, left, right)?;
        }
        Ok(left)
    }

    fn combine(&mut self, place: Place, sign: &str, left: Expr, right: Expr) -> Result<Expr> {
        if matches!(sign, "==" | "!=") && left.ty == right.ty {
            self.check_copy(place, sign, left.ty)?;
        }
        let Some(ty) = self.binary_type(sign, left.ty, right.ty) else {
            return self.mismatch(place, sign, left.ty, right.ty);
        };
        let value = match (&left.value, &right.value) {
            (Some(a), Some(b)) => {
                let value = constant::combine(sign, (a, left.ty), (b, right.ty));
                self.keep(a.len() + b.len(), value)?
            }
            _ => None,
        };
        let shape = match sign {
            "<" | ">" | "<=" | ">=" | "==" | "!=" => Shape::Comparison {
                left: left.variable,
                constant: right.value.is_some(),
            },
            _ => Shape::Other,
        };
        Ok(Expr {
            shape,
            ..self.join(ty, value, &[&left, &right])?
        })
    }

    /// The type of `left sign right`. None if there is no such thing.
    fn binary_type(&self, sign: &str, left: Type, right: Type) -> Option<Type> {
        match sign {
            "||" | "&&" | "^^" => (left == Type::BOOL && right == Type::BOOL).then_some(Type::BOOL),
            "==" | "!=" => (left == right).then_some(Type::BOOL),
            "<" | ">" | "<=" | ">=" => {
                (left == right && left.is_single() && left != Type::BOOL).then_some(Type::BOOL)
            }
            "<<" | ">>" => {
                let fits = left.is_integer()
                    && right.is_integer()
                    && (right.is_single() || left.components() == right.components());
                fits.then_some(left)
            }
            "%" | "&" | "|" | "^" => {
                mixed_type(left, right).filter(|_| left.is_integer() && right.is_integer())
            }
            _ if left.is_array() || right.is_array() => None,
            "*" => product_type(left, right),
            _ => mixed_type(left, right),
        }
    }

    fn unary(&mut self) -> Result<Expr> {
        let sign = match self.peek().kind {
            TokenKind::Sign(sign @ ("-" | "+" | "!" | "~" | "++" | "--")) => sign,
            _ => return self.postfix(),
        };
        let place = self.next().place;
        self.check_operator(place, sign)?;
        let start = self.out.len();
        self.out.push_str(sign);
        let inner = self.out.len();
        let operand = self.nested(Self::unary)?;
        // Two signs in a row would become another.
        if self.out[inner..].starts_with(&sign[..1]) {
            self.out.insert(inner, ' ');
        }
        let operand = Expr { start, ..operand };
        if sign.len() == 2 {
            return self.step(place, sign, operand);
        }
        let scalar = operand.ty.scalar();
        let fits = match sign {
            "!" => operand.ty == Type::BOOL,
            "~" => operand.ty.is_integer(),
            _ => scalar.is_some_and(|scalar| scalar != Scalar::Bool),
        };
        if !fits {
            return self.wrong_operand(place, sign, operand.ty);
        }
        let value = match &operand.value {
            Some(values) => self.keep(values.len(), constant::apply(sign, values))?,
            None => None,
        };
        self.join(operand.ty, value, &[&operand])
    }

    fn wrong_operand<T>(&self, place: Place, sign: &str, ty: Type) -> Result<T> {
        let reason = format!(
            "wrong operand type - no operation '{sign}' exists that takes an operand of type {} \
             (or there is no acceptable conversion)",
            self.types.describe(ty)
        );
        error(place, sign, reason)
    }

    /// Finishes `++` or `--`, on either side of its operand.
    fn step(&mut self, place: Place, sign: &str, target: Expr) -> Result<Expr> {
        self.check_writable(place, sign, &target)?;
        if target
            .ty
            .scalar()
            .is_none_or(|scalar| scalar == Scalar::Bool)
        {
            return self.wrong_operand(place, sign, target.ty);
        }
        Ok(Expr {
            effects: true,
            is_index: false,
            shape: Shape::Step {
                target: target.variable,
                constant: true,
            },
            ..self.join(target.ty, None, &[&target])?
        })
    }

    fn postfix(&mut self) -> Result<Expr> {
        let mut result = self.primary()?;
        loop {
            let place = self.place();
            if self.eat(".") {
                result = self.member(result)?;
            } else if self.eat("[") {
                result = self.index(place, result)?;
            } else if self.sees("++") || self.sees("--") {
                let sign = if self.eat("++") { "++" } else { "--" };
                self.position += usize::from(sign == "--");
                self.out.push_str(sign);
                result = self.step(place, sign, result)?;
            } else {
                return Ok(result);
            }
        }
    }

    /// Reads what follows a point.
    fn member(&mut self, base: Expr) -> Result<Expr> {
        let place = self.place();
        let name = self.name()?;
        let text = self.name_text(name);
        if self.sees("(") {
            return self.length_method(place, text, base);
        }
        if base.ty.is_array() {
            return error(place, ".", "cannot apply dot operator to an array");
        }
        if let Some(found) = self.types.members(base.ty) {
            let count = found.fields.len();
            self.spend(count)?;
        }
        if let Some(found) = self.types.members(base.ty) {
            let Some((index, ty)) = found.field(text) else {
                return error(place, text, "no such field in structure");
            };
            let before = &found.fields[..index];
            let first: usize = before.iter().map(|field| self.types.count(field.ty)).sum();
            // Those of the language keep their names.
            let prefix = if found.name.starts_with("gl_") {
                ""
            } else {
                "_u"
            };
            let _ = write!(self.out, ".{prefix}{text}");
            return self.part(base, ty, first);
        }
        let (true, Some(scalar)) = (base.ty.is_vector(), base.ty.scalar()) else {
            let reason = "field selection requires structure, vector, or interface block on left \
                          hand side";
            return error(place, text, reason);
        };
        let Some(chosen) = read_swizzle(text, base.ty.components()) else {
            return error(place, text, "illegal vector field selection");
        };
        let _ = write!(self.out, ".{text}");
        let ty = Type::sized(scalar, chosen.len() as u8);
        let value = base.value.as_ref();
        let value = value.map(|values| chosen.iter().map(|index| values[*index]).collect());
        let twice = (1..chosen.len()).any(|index| chosen[..index].contains(&chosen[index]));
        let target = match base.target {
            Target::Variable(_) if twice => Target::Twice,
            target => target,
        };
        Ok(Expr {
            target,
            ..self.join(ty, value, &[&base])?
        })
    }

    /// Finishes the choice of a part whose values begin at `first`.
    fn part(&mut self, base: Expr, ty: Type, first: usize) -> Result<Expr> {
        let value = match &base.value {
            Some(values) => {
                let count = self.types.count(ty);
                let value = values.get(first..first + count).map(<[Value]>::to_vec);
                self.keep(count, value)?
            }
            None => None,
        };
        Ok(Expr {
            target: base.target,
            ..self.join(ty, value, &[&base])?
        })
    }

    /// Reads the brackets of `array.length()`.
    fn length_method(&mut self, place: Place, name: &str, base: Expr) -> Result<Expr> {
        self.expect("(")?;
        self.expect(")")?;
        if !self.es3 {
            let reason = "array length method supported in GLSL ES 3.00 and above only";
            return error(place, name, reason);
        }
        if name != "length" {
            return error(place, name, "invalid method");
        }
        let Some(length) = base.ty.length else {
            return error(place, name, "length can only be called on arrays");
        };
        self.out.push_str(".length()");
        let value = (!base.effects).then(|| Rc::from([Value::Int(length as i32)]));
        self.join(Type::INT, value, &[&base])
    }

    /// Reads an index after its opening bracket.
    fn index(&mut self, place: Place, base: Expr) -> Result<Expr> {
        self.out.push('[');
        let index = self.nested(Self::expression)?;
        self.expect("]")?;
        self.out.push(']');
        let (length, element) = match base.ty {
            Type {
                length: Some(length),
                ..
            } => (length, base.ty.element()),
            Type {
                base: Base::Matrix { columns, rows },
                ..
            } => (columns.into(), Type::sized(Scalar::Float, rows)),
            Type {
                base: Base::Vector(scalar, size),
                ..
            } if size > 1 => (size.into(), Type::sized(scalar, 1)),
            _ => {
                let reason = "left of '[' is not of type array, matrix, or vector";
                return error(place, "[", reason);
            }
        };
        if !(index.ty.is_single() && index.ty.is_integer()) {
            return error(place, "[]", "integer expression required");
        }
        self.check_index(place, &base, &index)?;
        let known = match index.value.as_deref() {
            Some(&[value]) => value.integer(),
            _ => None,
        };
        let Some(known) = known else {
            // Even a constant has no value then.
            let base = Expr {
                value: None,
                ..base
            };
            let target = base.target;
            return Ok(Expr {
                target,
                ..self.join(element, None, &[&base, &index])?
            });
        };
        if known < 0 {
            return error(place, "[]", "index expression is negative");
        }
        if known >= length.into() {
            let reason = format!("array index out of range: '{known}'");
            return error(place, "[]", reason);
        }
        let first = known as usize * self.types.count(element);
        self.part(base, element, first)
    }

    /// Checks where an index has to be constant.
    fn check_index(&self, place: Place, base: &Expr, index: &Expr) -> Result<()> {
        let constant = index.value.is_some();
        let storage = base.variable.map(|id| self.variable(id).storage);
        if !self.es3 {
            let data = base
                .variable
                .is_some_and(|id| self.variable(id).name == "gl_FragData");
            let zero =
                matches!(index.value.as_deref(), Some([value]) if value.integer() == Some(0));
            if data && !zero {
                let reason = "array indexes for gl_FragData must be constant zero";
                return error(place, "[]", reason);
            }
            // Uniforms are free in vertex shaders, by appendix A.
            let free = self.settings.stage == Stage::Vertex && storage == Some(Storage::Uniform);
            if !index.is_index && !(free && !self.types.has_samplers(base.ty)) {
                return error(place, "[]", "Index expression must be constant");
            }
            return Ok(());
        }
        if constant || !base.ty.is_array() {
            return Ok(());
        }
        let what = match base.ty.base {
            Base::Block(_) => "interface blocks",
            Base::Sampler(_) => "samplers",
            _ if storage == Some(Storage::Output) => "fragment shader outputs",
            _ => return Ok(()),
        };
        let reason = format!("array indexes for {what} must be constant integral expressions");
        error(place, "[", reason)
    }

    /// Makes a constant out of values that the shader writes itself.
    fn literal(&mut self, ty: Type, value: Value) -> Result<Expr> {
        self.join(ty, Some(Rc::from([value])), &[])
    }

    fn primary(&mut self) -> Result<Expr> {
        let token = self.peek();
        match token.kind {
            TokenKind::Number(text) => {
                self.position += 1;
                self.number(token.place, text)
            }
            TokenKind::Value(value) => {
                self.position += 1;
                self.literal(Type::INT, Value::Int(value))
            }
            TokenKind::Keyword(word @ ("true" | "false")) => {
                self.position += 1;
                self.literal(Type::BOOL, Value::Bool(word == "true"))
            }
            TokenKind::Sign("(") => {
                self.position += 1;
                let start = self.out.len();
                self.out.push('(');
                let inner = self.nested(Self::expression)?;
                self.expect(")")?;
                self.out.push(')');
                let result = Expr { start, ..inner };
                self.print_value(&result);
                Ok(result)
            }
            TokenKind::Type(_) => self.constructor(),
            TokenKind::Name(name) => match self.lookup(name) {
                Some(Symbol::Struct(_)) => self.constructor(),
                _ if self.peek_at(1).kind == TokenKind::Sign("(") => self.call(name),
                _ => self.variable_use(token.place, name),
            },
            _ => self.unexpected(),
        }
    }

    fn number(&mut self, place: Place, text: &str) -> Result<Expr> {
        let hexadecimal = text.starts_with("0x") || text.starts_with("0X");
        let is_float = !hexadecimal && text.contains(['.', 'e', 'E', 'f', 'F']);
        if is_float {
            let Some(float) = read_float(text) else {
                return error(place, text, "invalid number");
            };
            if float.suffixed && !self.es3 {
                let reason = "Floating-point suffix unsupported prior to GLSL ES 3.00";
                return error(place, text, reason);
            }
            if float.overflows {
                self.log.warn(place, text, "Float overflow");
            }
            return self.literal(Type::FLOAT, Value::Float(float.value));
        }
        let Some(integer) = read_integer(text) else {
            return error(place, text, "invalid number");
        };
        if integer.unsigned && !self.es3 {
            let reason = "Unsigned integers are unsupported prior to GLSL ES 3.00";
            return error(place, text, reason);
        }
        if integer.overflows {
            if self.es3 {
                return error(place, text, "Integer overflow");
            }
            self.log.warn(place, text, "Integer overflow");
        }
        if integer.unsigned {
            self.literal(Type::sized(Scalar::Uint, 1), Value::Uint(integer.value))
        } else {
            self.literal(Type::INT, Value::Int(integer.value as i32))
        }
    }

    fn variable_use(&mut self, place: Place, name: u32) -> Result<Expr> {
        self.position += 1;
        let text = self.name_text(name);
        let Some(id) = self.find_variable(name) else {
            let reason = match self.lookup(name) {
                Some(_) => "variable expected",
                None => "undeclared identifier",
            };
            return error(place, text, reason);
        };
        self.writes_color |= text == "gl_FragColor";
        self.writes_data |= text == "gl_FragData";
        let start = self.out.len();
        self.print_variable(id);
        let Variable {
            ty,
            storage,
            ref value,
            counts,
            ..
        } = *self.variable(id);
        let steady = matches!(
            storage,
            Storage::Private | Storage::Const | Storage::Uniform
        );
        if self.in_global_value && !steady {
            let reason = "global variable initializers must be constant expressions";
            return error(place, text, reason);
        }
        let value = value.clone();
        let result = Expr {
            ty,
            start,
            is_index: value.is_some() || counts,
            effects: false,
            value,
            variable: Some(id),
            target: Target::Variable(id),
            depth: 1,
            shape: Shape::Other,
        };
        self.print_value(&result);
        Ok(result)
    }

    pub(super) fn print_variable(&mut self, id: u32) {
        let name = self.variable(id).name;
        let prefix = if name.starts_with("gl_") { "" } else { "_u" };
        let _ = write!(self.out, "{prefix}{name}");
    }

    /// Adds a variable or constant of the language itself when it is first used. None if there is
    /// none with this name.
    pub(super) fn find_special(&mut self, name: u32) -> Option<u32> {
        let text = self.name_text(name);
        if !text.starts_with("gl_") {
            return None;
        }
        let vec4 = Type::sized(Scalar::Float, 4);
        let limits = &self.settings.limits;
        let vertex = self.settings.stage == Stage::Vertex;
        let mut value = None;
        let (ty, storage) = match (text, self.es3) {
            ("gl_Position", _) if vertex => (vec4, Storage::Special),
            ("gl_PointSize", _) if vertex => (Type::FLOAT, Storage::Special),
            ("gl_VertexID" | "gl_InstanceID", true) if vertex => (Type::INT, Storage::Given),
            ("gl_FragCoord", _) if !vertex => (vec4, Storage::Given),
            ("gl_FrontFacing", _) if !vertex => (Type::BOOL, Storage::Given),
            ("gl_PointCoord", _) if !vertex => (Type::sized(Scalar::Float, 2), Storage::Given),
            ("gl_FragColor", false) if !vertex => (vec4, Storage::Special),
            ("gl_FragData", false) if !vertex => {
                let length = Some(limits.draw_buffers);
                (Type { length, ..vec4 }, Storage::Special)
            }
            ("gl_FragDepth", true) if !vertex => (Type::FLOAT, Storage::Special),
            ("gl_FragDepthEXT", false) if !vertex && self.caller.extensions.frag_depth => {
                (Type::FLOAT, Storage::Special)
            }
            ("gl_DepthRange", _) => (self.depth_range(), Storage::Uniform),
            _ => {
                let limit = match (text, self.es3) {
                    ("gl_MaxVertexAttribs", _) => limits.vertex_attributes as i32,
                    ("gl_MaxVertexUniformVectors", _) => limits.vertex_uniform_vectors as i32,
                    ("gl_MaxVertexTextureImageUnits", _) => limits.vertex_textures as i32,
                    ("gl_MaxCombinedTextureImageUnits", _) => limits.combined_textures as i32,
                    ("gl_MaxTextureImageUnits", _) => limits.fragment_textures as i32,
                    ("gl_MaxFragmentUniformVectors", _) => limits.fragment_uniform_vectors as i32,
                    ("gl_MaxDrawBuffers", _) => limits.draw_buffers as i32,
                    ("gl_MaxVaryingVectors", false) => limits.varying_vectors as i32,
                    ("gl_MaxVertexOutputVectors", true) => limits.vertex_output_vectors as i32,
                    ("gl_MaxFragmentInputVectors", true) => limits.fragment_input_vectors as i32,
                    ("gl_MinProgramTexelOffset", true) => limits.least_texel_offset,
                    ("gl_MaxProgramTexelOffset", true) => limits.greatest_texel_offset,
                    _ => return None,
                };
                value = Some(Rc::from([Value::Int(limit)]));
                (Type::INT, Storage::Const)
            }
        };
        let id = self.variables.len() as u32;
        self.variables.push(Variable {
            name: text,
            ty,
            storage,
            value,
            counts: false,
        });
        // The outermost scope is number one, and never closes.
        self.symbols[name as usize].insert(0, (1, Symbol::Variable(id)));
        Some(id)
    }

    fn depth_range(&mut self) -> Type {
        let fields = ["near", "far", "diff"].map(|name| Field {
            name,
            id: 0,
            ty: Type::FLOAT,
        });
        let made = self
            .types
            .make_struct("gl_DepthRangeParameters", fields.into());
        self.types.structs.push(made);
        Base::Struct(self.types.structs.len() as u32 - 1).into()
    }
}

/// The value of an expression if it is constant.
pub(super) type Known = Option<Rc<[Value]>>;

/// Finds the components that a swizzle such as `xyz` selects from a vector.
fn read_swizzle(name: &str, size: u8) -> Option<Vec<usize>> {
    if name.is_empty() || name.len() > 4 {
        return None;
    }
    ["xyzw", "rgba", "stpq"].iter().find_map(|letters| {
        let find = |letter| letters.find(letter).filter(|index| *index < size.into());
        name.chars().map(find).collect()
    })
}
