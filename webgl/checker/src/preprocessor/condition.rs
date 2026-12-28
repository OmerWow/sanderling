//! The whole numbers of `#if` and `#line`.

use super::lexer::{Kind, Token};
use crate::log::{Place, Result, error};
use crate::numbers::read_integer;

/// How deeply brackets and signs may nest.
const DEEPEST: u32 = 100;

pub struct Condition<'t, 'a> {
    pub tokens: &'t [Token<'a>],
    /// The place of the directive.
    pub place: Place,
    pub depth: u32,
    pub unexpected: &'static str,
}

/// The operators and how strongly each binds.
fn strength(sign: &str) -> Option<u8> {
    Some(match sign {
        "||" => 1,
        "&&" => 2,
        "|" => 3,
        "^" => 4,
        "&" => 5,
        "==" | "!=" => 6,
        "<" | ">" | "<=" | ">=" => 7,
        "<<" | ">>" => 8,
        "+" | "-" => 9,
        "*" | "/" | "%" => 10,
        _ => return None,
    })
}

impl Condition<'_, '_> {
    /// Reads a number made of operators that bind at least as strongly as `weakest`. What does
    /// not decide the result may be wrong, which `live` tells.
    pub fn value(&mut self, weakest: u8, live: bool) -> Result<i32> {
        let mut left = self.operand(live)?;
        while let Some((&token, rest)) = self.tokens.split_first()
            && let Kind::Sign(sign) = token.kind
            && let Some(strength) = strength(sign)
            && strength >= weakest
        {
            self.tokens = rest;
            let live = live
                && match sign {
                    "||" => left == 0,
                    "&&" => left != 0,
                    _ => true,
                };
            let right = self.value(strength + 1, live)?;
            left = match combine(sign, left, right) {
                Some(value) => value,
                None if live => {
                    let reason = if matches!(sign, "/" | "%") {
                        "division by zero"
                    } else {
                        "shift exceeds 32 bits"
                    };
                    let token = format!("{left} {sign} {right}");
                    return error(self.place, token, reason);
                }
                None => 0,
            };
        }
        Ok(left)
    }

    fn operand(&mut self, live: bool) -> Result<i32> {
        let Some((&token, rest)) = self.tokens.split_first() else {
            return error(self.place, "", self.unexpected);
        };
        self.tokens = rest;
        match token.kind {
            Kind::Value(value) => Ok(value),
            Kind::Number(text) => match read_integer(text) {
                Some(number) if !number.overflows => Ok(number.value as i32),
                Some(_) => error(token.place, text, "integer overflow"),
                None => error(token.place, text, self.unexpected),
            },
            // It stands for no number, but may do so where it does not matter.
            Kind::Word(_) if !live => Ok(0),
            Kind::Sign("(") => {
                let value = self.nested(|condition| condition.value(1, live))?;
                match self.tokens.split_first() {
                    Some((token, rest)) if token.is(")") => {
                        self.tokens = rest;
                        Ok(value)
                    }
                    Some((token, _)) => error(token.place, token.text(), self.unexpected),
                    None => error(self.place, "", self.unexpected),
                }
            }
            Kind::Sign(sign @ ("+" | "-" | "!" | "~")) => {
                let value = self.nested(|condition| condition.operand(live))?;
                Ok(match sign {
                    "-" => value.wrapping_neg(),
                    "!" => (value == 0).into(),
                    "~" => !value,
                    _ => value,
                })
            }
            _ => error(token.place, token.text(), self.unexpected),
        }
    }

    fn nested<T>(&mut self, inner: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        if self.depth == DEEPEST {
            return error(self.place, "", "expression too complex");
        }
        self.depth += 1;
        let result = inner(self);
        self.depth -= 1;
        result
    }
}

fn combine(sign: &str, left: i32, right: i32) -> Option<i32> {
    let shift = u32::try_from(right).ok().filter(|shift| *shift < 32);
    Some(match sign {
        "||" => (left != 0 || right != 0).into(),
        "&&" => (left != 0 && right != 0).into(),
        "|" => left | right,
        "^" => left ^ right,
        "&" => left & right,
        "==" => (left == right).into(),
        "!=" => (left != right).into(),
        "<" => (left < right).into(),
        ">" => (left > right).into(),
        "<=" => (left <= right).into(),
        ">=" => (left >= right).into(),
        "<<" => ((left as u32) << shift?) as i32,
        ">>" => ((left as u32) >> shift?) as i32,
        "+" => left.wrapping_add(right),
        "-" => left.wrapping_sub(right),
        "*" => left.wrapping_mul(right),
        "/" if right != 0 => left.checked_div(right).unwrap_or(i32::MAX),
        "%" if right != 0 => left.wrapping_rem(right),
        _ => return None,
    })
}
