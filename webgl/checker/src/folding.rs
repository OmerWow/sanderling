//! What functions of the language return for constants. Where the language leaves it open, it is
//! 0, as in ANGLE.

use crate::constant::Value;
use crate::types::{Base, Scalar, Type};

/// Works out a function whose arguments have been checked. None if it is not for constants.
pub fn call(name: &str, arguments: &[(&[Value], Type)], result: Type) -> Option<Vec<Value>> {
    let (first, first_type) = *arguments.first()?;
    let floats =
        |values: &[Value]| -> Vec<f32> { values.iter().map(|value| value.float()).collect() };
    let a = floats(first);
    match arguments {
        [_] => one(name, first, &a, first_type, result),
        _ => several(name, arguments, result),
    }
}

fn number(value: f32) -> Vec<Value> {
    vec![Value::Float(value)]
}

fn numbers(values: impl IntoIterator<Item = f32>) -> Vec<Value> {
    values.into_iter().map(Value::Float).collect()
}

fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).fold(0.0, |sum, (a, b)| sum + a * b)
}

fn length(values: &[f32]) -> f32 {
    match values {
        [only] => only.abs(),
        _ => dot(values, values).sqrt(),
    }
}

fn one(name: &str, values: &[Value], a: &[f32], ty: Type, result: Type) -> Option<Vec<Value>> {
    let known = |known: bool, value: f32| if known { value } else { 0.0 };
    let each: fn(f32) -> f32 = match name {
        "radians" => f32::to_radians,
        "degrees" => f32::to_degrees,
        "sin" => f32::sin,
        "cos" => f32::cos,
        "tan" => f32::tan,
        "asin" => |x| if x.abs() > 1.0 { 0.0 } else { x.asin() },
        "acos" => |x| if x.abs() > 1.0 { 0.0 } else { x.acos() },
        "atan" => f32::atan,
        "sinh" => f32::sinh,
        "cosh" => f32::cosh,
        "tanh" => f32::tanh,
        "asinh" => f32::asinh,
        "acosh" => |x| if x < 1.0 { 0.0 } else { x.acosh() },
        "atanh" => |x| if x.abs() >= 1.0 { 0.0 } else { x.atanh() },
        "exp" => f32::exp,
        "exp2" => f32::exp2,
        "log" => |x| if x <= 0.0 { 0.0 } else { x.ln() },
        "log2" => |x| if x <= 0.0 { 0.0 } else { x.log2() },
        "sqrt" => |x| if x < 0.0 { 0.0 } else { x.sqrt() },
        "inversesqrt" => |x| if x <= 0.0 { 0.0 } else { 1.0 / x.sqrt() },
        "floor" => f32::floor,
        "ceil" => f32::ceil,
        "trunc" => f32::trunc,
        "round" => f32::round,
        "roundEven" => f32::round_ties_even,
        "fract" => |x| x - x.floor(),
        "abs" if values.iter().all(|value| matches!(value, Value::Float(_))) => f32::abs,
        "sign" if values.iter().all(|value| matches!(value, Value::Float(_))) => |x| {
            if x > 0.0 {
                1.0
            } else if x < 0.0 {
                -1.0
            } else {
                0.0
            }
        },
        _ => {
            return Some(match name {
                "abs" | "sign" => {
                    let integer = |value: &Value| match (name, value) {
                        ("abs", Value::Int(value)) => Some(Value::Int(value.wrapping_abs())),
                        (_, Value::Int(value)) => Some(Value::Int(value.signum())),
                        _ => None,
                    };
                    return values.iter().map(integer).collect();
                }
                "length" => number(length(a)),
                "normalize" => {
                    let length = length(a);
                    numbers(a.iter().map(|x| known(length != 0.0, x / length)))
                }
                "any" => vec![Value::Bool(values.iter().any(|value| value.truth()))],
                "all" => vec![Value::Bool(values.iter().all(|value| value.truth()))],
                "not" => values
                    .iter()
                    .map(|value| Value::Bool(!value.truth()))
                    .collect(),
                "isnan" => a.iter().map(|x| Value::Bool(x.is_nan())).collect(),
                "isinf" => a.iter().map(|x| Value::Bool(x.is_infinite())).collect(),
                "floatBitsToInt" => a.iter().map(|x| Value::Int(x.to_bits() as i32)).collect(),
                "floatBitsToUint" => a.iter().map(|x| Value::Uint(x.to_bits())).collect(),
                "intBitsToFloat" | "uintBitsToFloat" => numbers(
                    values
                        .iter()
                        .map(|value| f32::from_bits(value.integer().unwrap_or_default() as u32)),
                ),
                "packSnorm2x16" => {
                    pack(a, |x| (x.clamp(-1.0, 1.0) * 32767.0).round() as i32 as u16)
                }
                "packUnorm2x16" => pack(a, |x| (x.clamp(0.0, 1.0) * 65535.0).round() as u16),
                "packHalf2x16" => pack(a, to_half),
                "unpackSnorm2x16" => unpack(values, |bits| {
                    (f32::from(bits as i16) / 32767.0).clamp(-1.0, 1.0)
                }),
                "unpackUnorm2x16" => unpack(values, |bits| f32::from(bits) / 65535.0),
                "unpackHalf2x16" => unpack(values, from_half),
                "transpose" => {
                    let Base::Matrix { columns, rows } = result.base else {
                        return None;
                    };
                    let [columns, rows] = [columns, rows].map(usize::from);
                    (0..columns * rows)
                        .map(|index| values[index % rows * columns + index / rows])
                        .collect()
                }
                "determinant" => number(determinant(a, usize::from(rows(ty)?))),
                "inverse" => numbers(inverse(a, usize::from(rows(ty)?))),
                _ => return None,
            });
        }
    };
    Some(numbers(a.iter().map(|x| each(*x))))
}

fn rows(ty: Type) -> Option<u8> {
    match ty.base {
        Base::Matrix { rows, .. } => Some(rows),
        _ => None,
    }
}

fn pack(values: &[f32], half: impl Fn(f32) -> u16) -> Vec<Value> {
    let [low, high] = [0, 1].map(|index| u32::from(half(values[index])));
    vec![Value::Uint(high << 16 | low)]
}

fn unpack(values: &[Value], half: impl Fn(u16) -> f32) -> Vec<Value> {
    let bits = values[0].integer().unwrap_or_default() as u32;
    numbers([half(bits as u16), half((bits >> 16) as u16)])
}

fn to_half(value: f32) -> u16 {
    let sign = if value.is_sign_negative() { 0x8000 } else { 0 };
    let value = value.abs();
    let bits = if value.is_nan() {
        0x7e00
    } else if value >= 65520.0 {
        0x7c00
    } else if value < 1.0 / 16384.0 {
        // The smallest ones have a fixed step.
        (value * 16_777_216.0).round_ties_even() as u16
    } else {
        // Rounds in the last bit that remains, which may carry into the exponent.
        let bits = value.to_bits();
        let rest = bits & 0x1fff;
        let kept = (bits >> 13) - (112 << 10);
        let up = rest > 0x1000 || rest == 0x1000 && kept & 1 == 1;
        (kept + u32::from(up)) as u16
    };
    sign | bits
}

fn from_half(bits: u16) -> f32 {
    let fraction = f32::from(bits & 0x3ff);
    let value = match bits >> 10 & 0x1f {
        0 => fraction / 16_777_216.0,
        31 if fraction == 0.0 => f32::INFINITY,
        31 => f32::NAN,
        exponent => (1.0 + fraction / 1024.0) * 2f32.powi(i32::from(exponent) - 15),
    };
    if bits & 0x8000 == 0 { value } else { -value }
}

/// The determinant of what remains of a square matrix without a column and a row.
fn minor(matrix: &[f32], size: usize, column: usize, row: usize) -> f32 {
    let rest: Vec<f32> = (0..size * size)
        .filter(|index| index / size != column && index % size != row)
        .map(|index| matrix[index])
        .collect();
    determinant(&rest, size - 1)
}

fn determinant(matrix: &[f32], size: usize) -> f32 {
    match size {
        0 => 1.0,
        1 => matrix[0],
        _ => (0..size)
            .map(|row| {
                let sign = if row % 2 == 0 { 1.0 } else { -1.0 };
                sign * matrix[row] * minor(matrix, size, 0, row)
            })
            .sum(),
    }
}

fn inverse(matrix: &[f32], size: usize) -> Vec<f32> {
    let determinant = determinant(matrix, size);
    (0..size * size)
        .map(|index| {
            let (column, row) = (index / size, index % size);
            let sign = if (column + row) % 2 == 0 { 1.0 } else { -1.0 };
            if determinant == 0.0 {
                0.0
            } else {
                sign * minor(matrix, size, row, column) / determinant
            }
        })
        .collect()
}

fn several(name: &str, arguments: &[(&[Value], Type)], result: Type) -> Option<Vec<Value>> {
    let values = |index: usize| arguments.get(index).map(|(values, _)| *values);
    let count = usize::from(result.components());
    // A scalar can stand for a vector with the same number everywhere.
    let at = |index: usize, component: usize| {
        let values = arguments[index].0;
        if values.len() == 1 {
            values[0]
        } else {
            values[component]
        }
    };
    let float = |index: usize, component: usize| at(index, component).float();
    let all = |index: usize| -> Vec<f32> {
        let size = arguments.iter().map(|(values, _)| values.len()).max();
        (0..size.unwrap_or(1))
            .map(|component| float(index, component))
            .collect()
    };
    let each = |inner: &dyn Fn(usize) -> f32| Some(numbers((0..count).map(inner)));
    let flags = |inner: &dyn Fn(usize) -> bool| {
        Some((0..count).map(|index| Value::Bool(inner(index))).collect())
    };
    let ordered = |index: usize, a: usize, b: usize| match (at(a, index), at(b, index)) {
        (Value::Float(a), Value::Float(b)) => a.partial_cmp(&b),
        (a, b) => a.integer().partial_cmp(&b.integer()),
    };
    match name {
        "atan" => each(&|index| {
            let (y, x) = (float(0, index), float(1, index));
            if x == 0.0 && y == 0.0 {
                0.0
            } else {
                y.atan2(x)
            }
        }),
        "pow" => each(&|index| {
            let (x, y) = (float(0, index), float(1, index));
            if x < 0.0 || x == 0.0 && y <= 0.0 {
                0.0
            } else {
                x.powf(y)
            }
        }),
        "mod" => each(&|index| {
            let (x, y) = (float(0, index), float(1, index));
            x - y * (x / y).floor()
        }),
        "min" | "max" => Some(
            (0..count)
                .map(|index| {
                    let second = match ordered(index, 1, 0) {
                        Some(order) if name == "min" => order.is_lt(),
                        Some(order) => order.is_gt(),
                        None => false,
                    };
                    at(second.into(), index)
                })
                .collect(),
        ),
        "clamp" => Some(
            (0..count)
                .map(|index| {
                    if ordered(index, 1, 2).is_none_or(|order| order.is_gt()) {
                        Value::Int(0).convert(result.scalar().unwrap_or(Scalar::Float))
                    } else if ordered(index, 0, 1).is_some_and(|order| order.is_lt()) {
                        at(1, index)
                    } else if ordered(index, 0, 2).is_some_and(|order| order.is_gt()) {
                        at(2, index)
                    } else {
                        at(0, index)
                    }
                })
                .collect(),
        ),
        "mix" => Some(
            (0..count)
                .map(|index| match at(2, index) {
                    Value::Bool(second) => at(second.into(), index),
                    share => {
                        let share = share.float();
                        Value::Float(float(0, index) * (1.0 - share) + float(1, index) * share)
                    }
                })
                .collect(),
        ),
        "step" => each(&|index| {
            if float(1, index) < float(0, index) {
                0.0
            } else {
                1.0
            }
        }),
        "smoothstep" => each(&|index| {
            let [low, high, x] = [0, 1, 2].map(|argument| float(argument, index));
            if low >= high {
                return 0.0;
            }
            let share = ((x - low) / (high - low)).clamp(0.0, 1.0);
            share * share * (3.0 - 2.0 * share)
        }),
        "distance" => {
            let gaps: Vec<f32> = all(0).iter().zip(all(1)).map(|(a, b)| a - b).collect();
            Some(number(length(&gaps)))
        }
        "dot" => Some(number(dot(&all(0), &all(1)))),
        "cross" => {
            let (a, b) = (all(0), all(1));
            let part = |i: usize, j: usize| a[i] * b[j] - b[i] * a[j];
            Some(numbers([part(1, 2), part(2, 0), part(0, 1)]))
        }
        "faceforward" => {
            let towards = dot(&all(2), &all(1)) < 0.0;
            each(&|index| {
                if towards {
                    float(0, index)
                } else {
                    -float(0, index)
                }
            })
        }
        "reflect" => {
            let along = dot(&all(1), &all(0));
            each(&|index| float(0, index) - 2.0 * along * float(1, index))
        }
        "refract" => {
            let ratio = float(2, 0);
            // The ratio is a scalar, and makes no vector of the others longer.
            let along: f32 = (0..count)
                .map(|index| float(0, index) * float(1, index))
                .sum();
            let k = 1.0 - ratio * ratio * (1.0 - along * along);
            each(&|index| {
                if k < 0.0 {
                    0.0
                } else {
                    ratio * float(0, index) - (ratio * along + k.sqrt()) * float(1, index)
                }
            })
        }
        "matrixCompMult" => each(&|index| float(0, index) * float(1, index)),
        "outerProduct" => {
            let rows = values(0)?.len();
            each(&|index| {
                values(0).map_or(0.0, |column| column[index % rows].float())
                    * float(1, index / rows)
            })
        }
        "lessThan" => flags(&|index| ordered(index, 0, 1).is_some_and(|order| order.is_lt())),
        "lessThanEqual" => flags(&|index| ordered(index, 0, 1).is_some_and(|order| order.is_le())),
        "greaterThan" => flags(&|index| ordered(index, 0, 1).is_some_and(|order| order.is_gt())),
        "greaterThanEqual" => {
            flags(&|index| ordered(index, 0, 1).is_some_and(|order| order.is_ge()))
        }
        "equal" => flags(&|index| at(0, index) == at(1, index)),
        "notEqual" => flags(&|index| at(0, index) != at(1, index)),
        _ => None,
    }
}
