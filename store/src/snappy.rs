//! Unpacks Snappy, which Chrome and Brave use for what they store.

/// Of what a packed text says it unpacks to.
const LARGEST: usize = 1 << 30;

/// None if it is damaged.
pub fn unpack(packed: &[u8]) -> Option<Vec<u8>> {
    let mut size = 0;
    let mut rest = packed;
    for shift in (0..35).step_by(7) {
        let (byte, after) = rest.split_first()?;
        rest = after;
        size |= usize::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            break;
        }
    }
    // The shortest packed form has 64 bytes for each 3, so a small file cannot ask for much memory.
    if size > LARGEST || size / 22 > packed.len() {
        return None;
    }
    let mut output = Vec::with_capacity(size);
    while let Some((&tag, after)) = rest.split_first() {
        rest = after;
        let mut number = |length: usize| {
            let (bytes, after) = rest.split_at_checked(length)?;
            rest = after;
            Some((bytes.iter().rev()).fold(0, |number, byte| number << 8 | usize::from(*byte)))
        };
        let (length, offset) = match tag & 3 {
            0 => {
                let length = usize::from(tag >> 2);
                let length = 1 + match length.checked_sub(59) {
                    None | Some(0) => length,
                    Some(bytes) => number(bytes)?,
                };
                let (literal, after) = rest.split_at_checked(length)?;
                rest = after;
                if output.len() + length > size {
                    return None;
                }
                output.extend_from_slice(literal);
                continue;
            }
            1 => (
                4 + usize::from(tag >> 2 & 7),
                usize::from(tag >> 5) << 8 | number(1)?,
            ),
            2 => (1 + usize::from(tag >> 2), number(2)?),
            _ => (1 + usize::from(tag >> 2), number(4)?),
        };
        let start = output.len().checked_sub(offset).filter(|_| offset > 0)?;
        if output.len() + length > size {
            return None;
        }
        if offset >= length {
            output.extend_from_within(start..start + length);
        } else {
            // It repeats what it is writing.
            for index in start..start + length {
                output.push(output[index]);
            }
        }
    }
    (output.len() == size).then_some(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unpacking() {
        assert_eq!(unpack(&[0]).unwrap(), b"");
        assert_eq!(unpack(b"\x05\x10hello").unwrap(), b"hello");
        // "ab" and then ten bytes from two back.
        assert_eq!(unpack(b"\x0c\x04ab\x26\x02\0").unwrap(), b"abababababab");
        assert_eq!(unpack(b"\x06\x04ab\x01\x02").unwrap(), b"ababab");
        let long = [&[0x80, 0x02, 60 << 2, 0xff][..], &[b'x'; 256]].concat();
        assert_eq!(unpack(&long).unwrap(), [b'x'; 256]);
    }

    #[test]
    fn damaged() {
        for packed in [
            &b""[..],
            b"\x05\x10hell",
            b"\x04\x10hello",
            b"\x06\x10hello",
            b"\x0c\x04ab\x26\x03\0",
            b"\x0c\x04ab\x26\0\0",
            b"\xff\xff\xff\xff\x03\0a",
        ] {
            assert_eq!(unpack(packed), None, "{packed:?}");
        }
    }
}
