//! Statements.

use std::collections::HashSet;

use super::expressions::Shape;
use super::{Parser, Symbol, TokenKind};
use crate::Stage;
use crate::log::{Place, Result, error};
use crate::types::{Scalar, Type};

impl Parser<'_, '_> {
    /// Reads statements in braces. They have the scope of whatever they belong to.
    pub(super) fn block(&mut self) -> Result<()> {
        self.expect("{")?;
        self.out.push_str("{\n");
        while !self.eat("}") {
            self.statement()?;
        }
        self.out.push_str("}\n");
        Ok(())
    }

    /// Reads a statement that has no scope of its own.
    fn body(&mut self) -> Result<()> {
        self.nested(|parser| {
            if parser.sees("{") {
                parser.block()
            } else {
                parser.statement()
            }
        })
    }

    fn statement(&mut self) -> Result<()> {
        if self.sees("{") {
            return self.scoped(Self::body);
        }
        if self.eat(";") {
            self.out.push_str(";\n");
            return Ok(());
        }
        let Some(word) = self.peek_keyword() else {
            return self.simple();
        };
        let place = self.place();
        match word {
            "if" => {
                self.position += 1;
                self.out.push_str("if ");
                self.condition()?;
                self.scoped(Self::body)?;
                if self.eat_word("else") {
                    self.out.push_str("else ");
                    self.scoped(Self::body)?;
                }
                Ok(())
            }
            "for" => {
                self.position += 1;
                self.scoped(Self::for_loop)
            }
            "while" | "do" if !self.es3 => error(place, word, "This type of loop is not allowed"),
            "while" => {
                self.position += 1;
                self.out.push_str("while (");
                self.expect("(")?;
                self.scoped(|parser| {
                    parser.loop_condition()?;
                    parser.expect(")")?;
                    parser.out.push_str(") ");
                    parser.loop_body()
                })
            }
            "do" => {
                self.position += 1;
                self.out.push_str("do ");
                self.scoped(Self::loop_body)?;
                if !self.eat_word("while") {
                    return self.unexpected();
                }
                self.out.push_str("while ");
                self.condition()?;
                self.expect(";")?;
                self.out.push_str(";\n");
                Ok(())
            }
            "switch" => {
                self.position += 1;
                self.nested(Self::switch)
            }
            "case" | "default" => error(
                place,
                word,
                "label must be directly in the body of a switch statement",
            ),
            "break" | "continue" | "discard" | "return" => {
                self.position += 1;
                self.jump(place, word)
            }
            _ => self.simple(),
        }
    }

    fn peek_keyword(&self) -> Option<&'static str> {
        match self.peek().kind {
            TokenKind::Keyword(word) => Some(word),
            _ => None,
        }
    }

    fn jump(&mut self, place: Place, word: &str) -> Result<()> {
        let current = &self.current;
        match word {
            "break" if current.loops == 0 && current.switches == 0 => {
                let reason = "break statement only allowed in loops and switch statements";
                return error(place, "", reason);
            }
            "continue" if current.loops == 0 => {
                return error(place, "", "continue statement only allowed in loops");
            }
            "discard" if self.settings.stage == Stage::Vertex => {
                return error(place, word, "supported in fragment shaders only");
            }
            _ => {}
        }
        self.out.push_str(word);
        if word == "return" {
            let wanted = self.current.result.unwrap_or(Type::VOID);
            if self.sees(";") {
                if wanted != Type::VOID {
                    return error(place, word, "non-void function must return a value");
                }
            } else {
                if wanted == Type::VOID {
                    return error(place, word, "void function cannot return a value");
                }
                self.out.push(' ');
                let value = self.expression()?;
                if value.ty != wanted {
                    return error(place, word, "function return is not matching type:");
                }
                self.current.returns = true;
            }
        }
        self.expect(";")?;
        self.out.push_str(";\n");
        Ok(())
    }

    /// Reads a declaration or an expression with its semicolon.
    fn simple(&mut self) -> Result<()> {
        if self.eat_word("precision") {
            self.precision_statement()?;
            // It can be all that an `if` has.
            self.out.push_str(";\n");
            return Ok(());
        }
        if self.sees_declaration() {
            self.local_variables()?;
            return self.expect(";");
        }
        self.expression()?;
        self.expect(";")?;
        self.out.push_str(";\n");
        Ok(())
    }

    /// Reads a condition in brackets.
    fn condition(&mut self) -> Result<()> {
        self.expect("(")?;
        self.out.push('(');
        let place = self.place();
        let condition = self.expression()?;
        if condition.ty != Type::BOOL {
            return error(place, "", "boolean expression expected");
        }
        self.expect(")")?;
        self.out.push_str(") ");
        Ok(())
    }

    /// Reads a condition that may declare a variable. Returns what kind of expression it is.
    fn loop_condition(&mut self) -> Result<Shape> {
        let place = self.place();
        if !self.sees_declaration() {
            let condition = self.expression()?;
            if condition.ty != Type::BOOL {
                return error(place, "", "boolean expression expected");
            }
            return Ok(condition.shape);
        }
        self.condition_variable()?;
        Ok(Shape::Other)
    }

    fn loop_body(&mut self) -> Result<()> {
        self.current.loops += 1;
        let result = self.body();
        self.current.loops -= 1;
        result
    }

    fn for_loop(&mut self) -> Result<()> {
        let place = self.place();
        self.expect("(")?;
        self.out.push_str("for (");
        let mut index = None;
        if self.sees(";") {
            self.out.push(';');
        } else if self.sees_declaration() {
            index = self.local_variables()?;
            // The rest of the head goes on the same line.
            self.out.truncate(self.out.trim_end().len());
        } else {
            self.expression()?;
            self.out.push(';');
        }
        self.expect(";")?;
        self.out.push(' ');
        let condition = if self.sees(";") {
            None
        } else {
            Some(self.loop_condition()?)
        };
        self.expect(";")?;
        self.out.push_str("; ");
        let step = if self.sees(")") {
            None
        } else {
            Some(self.expression()?.shape)
        };
        self.expect(")")?;
        self.out.push_str(") ");
        if self.es3 {
            return self.loop_body();
        }
        let index = self.check_loop(place, index, condition, step)?;
        self.variables[index as usize].counts = true;
        let result = self.loop_body();
        self.variables[index as usize].counts = false;
        result
    }

    /// Checks the head of a loop against appendix A of GLSL ES 1.00, and returns the variable that
    /// counts the rounds.
    fn check_loop(
        &self,
        place: Place,
        index: Option<u32>,
        condition: Option<Shape>,
        step: Option<Shape>,
    ) -> Result<u32> {
        let refuse = |reason: &str| error(place, "for", reason);
        let Some(index) = index else {
            return refuse("Invalid init declaration");
        };
        let ty = self.variable(index).ty;
        if !matches!(ty.scalar(), Some(Scalar::Int | Scalar::Float)) || ty.is_matrix() {
            return refuse("Invalid type for loop index");
        }
        match condition {
            None => return refuse("Missing condition"),
            Some(Shape::Comparison { left, constant }) => {
                if left != Some(index) {
                    return refuse("Expected loop index");
                }
                if !constant {
                    let reason = "Loop index cannot be compared with non-constant expression";
                    return refuse(reason);
                }
            }
            Some(_) => return refuse("Invalid condition"),
        }
        match step {
            None => return refuse("Missing expression"),
            Some(Shape::Step { target, constant }) => {
                if target != Some(index) {
                    return refuse("Expected loop index");
                }
                if !constant {
                    let reason = "Loop index cannot be modified by non-constant expression";
                    return refuse(reason);
                }
            }
            Some(_) => return refuse("Invalid expression"),
        }
        Ok(index)
    }

    /// Reads a `switch` after the word itself.
    fn switch(&mut self) -> Result<()> {
        let place = self.place();
        self.expect("(")?;
        self.out.push_str("switch (");
        let selector = self.expression()?;
        if !(selector.ty.is_single() && selector.ty.is_integer()) {
            let reason = "init-expression in a switch statement must be a scalar integer";
            return error(place, "switch", reason);
        }
        self.expect(")")?;
        self.expect("{")?;
        self.out.push_str(") {\n");
        self.current.switches += 1;
        self.scoped(|parser| parser.cases(selector.ty))?;
        self.current.switches -= 1;
        self.out.push_str("}\n");
        Ok(())
    }

    fn cases(&mut self, ty: Type) -> Result<()> {
        let mut labels = HashSet::new();
        let mut has_default = false;
        // Whether a label came last, and what it needs is still to come.
        let mut after_label = false;
        loop {
            let place = self.place();
            if self.eat("}") {
                if after_label {
                    let reason = "no statement between the last label and the end of the switch \
                                  statement";
                    return error(place, "switch", reason);
                }
                return Ok(());
            }
            if self.eat_word("default") {
                if std::mem::replace(&mut has_default, true) {
                    return error(place, "default", "duplicate default label");
                }
                self.out.push_str("default");
            } else if self.eat_word("case") {
                self.out.push_str("case ");
                let label = self.expression()?;
                let value = match label.value.as_deref() {
                    Some(&[value]) if label.ty.is_integer() => value,
                    _ => {
                        let reason = "case label must be a scalar constant integer";
                        return error(place, "case", reason);
                    }
                };
                if label.ty != ty {
                    let reason = "case label type does not match switch init-expression type";
                    return error(place, "case", reason);
                }
                if !labels.insert(value.integer()) {
                    return error(place, "case", "duplicate case label");
                }
            } else {
                if labels.is_empty() && !has_default {
                    let reason = "statement before the first label";
                    return error(place, "switch", reason);
                }
                after_label = false;
                self.statement()?;
                continue;
            }
            after_label = true;
            self.expect(":")?;
            self.out.push_str(":\n");
        }
    }

    /// The variable that a name stands for, which may be one of the language itself.
    pub(super) fn find_variable(&mut self, name: u32) -> Option<u32> {
        match self.lookup(name) {
            Some(Symbol::Variable(id)) => Some(id),
            Some(_) => None,
            None => self.find_special(name),
        }
    }
}
