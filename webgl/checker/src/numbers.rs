//! The numbers in a source.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Integer {
    /// The greatest number there is, if it is too large.
    pub value: u32,
    pub overflows: bool,
    /// Whether a `u` stands behind it.
    pub unsigned: bool,
}

/// Reads a decimal, octal or hexadecimal number.
pub fn read_integer(text: &str) -> Option<Integer> {
    let digits = text.strip_suffix(['u', 'U']).unwrap_or(text);
    let unsigned = digits.len() < text.len();
    let (digits, base) = match digits.as_bytes() {
        [b'0', b'x' | b'X', ..] => (&digits[2..], 16),
        [b'0', _, ..] => (&digits[1..], 8),
        _ => (digits, 10),
    };
    if digits.is_empty() {
        return None;
    }
    let mut value = 0u32;
    let mut overflows = false;
    for digit in digits.chars() {
        let digit = digit.to_digit(base)?;
        match value
            .checked_mul(base)
            .and_then(|value| value.checked_add(digit))
        {
            Some(next) if !overflows => value = next,
            _ => (value, overflows) = (u32::MAX, true),
        }
    }
    Some(Integer {
        value,
        overflows,
        unsigned,
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Float {
    /// The greatest number there is, if it is too large.
    pub value: f32,
    pub overflows: bool,
    /// Whether an `f` stands behind it.
    pub suffixed: bool,
}

pub fn read_float(text: &str) -> Option<Float> {
    let digits = text.strip_suffix(['f', 'F']).unwrap_or(text);
    // Rust has words for some numbers, which begin with letters.
    if !digits.starts_with(|first: char| first.is_ascii_digit() || first == '.') {
        return None;
    }
    let value: f32 = digits.parse().ok()?;
    Some(Float {
        value: value.min(f32::MAX),
        overflows: value > f32::MAX,
        suffixed: digits.len() < text.len(),
    })
}
