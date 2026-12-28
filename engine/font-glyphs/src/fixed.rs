//! Numbers with a fixed point. Coordinates have 6 bits after it, and factors 16.

/// `a * b`, where `b` has 16 bits after the point.
pub(crate) fn mul(a: i32, b: i32) -> i32 {
    let product = i64::from(a) * i64::from(b);
    ((product + 0x8000 + (product >> 63)) >> 16) as i32
}

/// `a / b` with 16 bits after the point.
pub(crate) fn div(a: i32, b: i32) -> i32 {
    mul_div(a, 0x10000, b)
}

/// `a * b / c`.
pub(crate) fn mul_div(a: i32, b: i32, c: i32) -> i32 {
    let product = i64::from(a) * i64::from(b);
    let divisor = i64::from(c).abs();
    if divisor == 0 {
        return if product < 0 { -i32::MAX } else { i32::MAX };
    }
    let quotient = (product.abs() + divisor / 2) / divisor;
    let is_negative = (product < 0) != (c < 0);
    (if is_negative { -quotient } else { quotient }) as i32
}

/// Makes a vector one long, with 16 bits after the point, and returns how long it was.
pub(crate) fn normalize(vector: (i32, i32)) -> ((i32, i32), i32) {
    let (mut x, mut y) = (vector.0.unsigned_abs(), vector.1.unsigned_abs());
    if x == 0 || y == 0 {
        let unit = (vector.0.signum() * 0x10000, vector.1.signum() * 0x10000);
        return (unit, (x + y) as i32);
    }
    let estimate = |x: u32, y: u32| if x > y { x + (y >> 1) } else { y + (x >> 1) };
    let mut length = estimate(x, y);
    let mut shift = length.leading_zeros() as i32;
    shift -= 15 + i32::from(length >= (0xaaaa_aaaa_u32 >> shift));
    if shift > 0 {
        x <<= shift;
        y <<= shift;
        length = estimate(x, y);
    } else {
        x >>= -shift;
        y >>= -shift;
        length >>= -shift;
    }

    // Newton's method, starting at a rough guess of one divided by the length, minus one.
    let mut inverse = 0x10000 - length as i32;
    let (mut u, mut v);
    loop {
        u = (x as i32 + ((x as i32).wrapping_mul(inverse) >> 16)) as u32;
        v = (y as i32 + ((y as i32).wrapping_mul(inverse) >> 16)) as u32;
        let square = u.wrapping_mul(u).wrapping_add(v.wrapping_mul(v)) as i32;
        let error = square.wrapping_neg() / 0x200;
        let error = error.wrapping_mul((0x10000 + inverse) >> 8) / 0x10000;
        inverse += error;
        if error <= 0 {
            break;
        }
    }
    let product = u.wrapping_mul(x).wrapping_add(v.wrapping_mul(y)) as i32;
    let mut length = (0x10000 + product / 0x10000) as u32;
    if shift > 0 {
        length = (length + (1 << (shift - 1))) >> shift;
    } else {
        length <<= -shift;
    }
    let unit = (vector.0.signum() * u as i32, vector.1.signum() * v as i32);
    (unit, length as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halves_are_rounded_away_from_zero() {
        assert_eq!(mul(1, 0x8000), 1);
        assert_eq!(mul(-1, 0x8000), -1);
        assert_eq!(mul_div(-5, 1, 2), -3);
        assert_eq!(div(1, 0), i32::MAX);
    }

    #[test]
    fn vectors_become_one_long() {
        for vector in [(3, 4), (-300, 400), (1, -1), (0, -7), (70_000, 1)] {
            let ((x, y), length) = normalize(vector);
            let expected = f64::from(vector.0).hypot(f64::from(vector.1));
            // It is right to about 15 bits, as in FreeType.
            let allowed = 1.0 + expected / 32768.0;
            assert!((f64::from(length) - expected).abs() <= allowed, "{vector:?}: {length}");
            let unit = f64::from(x).hypot(f64::from(y)) / 65536.0;
            assert!((unit - 1.0).abs() < 0.001, "{vector:?}");
        }
        assert_eq!(normalize((0, 0)), ((0, 0), 0));
    }
}
