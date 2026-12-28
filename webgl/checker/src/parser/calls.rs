//! Constructors and calls of functions.

use super::expressions::Expr;
use super::{Direction, Parser, Symbol, TokenKind};
use crate::builtins;
use crate::constant::{self, Value};
use crate::folding;
use crate::log::{Place, Result, error};
use crate::types::{Base, Type};

/// The most arguments that anything can take.
const MOST_ARGUMENTS: usize = 1 << 16;

/// The values and types of arguments if all of them are constant.
fn values_of(arguments: &[Expr]) -> Option<Vec<(&[Value], Type)>> {
    arguments
        .iter()
        .map(|argument| Some((argument.value.as_deref()?, argument.ty)))
        .collect()
}

impl Parser<'_, '_> {
    /// Reads arguments after the opening bracket, up to the closing one.
    fn arguments(&mut self) -> Result<Vec<Expr>> {
        let mut found = Vec::new();
        // `f(void)` is the same as `f()`.
        if self.peek().kind == TokenKind::Type(Type::VOID)
            && self.peek_at(1).kind == TokenKind::Sign(")")
        {
            self.position += 1;
        }
        if self.eat(")") {
            self.out.push(')');
            return Ok(found);
        }
        loop {
            let place = self.place();
            let argument = self.assignment()?;
            if matches!(argument.ty.base, Base::Block(_)) {
                return error(place, "", "interface blocks cannot be arguments");
            }
            found.push(argument);
            if found.len() > MOST_ARGUMENTS {
                return error(place, "", "too many arguments");
            }
            if self.eat(")") {
                self.out.push(')');
                return Ok(found);
            }
            self.expect(",")?;
            self.out.push_str(", ");
        }
    }

    pub(super) fn constructor(&mut self) -> Result<Expr> {
        let place = self.place();
        let (base, length) = self.constructed_type()?;
        self.expect("(")?;
        // The number of arguments can decide the length of an array, which stands before them.
        let start = self.out.len();
        self.out.push('(');
        let arguments = self.arguments()?;
        let ty = match length {
            None => base,
            Some(length) => Type {
                length: Some(length.unwrap_or(arguments.len() as u32)),
                ..base
            },
        };
        self.check_constructor(place, ty, &arguments)?;
        let mut text = String::new();
        self.types.print(ty, &mut text);
        if let Some(length) = ty.length {
            text.push_str(&format!("[{length}]"));
        }
        self.out.insert_str(start, &text);
        let count = self.types.count(ty);
        let value = match values_of(&arguments) {
            Some(values) if !Self::is_too_large(count) => {
                let value = if ty.scalar().is_some() {
                    constant::construct(ty, &values)
                } else {
                    let parts = values.iter().flat_map(|(values, _)| values.iter());
                    Some(parts.copied().collect())
                };
                self.keep(count, value)?
            }
            _ => None,
        };
        let parts: Vec<&Expr> = arguments.iter().collect();
        let joined = self.join(ty, None, &parts)?;
        self.with_value(Expr { start, ..joined }, value)
    }

    fn check_constructor(&self, place: Place, ty: Type, arguments: &[Expr]) -> Result<()> {
        let refuse = |reason: &str| error(place, "constructor", reason);
        if self.types.has_samplers(ty) || ty == Type::VOID {
            return refuse("cannot construct this type");
        }
        if arguments.is_empty() {
            return refuse("constructor does not have any arguments");
        }
        if let Some(length) = ty.length {
            if arguments.len() != length as usize {
                return refuse("array constructor needs one argument per array element");
            }
            if arguments.iter().any(|argument| argument.ty != ty.element()) {
                return refuse("Array constructor argument has an incorrect type");
            }
            return Ok(());
        }
        if let Base::Struct(index) = ty.base {
            let fields = &self.types.structure(index).fields;
            if fields.len() != arguments.len() {
                let reason = "Number of constructor parameters does not match the number of \
                              structure fields";
                return refuse(reason);
            }
            let mut pairs = fields.iter().zip(arguments);
            if !pairs.all(|(field, argument)| field.ty == argument.ty) {
                return refuse("Structure constructor arguments do not match structure fields");
            }
            return Ok(());
        }
        let wanted = usize::from(ty.components());
        let mut given = 0;
        for argument in arguments {
            if argument.ty.scalar().is_none() {
                return refuse("cannot convert a sampler, array, struct or void");
            }
            if ty.is_matrix() && argument.ty.is_matrix() {
                if arguments.len() > 1 {
                    return refuse("constructing matrix from matrix can only take one argument");
                }
                return Ok(());
            }
            if given >= wanted {
                return refuse("too many arguments");
            }
            given += usize::from(argument.ty.components());
        }
        // A single scalar fills all of it.
        if given < wanted && given != 1 {
            return refuse("not enough data provided for construction");
        }
        Ok(())
    }

    /// Reads a call of a function, which begins with its name.
    pub(super) fn call(&mut self, name: u32) -> Result<Expr> {
        let place = self.next().place;
        let text = self.name_text(name);
        if !matches!(self.lookup(name), None | Some(Symbol::Function)) {
            return error(place, text, "function name expected");
        }
        self.expect("(")?;
        let start = self.out.len();
        self.out.push('(');
        let arguments = self.arguments()?;
        let types: Vec<Type> = arguments.iter().map(|argument| argument.ty).collect();
        let parts: Vec<&Expr> = arguments.iter().collect();
        self.spend(self.overloads.get(text).map_or(0, Vec::len) * (types.len() + 1))?;
        let overloads = self.overloads.get(text).into_iter().flatten();
        let found = overloads.copied().find(|id| {
            let parameters = &self.functions[*id as usize].parameters;
            parameters
                .iter()
                .map(|parameter| parameter.ty)
                .eq(types.iter().copied())
        });
        if let Some(id) = found {
            let function = &self.functions[id as usize];
            let result = function.result;
            let directions: Vec<_> = function
                .parameters
                .iter()
                .map(|each| each.direction)
                .collect();
            for (direction, argument) in directions.into_iter().zip(&arguments) {
                if direction != Direction::In {
                    self.check_writable(place, "out", argument)?;
                }
            }
            self.current.calls.push(id);
            let printed = match text {
                "main" => String::from("main"),
                _ => format!("_u{text}"),
            };
            self.out.insert_str(start, &printed);
            let joined = self.join(result, None, &parts)?;
            return Ok(Expr {
                start,
                effects: true,
                ..joined
            });
        }
        let Some(result) = builtins::result(text, &types, self.caller) else {
            let types: Vec<String> = types.iter().map(|ty| self.types.describe(*ty)).collect();
            let reason = format!(
                "'{text}' : no matching overloaded function found for ({})",
                types.join(", ")
            );
            return error(place, text, reason);
        };
        self.out.insert_str(start, text);
        if text == "modf" {
            self.check_writable(place, "out", &arguments[1])?;
        }
        self.check_offset(place, text, &arguments)?;
        let value = match values_of(&arguments) {
            Some(values) => {
                let value = folding::call(text, &values, result);
                self.keep(1, value)?
            }
            None => None,
        };
        let joined = self.join(result, None, &parts)?;
        let effects = joined.effects || text == "modf";
        self.with_value(
            Expr {
                start,
                effects,
                ..joined
            },
            value,
        )
    }

    fn check_offset(&self, place: Place, name: &str, arguments: &[Expr]) -> Result<()> {
        let Some(index) = builtins::offset_argument(name) else {
            return Ok(());
        };
        let Some(offsets) = arguments
            .get(index)
            .and_then(|offset| offset.value.as_deref())
        else {
            let reason = "Texture offset must be a constant expression";
            return error(place, name, reason);
        };
        let limits = &self.settings.limits;
        let range = i64::from(limits.least_texel_offset)..=i64::from(limits.greatest_texel_offset);
        if !offsets
            .iter()
            .filter_map(|value| value.integer())
            .all(|value| range.contains(&value))
        {
            let reason = "Texture offset value out of valid range";
            return error(place, name, reason);
        }
        Ok(())
    }
}
