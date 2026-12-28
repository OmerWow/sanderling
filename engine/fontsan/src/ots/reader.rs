//! Reads the big-endian numbers of a font, never past the end of what it was given.

use std::cell::Cell;

/// The font, or one of its tables, is not safe to use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refused;

pub type Checked<T = ()> = Result<T, Refused>;

/// Refuses unless this holds.
#[inline]
pub fn ensure(holds: bool) -> Checked {
    if holds { Ok(()) } else { Err(Refused) }
}

/// How much more may be read. The parts of a table can share data, so a small font can ask for
/// more reading than would ever end.
pub struct Work(Cell<u32>);

impl Work {
    /// Many times what the largest real fonts need, and well under a second.
    pub fn new() -> Self {
        Work(Cell::new(100_000_000))
    }
}

#[derive(Clone, Copy)]
pub struct Reader<'a> {
    data: &'a [u8],
    offset: usize,
    work: Option<&'a Work>,
}

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Reader { data, offset: 0, work: None }
    }

    /// Every read, also by readers made from this one, counts as work.
    pub fn limited(data: &'a [u8], work: &'a Work) -> Self {
        Reader { data, offset: 0, work: Some(work) }
    }

    /// The part that starts at `offset`, which must not be before `first`.
    #[inline]
    pub fn part(&self, offset: impl Into<u64>, first: impl Into<u64>) -> Checked<Reader<'a>> {
        let offset = offset.into();
        ensure(offset >= first.into() && offset < self.data.len() as u64)?;
        Ok(Reader { data: &self.data[offset as usize..], offset: 0, work: self.work })
    }

    /// The `length` bytes that start at `offset`.
    pub fn range(&self, offset: usize, length: usize) -> Checked<Reader<'a>> {
        let end = offset.checked_add(length).ok_or(Refused)?;
        let data = self.data.get(offset..end).ok_or(Refused)?;
        Ok(Reader { data, offset: 0, work: self.work })
    }

    #[inline]
    pub fn bytes(&mut self, count: usize) -> Checked<&'a [u8]> {
        if let Some(Work(left)) = self.work {
            left.set(left.get().checked_sub(1).ok_or(Refused)?);
        }
        let end = self.offset.checked_add(count).ok_or(Refused)?;
        let bytes = self.data.get(self.offset..end).ok_or(Refused)?;
        self.offset = end;
        Ok(bytes)
    }

    #[inline]
    fn array<const N: usize>(&mut self) -> Checked<[u8; N]> {
        self.bytes(N)?.try_into().map_err(|_| Refused)
    }

    #[inline]
    pub fn skip(&mut self, count: usize) -> Checked {
        self.bytes(count).map(|_| ())
    }

    #[inline]
    pub fn u8(&mut self) -> Checked<u8> {
        self.array::<1>().map(|[byte]| byte)
    }

    #[inline]
    pub fn u16(&mut self) -> Checked<u16> {
        self.array().map(u16::from_be_bytes)
    }

    #[inline]
    pub fn i16(&mut self) -> Checked<i16> {
        self.array().map(i16::from_be_bytes)
    }

    #[inline]
    pub fn u24(&mut self) -> Checked<u32> {
        self.array().map(|[a, b, c]| u32::from_be_bytes([0, a, b, c]))
    }

    #[inline]
    pub fn u32(&mut self) -> Checked<u32> {
        self.array().map(u32::from_be_bytes)
    }

    #[inline]
    pub fn i32(&mut self) -> Checked<i32> {
        self.array().map(i32::from_be_bytes)
    }

    /// Eight bytes as they are, such as a date.
    pub fn raw64(&mut self) -> Checked<[u8; 8]> {
        self.array()
    }

    pub fn offset(&self) -> usize {
        self.offset
    }

    pub fn len(&self) -> usize {
        self.data.len()
    }

    pub fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.offset)
    }

    /// The next read fails if this is past the end.
    pub fn seek(&mut self, offset: usize) {
        self.offset = offset;
    }
}
