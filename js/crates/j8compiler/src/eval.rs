use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use rustc_hash::FxHashSet as HashSet;

use j8framework::{Error, Source};
use oxc_ast::{
    AstKind,
    ast::{Expression, Program},
};
use oxc_semantic::SemanticBuilderReturn;
use oxc_span::{GetSpan, Span};

use crate::redeclared::{self, Again};

/// The caller's nearest non-arrow this environment, as used by PerformEval.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EvalCaller {
    #[default]
    Script,
    Function,
    Method,
    Derived,
    Initializer,
}

impl EvalCaller {
    pub fn encode(self, strict: bool) -> i32 {
        let context = match self {
            Self::Script => 0,
            Self::Function => 1,
            Self::Method => 2,
            Self::Derived => 3,
            Self::Initializer => 4,
        };
        (context << 1) | i32::from(strict)
    }

    pub fn decode(value: Option<f64>) -> (Self, bool) {
        // Bytecode that predates caller metadata only supplies the strict bit.
        let value = value.unwrap_or_default();
        for caller in [Self::Script, Self::Function, Self::Method, Self::Derived, Self::Initializer] {
            if f64::from(caller.encode(false)) == value {
                return (caller, false);
            }
            if f64::from(caller.encode(true)) == value {
                return (caller, true);
            }
        }
        (Self::Script, false)
    }

    pub(crate) fn in_function(self) -> bool {
        self != Self::Script
    }

    pub(crate) fn has_home(self) -> bool {
        matches!(self, Self::Method | Self::Derived | Self::Initializer)
    }

    pub(crate) fn check(self, src: &Source<'_>, program: &Program<'_>, checked: &SemanticBuilderReturn<'_>, privates: &[String]) -> Result<(), Error> {
        let mut inherited_super = HashSet::default();
        let nodes = checked.semantic.nodes();
        if self.has_home() {
            for (id, node) in nodes.iter_enumerated() {
                let kind = node.kind();
                let span = kind.span();
                let ancestors = nodes.ancestor_kinds(id);
                match kind {
                    AstKind::Super(_) => {
                        let allowed = match ancestors.clone().next() {
                            Some(AstKind::CallExpression(call)) if matches!(call.callee, Expression::Super(_)) => (self == Self::Derived).then_some((SUPER_CALL, call.span)),
                            Some(AstKind::StaticMemberExpression(_) | AstKind::ComputedMemberExpression(_)) => Some((SUPER_PROPERTY, span)),
                            _ => None,
                        };
                        if let Some(allowed) = allowed.filter(|_| inherits_eval_context(ancestors, span)) {
                            inherited_super.insert(allowed);
                        }
                    }
                    AstKind::IdentifierReference(id) if self == Self::Initializer && id.name == "arguments" && inherits_eval_context(ancestors, span) => {
                        return Err(src.syntax(Some(id.span.start as usize), "'arguments' is not allowed in class initializer eval"));
                    }
                    _ => {}
                }
            }
        }

        // The AST is parsed as Script. Discard only contextual diagnostics tied
        // to the exact AST nodes that inherit the caller's this environment.
        for d in checked.diagnostics.errors() {
            let spans: Vec<Span> = d.labels.iter().map(|label| Span::new(label.offset(), label.offset().saturating_add(label.len()))).collect();
            let allowed = spans.iter().any(|&span| inherited_super.contains(&(d.message.as_ref(), span)));
            let is_right = || {
                let [function, again] = spans[..] else { return false };
                if !d.message.ends_with("has already been declared") {
                    return false;
                }
                // After a `let` of the name, the check tells of the function where it means that.
                let once = || checked.diagnostics.errors().filter(|d| d.labels.first().is_some_and(|l| l.offset() == function.start as _)).count() == 1;
                match redeclared::right(program, function, again) {
                    Some(Again::Var) => true,
                    Some(Again::Lexical) => once(),
                    None => false,
                }
            };
            // The private names of the classes around the call.
            let is_around = || privates.iter().any(|name| d.message == format!("Private identifier '{name}' is not allowed outside class bodies") || d.message == format!("Private field '{name}' must be declared in an enclosing class"));
            if !allowed && !is_around() && !is_right() {
                return Err(src.syntax(d.labels.first().map(|l| l.offset() as usize), d));
            }
        }
        Ok(())
    }
}

const SUPER_CALL: &str = "Super calls are not permitted outside constructors or in nested functions inside constructors.";
const SUPER_PROPERTY: &str = "'super' can only be referenced in members of derived classes or object literal expressions.";

fn inherits_eval_context<'a>(ancestors: impl Iterator<Item = AstKind<'a>>, span: Span) -> bool {
    !ancestors.into_iter().any(|kind| match kind {
        AstKind::Function(_) | AstKind::StaticBlock(_) => true,
        AstKind::PropertyDefinition(p) => p.value.as_ref().is_some_and(|value| value.span().contains_inclusive(span)),
        _ => false,
    })
}
