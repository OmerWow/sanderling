//! Rules that change patterns: which families stand for others, and what fonts are said to be.

use std::sync::Arc;

use crate::pattern::{Binding, Entry, Name, Pattern, Value};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Comparison {
    Equal,
    NotEqual,
    Less,
    LessEqual,
    More,
    MoreEqual,
    Contains,
    NotContains,
    /// Like `Contains`, but texts have to be equal.
    Listing,
}

#[derive(Clone, Copy, Debug)]
pub enum Operator {
    Compare(Comparison),
    Or,
    And,
    Plus,
    Minus,
    Times,
    Divide,
}

#[derive(Clone, Copy, Debug)]
pub enum Change {
    Not,
    Floor,
    Ceil,
    Round,
    Truncate,
}

#[derive(Clone, Debug)]
pub enum Expression {
    Value(Value),
    /// The first value of the pattern.
    Name(Name),
    Change(Change, Box<Expression>),
    Operator(Operator, Box<[Expression; 2]>),
    If(Box<[Expression; 3]>),
}

/// Which values have to pass.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Which {
    Any,
    All,
    First,
    NotFirst,
}

#[derive(Debug)]
pub struct Test {
    pub name: Name,
    pub which: Which,
    pub comparison: Comparison,
    pub ignore_blanks: bool,
    pub values: Vec<Expression>,
    /// A test for another kind of pattern says nothing about where to edit.
    pub marks: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    Assign,
    AssignReplace,
    Prepend,
    PrependFirst,
    Append,
    AppendLast,
    Delete,
    DeleteAll,
}

#[derive(Debug)]
pub struct Edit {
    pub name: Name,
    pub mode: Mode,
    /// None for that of the value that was found.
    pub binding: Option<Binding>,
    pub values: Vec<Expression>,
}

#[derive(Debug)]
pub enum Step {
    Test(Test),
    Edit(Edit),
}

/// Done until a test fails.
pub type Rule = Vec<Step>;

pub fn compare(first: &Value, comparison: Comparison, ignore_blanks: bool, second: &Value) -> bool {
    use Comparison::*;
    let kinds = |value: &Value| std::mem::discriminant(value);
    let turned;
    let (first, second) = if kinds(first) == kinds(second) {
        (first, second)
    } else {
        turned = Value::alike(first, second);
        (&turned.0, &turned.1)
    };
    let ordered = |order: Option<std::cmp::Ordering>| {
        order.is_some_and(|order| match comparison {
            Equal | Contains | Listing => order.is_eq(),
            NotEqual | NotContains => order.is_ne(),
            Less => order.is_lt(),
            LessEqual => order.is_le(),
            More => order.is_gt(),
            MoreEqual => order.is_ge(),
        })
    };
    let sets = |equal: bool, contains: &dyn Fn() -> bool| match comparison {
        Equal => equal,
        NotEqual => !equal,
        Contains | Listing => contains(),
        NotContains => !contains(),
        _ => false,
    };
    match (first, second) {
        (Value::Integer(first), Value::Integer(second)) => ordered(first.partial_cmp(second)),
        (Value::Real(first), Value::Real(second)) => ordered(first.partial_cmp(second)),
        (Value::Bool(first), Value::Bool(second)) => {
            let same = first == second;
            match comparison {
                Equal => same,
                NotEqual => !same,
                Contains | Listing | MoreEqual => same || first.is_none(),
                NotContains => !(same || first.is_none()),
                Less => !same && second.is_none(),
                LessEqual => same || second.is_none(),
                More => !same && first.is_none(),
            }
        }
        (Value::Text(first), Value::Text(second)) => {
            let same = if ignore_blanks {
                first.squeezed == second.squeezed
            } else {
                first.folded == second.folded
            };
            match comparison {
                Equal | Listing => same,
                NotEqual => !same,
                Contains => first.folded.contains(&second.folded),
                NotContains => !first.folded.contains(&second.folded),
                _ => false,
            }
        }
        (Value::Range(a, b), Value::Range(c, d)) => match comparison {
            Less => b < c,
            LessEqual => b <= c,
            More => a > d,
            MoreEqual => a >= d,
            _ => sets(a == c && b == d, &|| a >= c && b <= d),
        },
        (Value::Chars(first), Value::Chars(second)) => {
            sets(first == second, &|| second.is_subset(first))
        }
        (Value::Languages(first), Value::Languages(second)) => {
            sets(first == second, &|| first.contains(second))
        }
        (Value::Void, Value::Void) => matches!(comparison, Equal | Contains | Listing),
        // Different kinds.
        _ => matches!(comparison, NotEqual | NotContains),
    }
}

impl Expression {
    fn value(&self, pattern: &Pattern) -> Value {
        match self {
            Expression::Value(value) => value.clone(),
            Expression::Name(name) => pattern.first(*name).cloned().unwrap_or(Value::Void),
            Expression::If(parts) => match parts[0].value(pattern) {
                Value::Bool(value) => {
                    parts[if value != Some(false) { 1 } else { 2 }].value(pattern)
                }
                _ => Value::Void,
            },
            Expression::Change(change, inner) => match (change, inner.value(pattern)) {
                (Change::Not, Value::Bool(value)) => Value::Bool(Some(value == Some(false))),
                (Change::Not, _) => Value::Void,
                (_, Value::Integer(value)) => Value::Integer(value),
                (Change::Floor, Value::Real(value)) => Value::Integer(value.floor() as i32),
                (Change::Ceil, Value::Real(value)) => Value::Integer(value.ceil() as i32),
                (Change::Round, Value::Real(value)) => Value::Integer((value + 0.5).floor() as i32),
                (Change::Truncate, Value::Real(value)) => Value::Integer(value as i32),
                _ => Value::Void,
            },
            Expression::Operator(operator, parts) => {
                let (first, second) = (parts[0].value(pattern), parts[1].value(pattern));
                calculate(*operator, &first, &second)
            }
        }
    }
}

fn calculate(operator: Operator, first: &Value, second: &Value) -> Value {
    if let Operator::Compare(comparison) = operator {
        return Value::Bool(Some(compare(first, comparison, false, second)));
    }
    match Value::alike(first, second) {
        (Value::Real(first), Value::Real(second)) => {
            let result = match operator {
                Operator::Plus => first + second,
                Operator::Minus => first - second,
                Operator::Times => first * second,
                Operator::Divide => first / second,
                _ => return Value::Void,
            };
            match result as i32 {
                whole if f64::from(whole) == result => Value::Integer(whole),
                _ => Value::Real(result),
            }
        }
        (Value::Bool(first), Value::Bool(second)) => {
            let (first, second) = (first != Some(false), second != Some(false));
            match operator {
                Operator::Or => Value::Bool(Some(first || second)),
                Operator::And => Value::Bool(Some(first && second)),
                _ => Value::Void,
            }
        }
        (Value::Text(first), Value::Text(second)) => match operator {
            Operator::Plus => Value::text(&format!("{}{}", first.text, second.text)),
            _ => Value::Void,
        },
        (Value::Chars(first), Value::Chars(second)) => match operator {
            Operator::Plus => Value::Chars(Arc::new(first.union(&second))),
            Operator::Minus => Value::Chars(Arc::new(first.without(&second))),
            _ => Value::Void,
        },
        (Value::Languages(first), Value::Languages(second)) => match operator {
            Operator::Plus => Value::Languages(Arc::new(first.union(&second))),
            Operator::Minus => Value::Languages(Arc::new(first.without(&second))),
            _ => Value::Void,
        },
        _ => Value::Void,
    }
}

impl Test {
    /// Which value passes.
    fn find(&self, pattern: &Pattern, list: &[Entry]) -> Option<usize> {
        let mut found = None;
        for wanted in &self.values {
            let wanted = wanted.value(pattern);
            let passes =
                |entry: &Entry| compare(&entry.0, self.comparison, self.ignore_blanks, &wanted);
            // As in Fontconfig, which looks families up in a table first.
            if self.name == Name::FAMILY
                && self.comparison == Comparison::Equal
                && !list.iter().any(passes)
            {
                found = None;
                continue;
            }
            if self.which == Which::All {
                found = if list.iter().all(passes) {
                    found.or(Some(0))
                } else {
                    None
                };
            } else {
                found = found.or_else(|| list.iter().position(passes));
            }
        }
        found
    }
}

/// Changes the pattern by each of the rules, in their order. `names` is how many there can be.
pub fn apply(rules: &[Rule], pattern: &mut Pattern, names: usize) {
    // Where the first test of each name found its value.
    let mut marks: Vec<Option<usize>> = vec![None; names];
    let mut marked = Vec::new();
    for rule in rules {
        for name in marked.drain(..) {
            marks[name] = None;
        }
        for step in rule {
            match step {
                Step::Test(test) => {
                    let list = pattern.get(test.name);
                    if list.is_empty() {
                        if test.which == Which::All {
                            continue;
                        }
                        break;
                    }
                    let found = test.find(pattern, list);
                    let Some(place) = found else {
                        break;
                    };
                    let index = usize::from(test.name.0);
                    if test.marks && marks[index].is_none() {
                        marks[index] = found;
                        marked.push(index);
                    }
                    if test.which == Which::First && place != 0
                        || test.which == Which::NotFirst && place == 0
                    {
                        break;
                    }
                }
                Step::Edit(edit) => edit.apply(pattern, &mut marks[usize::from(edit.name.0)]),
            }
        }
    }
}

impl Edit {
    fn apply(&self, pattern: &mut Pattern, mark: &mut Option<usize>) {
        let values = self.values.iter().map(|value| value.value(pattern));
        let mut values: Vec<_> = values.filter(|value| *value != Value::Void).collect();
        // One that does not fit spoils them all.
        if values.iter().any(|value| !value.fits(self.name)) {
            values.clear();
        }
        pattern.edit(self.name, |list| {
            // Without a mark, those that go to a place go to the ends instead.
            let at = mark.filter(|at| *at < list.len());
            let same = match (self.mode, at) {
                (Mode::Assign | Mode::Prepend | Mode::Append, Some(at)) => list[at].1,
                _ => Binding::Weak,
            };
            let count = values.len();
            let new = values
                .into_iter()
                .map(|value| (value, self.binding.unwrap_or(same)));
            match (self.mode, at) {
                (Mode::Assign, Some(at)) => {
                    list.splice(at..=at, new);
                    // Later ones go to the same place.
                    *mark = (count > 0).then_some(at);
                }
                (Mode::Assign | Mode::AssignReplace, _) => {
                    list.clear();
                    list.extend(new);
                    *mark = None;
                }
                (Mode::Prepend, Some(at)) => {
                    list.splice(at..at, new);
                    *mark = Some(at + count);
                }
                (Mode::Prepend | Mode::PrependFirst, _) => {
                    list.splice(..0, new);
                    *mark = at.map(|at| at + count);
                }
                (Mode::Append, Some(at)) => {
                    list.splice(at + 1..at + 1, new);
                }
                (Mode::Append | Mode::AppendLast, _) => list.extend(new),
                (Mode::Delete, Some(at)) => {
                    list.remove(at);
                    *mark = None;
                }
                (Mode::Delete | Mode::DeleteAll, _) => {
                    list.clear();
                    *mark = None;
                }
            }
        });
    }
}
