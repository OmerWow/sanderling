//! The values of constant expressions, and operators on them.

use std::fmt::Write;

use crate::types::{Base, Scalar, Type};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Value {
    Float(f32),
    Int(i32),
    Uint(u32),
    Bool(bool),
}

impl Value {
    /// What the constructor of another scalar makes of it.
    pub fn convert(self, to: Scalar) -> Value {
        match to {
            Scalar::Float => Value::Float(self.float()),
            Scalar::Int => Value::Int(match self {
                Value::Float(value) => value as i32,
                Value::Int(value) => value,
                Value::Uint(value) => value as i32,
                Value::Bool(value) => value.into(),
            }),
            Scalar::Uint => Value::Uint(match self {
                // Below zero the language leaves it open. This is what most cards do.
                Value::Float(value) if value < 0.0 => value as i32 as u32,
                Value::Float(value) => value as u32,
                Value::Int(value) => value as u32,
                Value::Uint(value) => value,
                Value::Bool(value) => value.into(),
            }),
            Scalar::Bool => Value::Bool(self.truth()),
        }
    }

    pub fn float(self) -> f32 {
        match self {
            Value::Float(value) => value,
            Value::Int(value) => value as f32,
            Value::Uint(value) => value as f32,
            Value::Bool(value) => value.into(),
        }
    }

    pub fn truth(self) -> bool {
        match self {
            Value::Float(value) => value != 0.0,
            Value::Int(value) => value != 0,
            Value::Uint(value) => value != 0,
            Value::Bool(value) => value,
        }
    }

    /// Its value if it is an integer.
    pub fn integer(self) -> Option<i64> {
        match self {
            Value::Int(value) => Some(value.into()),
            Value::Uint(value) => Some(value.into()),
            _ => None,
        }
    }

    pub fn print(self, out: &mut String) {
        // Writing to a string cannot fail.
        let _ = match self {
            // There is no other way to write these.
            Value::Float(value) if value.is_nan() => write!(out, "uintBitsToFloat(2143289344u)"),
            Value::Float(value) if value.is_infinite() => {
                write!(out, "{}1e99", if value < 0.0 { "-" } else { "" })
            }
            Value::Float(value) => write!(out, "{value:?}"),
            Value::Int(value) => write!(out, "{value}"),
            Value::Uint(value) => write!(out, "{value}u"),
            Value::Bool(value) => write!(out, "{value}"),
        };
    }
}

/// Works out `left op right`, whose types have been checked. None if the language does not say
/// what it is, or if the operator is not for constants.
pub fn combine(
    op: &str,
    (left, left_type): (&[Value], Type),
    (right, right_type): (&[Value], Type),
) -> Option<Vec<Value>> {
    if op == "*"
        && (left_type.is_matrix() || right_type.is_matrix())
        && let Some(product) = matrix_product((left, left_type), (right, right_type))
    {
        return Some(product);
    }
    match op {
        "==" => return Some(vec![Value::Bool(left == right)]),
        "!=" => return Some(vec![Value::Bool(left != right)]),
        _ => {}
    }
    let count = left.len().max(right.len());
    let at = |values: &[Value], index: usize| {
        if values.len() == 1 {
            values[0]
        } else {
            values[index]
        }
    };
    (0..count)
        .map(|index| combine_single(op, at(left, index), at(right, index)))
        .collect()
}

fn combine_single(op: &str, left: Value, right: Value) -> Option<Value> {
    use Value::{Bool, Float, Int, Uint};
    let shift = |value: Value| {
        let bits = value.integer().and_then(|bits| u32::try_from(bits).ok());
        bits.filter(|bits| *bits < 32)
    };
    Some(match (op, left, right) {
        ("+", Float(a), Float(b)) => Float(a + b),
        ("-", Float(a), Float(b)) => Float(a - b),
        ("*", Float(a), Float(b)) => Float(a * b),
        ("/", Float(a), Float(b)) => Float(a / b),
        ("+", Int(a), Int(b)) => Int(a.wrapping_add(b)),
        ("-", Int(a), Int(b)) => Int(a.wrapping_sub(b)),
        ("*", Int(a), Int(b)) => Int(a.wrapping_mul(b)),
        // The language leaves these open.
        ("/", Int(_), Int(0)) => Int(i32::MAX),
        ("/", Int(a), Int(b)) => Int(a.checked_div(b).unwrap_or(i32::MAX)),
        ("%", Int(_), Int(0)) => Int(i32::MAX),
        ("%", Int(a), Int(b)) if a < 0 || b < 0 => Int(0),
        ("%", Int(a), Int(b)) => Int(a % b),
        ("+", Uint(a), Uint(b)) => Uint(a.wrapping_add(b)),
        ("-", Uint(a), Uint(b)) => Uint(a.wrapping_sub(b)),
        ("*", Uint(a), Uint(b)) => Uint(a.wrapping_mul(b)),
        ("/", Uint(a), Uint(b)) => Uint(a.checked_div(b).unwrap_or(u32::MAX)),
        ("%", Uint(a), Uint(b)) => Uint(a.checked_rem(b).unwrap_or(u32::MAX)),
        ("<<", Int(a), b) => Int(shift(b).map_or(0, |bits| a << bits)),
        ("<<", Uint(a), b) => Uint(shift(b).map_or(0, |bits| a << bits)),
        (">>", Int(a), b) => Int(shift(b).map_or(0, |bits| a >> bits)),
        (">>", Uint(a), b) => Uint(shift(b).map_or(0, |bits| a >> bits)),
        ("&", Int(a), Int(b)) => Int(a & b),
        ("|", Int(a), Int(b)) => Int(a | b),
        ("^", Int(a), Int(b)) => Int(a ^ b),
        ("&", Uint(a), Uint(b)) => Uint(a & b),
        ("|", Uint(a), Uint(b)) => Uint(a | b),
        ("^", Uint(a), Uint(b)) => Uint(a ^ b),
        ("&&", Bool(a), Bool(b)) => Bool(a && b),
        ("||", Bool(a), Bool(b)) => Bool(a || b),
        ("^^", Bool(a), Bool(b)) => Bool(a != b),
        ("<" | ">" | "<=" | ">=", a, b) => {
            let order = match (a, b) {
                (Float(a), Float(b)) => a.partial_cmp(&b),
                (Int(a), Int(b)) => Some(a.cmp(&b)),
                (Uint(a), Uint(b)) => Some(a.cmp(&b)),
                _ => return None,
            };
            Bool(order.is_some_and(|order| match op {
                "<" => order.is_lt(),
                ">" => order.is_gt(),
                "<=" => order.is_le(),
                _ => order.is_ge(),
            }))
        }
        _ => return None,
    })
}

/// The product of a matrix with another or with a vector. None if one side is a scalar.
fn matrix_product(
    (left, left_type): (&[Value], Type),
    (right, right_type): (&[Value], Type),
) -> Option<Vec<Value>> {
    // A vector on the left is a row, and one on the right a column.
    let (inner, rows) = match left_type.base {
        Base::Matrix { columns, rows } => (columns, rows),
        Base::Vector(_, size) if size > 1 => (size, 1),
        _ => return None,
    };
    let columns = match right_type.base {
        Base::Matrix { columns, .. } => columns,
        Base::Vector(_, size) if size > 1 => 1,
        _ => return None,
    };
    let [inner, rows, columns] = [inner, rows, columns].map(usize::from);
    let mut product = Vec::with_capacity(rows * columns);
    for column in 0..columns {
        for row in 0..rows {
            let parts = (0..inner)
                .map(|at| left[at * rows + row].float() * right[column * inner + at].float());
            product.push(Value::Float(parts.sum()));
        }
    }
    Some(product)
}

/// Works out `-`, `+`, `!` or `~`, whose operand has been checked.
pub fn apply(op: &str, values: &[Value]) -> Option<Vec<Value>> {
    let apply = |value: &Value| {
        Some(match (op, *value) {
            ("-", Value::Float(value)) => Value::Float(-value),
            ("-", Value::Int(value)) => Value::Int(value.wrapping_neg()),
            ("-", Value::Uint(value)) => Value::Uint(value.wrapping_neg()),
            ("+", value) => value,
            ("!", Value::Bool(value)) => Value::Bool(!value),
            ("~", Value::Int(value)) => Value::Int(!value),
            ("~", Value::Uint(value)) => Value::Uint(!value),
            _ => return None,
        })
    };
    values.iter().map(apply).collect()
}

/// Works out the constructor of a scalar, vector or matrix, whose arguments have been checked.
pub fn construct(ty: Type, arguments: &[(&[Value], Type)]) -> Option<Vec<Value>> {
    let scalar = ty.scalar()?;
    let count = usize::from(ty.components());
    let zero = Value::Float(0.0);
    let one = Value::Float(1.0);
    if let Base::Matrix { rows, .. } = ty.base {
        let rows = usize::from(rows);
        // A scalar or another matrix goes onto the diagonal of the matrix.
        let from = match arguments {
            [(values, from)] if from.is_matrix() || values.len() == 1 => Some((values, from)),
            _ => None,
        };
        if let Some((values, from)) = from {
            let place = |index| (index / rows, index % rows);
            let value = |index| {
                let (column, row) = place(index);
                match from.base {
                    Base::Matrix {
                        columns: from_columns,
                        rows: from_rows,
                    } => {
                        let from_rows = usize::from(from_rows);
                        if column < usize::from(from_columns) && row < from_rows {
                            values[column * from_rows + row]
                        } else if column == row {
                            one
                        } else {
                            zero
                        }
                    }
                    _ if column == row => values[0].convert(Scalar::Float),
                    _ => zero,
                }
            };
            return Some((0..count).map(value).collect());
        }
    }
    let parts = arguments.iter().flat_map(|(values, _)| values.iter());
    let parts: Vec<Value> = parts
        .take(count)
        .map(|value| value.convert(scalar))
        .collect();
    match parts[..] {
        [only] => Some(vec![only; count]),
        _ => (parts.len() == count).then_some(parts),
    }
}
