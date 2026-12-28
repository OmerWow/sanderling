//! A second look at one early error.
//!
//! `function f() {} { var f }` is right: at the top of a function or script, functions are declared like a `var`. Only one right in a block bars a `var` of
//! its name in that block. The full check of oxc sees the block of the `var` alone, and takes both for wrong. It also takes `{ function f() {} } let f` for
//! wrong, as it has moved the function out of its block by then.

use alloc::vec::Vec;

use oxc_ast::ast::{BindingIdentifier, BlockStatement, Function, FunctionBody, IfStatement, Program, Statement, StaticBlock, SwitchStatement, VariableDeclaration, VariableDeclarationKind};
use oxc_ast_visit::{Visit, walk};
use oxc_span::{GetSpan, Span};
use oxc_syntax::scope::ScopeFlags;

/// What declares the name again.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Again {
    Var,
    /// `let`, `const` or `class`.
    Lexical,
}

/// What a function around both has with the name.
#[derive(Clone, Copy, Default)]
struct Others {
    /// A `var`, or a function that is like one.
    var: bool,
    /// A function right in a block that has the other declaration too.
    barring: bool,
}

/// Looks for the function whose name is said to be declared again.
struct Finder<'n> {
    name: &'n str,
    /// Where its name is.
    function: Span,
    /// The declarator of the `var`, or the name in the other declaration.
    again: Span,
    /// The lists of statements around, and whether functions right in them are declared like a `var`.
    lists: Vec<(Span, bool)>,
    kind: Option<Again>,
    is_there: bool,
    others: Others,
    /// Those of the innermost function around both, once it is walked.
    found: Option<Others>,
    in_var: bool,
}

impl Finder<'_> {
    fn within(&mut self, list: (Span, bool), walk: impl FnOnce(&mut Self)) {
        self.lists.push(list);
        walk(self);
        self.lists.pop();
    }

    /// Does `walk` for what has variables of its own, if it is around what is looked for.
    fn within_function(&mut self, list: Span, walk: impl FnOnce(&mut Self)) {
        if list.contains_inclusive(self.function) && list.contains_inclusive(self.again) {
            let outside = core::mem::take(&mut self.others);
            self.within((list, true), walk);
            if self.is_there {
                self.found.get_or_insert(self.others);
            }
            self.others = outside;
        }
    }
}

impl<'a> Visit<'a> for Finder<'_> {
    fn visit_function_body(&mut self, it: &FunctionBody<'a>) {
        self.within_function(it.span, |f| walk::walk_function_body(f, it));
    }

    fn visit_static_block(&mut self, it: &StaticBlock<'a>) {
        self.within_function(it.span, |f| walk::walk_static_block(f, it));
    }

    fn visit_block_statement(&mut self, it: &BlockStatement<'a>) {
        self.within((it.span, false), |f| walk::walk_block_statement(f, it));
    }

    fn visit_switch_statement(&mut self, it: &SwitchStatement<'a>) {
        self.within((it.span, false), |f| walk::walk_switch_statement(f, it));
    }

    /// A function that is a branch is in a block of its own.
    fn visit_if_statement(&mut self, it: &IfStatement<'a>) {
        self.visit_expression(&it.test);
        for branch in [Some(&it.consequent), it.alternate.as_ref()].into_iter().flatten() {
            match branch {
                Statement::FunctionDeclaration(_) => self.within((branch.span(), false), |f| f.visit_statement(branch)),
                _ => self.visit_statement(branch),
            }
        }
    }

    fn visit_function(&mut self, it: &Function<'a>, flags: ScopeFlags) {
        if let Some(id) = it.id.as_ref().filter(|id| it.is_declaration() && id.name == self.name) {
            let &(list, like_var) = self.lists.last().expect("the program is around it");
            self.others.var |= like_var;
            self.others.barring |= !like_var && list.contains_inclusive(self.again);
            self.is_there |= id.span == self.function;
        }
        walk::walk_function(self, it, flags);
    }

    fn visit_variable_declaration(&mut self, it: &VariableDeclaration<'a>) {
        if it.kind == VariableDeclarationKind::Var && it.declarations.iter().any(|d| d.span == self.again) {
            self.kind = Some(Again::Var);
        }
        for d in &it.declarations {
            self.in_var = it.kind == VariableDeclarationKind::Var;
            self.visit_binding_pattern(&d.id);
            self.in_var = false;
            if let Some(init) = &d.init {
                self.visit_expression(init);
            }
        }
    }

    fn visit_binding_identifier(&mut self, it: &BindingIdentifier<'a>) {
        self.others.var |= self.in_var && it.name == self.name;
        if it.span == self.again && self.kind.is_none() {
            self.kind = Some(Again::Lexical);
        }
    }
}

/// If it is no error, although the check says so, that the name at `function` is declared again at `again`: how it is.
pub(crate) fn right(program: &Program<'_>, function: Span, again: Span) -> Option<Again> {
    let top = (program.span, !program.source_type.is_module());
    let mut finder = Finder { name: function.source_text(program.source_text), function, again, lists: Vec::from([top]), kind: None, is_there: false, others: Others::default(), found: None, in_var: false };
    finder.visit_program(program);
    let kind = finder.kind.filter(|_| finder.is_there)?;
    let others = finder.found.unwrap_or(finder.others);
    let wrong = others.barring || (kind == Again::Lexical && others.var);
    (!wrong).then_some(kind)
}
