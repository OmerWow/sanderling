//! The sizes that blocks come in: steps of 8 bytes up to 64, then eight sizes for each doubling, so
//! that at most an eighth of a block is wasted.

/// How many sizes there are.
pub const COUNT: usize = 88;
/// The largest one. Anything above gets slices of its own.
pub const LARGEST: usize = 64 << 10;

pub const SMALL: usize = 1 << 10;

static SMALL_ONES: [u8; SMALL / 8 + 1] = {
    let mut table = [0; SMALL / 8 + 1];
    let mut i = 1;
    while i < table.len() {
        table[i] = calculate(i * 8) as u8;
        i += 1;
    }
    table
};

const fn calculate(size: usize) -> usize {
    if size <= 64 {
        return size.saturating_sub(1) / 8;
    }
    let last = size - 1;
    let doubling = last.ilog2() as usize;
    8 + (doubling - 6) * 8 + ((last >> (doubling - 3)) & 7)
}

/// The smallest class with room for `size` bytes, which are at most [`LARGEST`].
///
/// If `size` is a multiple of a power of two, so are the blocks of its class.
#[inline(always)]
pub fn class(size: usize) -> usize {
    if size <= SMALL {
        usize::from(SMALL_ONES[size.div_ceil(8)])
    } else {
        calculate(size)
    }
}

/// The size of the blocks of a class.
pub const fn size(class: usize) -> usize {
    if class < 8 {
        return (class + 1) * 8;
    }
    let doubling = 6 + (class - 8) / 8;
    (1 << doubling) + ((class - 8) % 8 + 1) * (1 << (doubling - 3))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_size_has_the_smallest_class_that_fits() {
        for bytes in 0..=LARGEST {
            let class = class(bytes);
            assert!(class < COUNT && size(class) >= bytes, "{bytes}");
            assert!(class == 0 || size(class - 1) < bytes, "{bytes}");
            for power in 3..=16 {
                if bytes > 0 && bytes % (1 << power) == 0 {
                    assert_eq!(size(class) % (1 << power), 0, "{bytes}");
                }
            }
        }
        assert_eq!(size(COUNT - 1), LARGEST);
    }
}
