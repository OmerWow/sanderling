use alloc::sync::Arc;
use core::mem::MaybeUninit;

use j8bytecode::{Constant, Insn, Op, WasmRefType, WasmStorageType};
use j8framework::paragc::WORD_POINTER_MIN;
use j8framework::{Mutation, ScopeLocal, Trace, Tracer, WordSlot};

use super::entity::{Ptr, WasmInstance, WasmTag};
use super::types::{Field, Hierarchy, Layout};
use super::{Slot, WasmTrap, WasmTypes};

pub(super) const I31_TAG: u64 = 1 << 62;
const HOST_TAG: u64 = 1 << 61;
pub(super) const I31_MASK: u64 = (1 << 31) - 1;
const I31_SIGN: u32 = 1 << 30;
const HOST_MASK: u64 = HOST_TAG - 1;
const BYTE_MASK: u64 = 0xff;
const SHORT_MASK: u64 = 0xffff;

/// What a struct, an array, an exception or a value of a script that is in none of the other words is in the heap. Its fields or elements come right after it: see
/// [`Layout`]. Machine code reads and writes them, and makes structs.
#[repr(C)]
pub struct WasmObject<'scope> {
    /// The type, by its number in the isolate's [`Types`](super::types::Types), and which kind of object this is ([`Self::REFS`], [`Self::PLAIN`]).
    head: u32,
    /// The length of an array. Of a struct, which of its words are references: see [`Layout::map`].
    len: u32,
    /// The object that scripts see it as, once they do.
    js: WordSlot<'scope>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Word {
    Null,
    I31(i32),
    Host(u32),
    Object(u64),
    Func(u64),
    Js(u64),
}

impl Word {
    pub fn decode(w: u64, h: Hierarchy) -> Self {
        match w {
            0 => Self::Null,
            _ if h == Hierarchy::Func => Self::Func(w),
            _ if Ptr::is_wasm(w) => Self::Object(w),
            _ if w >= WORD_POINTER_MIN => Self::Js(w),
            _ if w & I31_TAG != 0 => {
                let v = u32::try_from(w & I31_MASK).unwrap_or(0);
                Self::I31(if v & I31_SIGN == 0 { v.cast_signed() } else { (v | !u32::try_from(I31_MASK).unwrap_or(0)).cast_signed() })
            }
            _ => Self::Host(u32::try_from(w & HOST_MASK).unwrap_or(u32::MAX)),
        }
    }
}

impl From<Word> for u64 {
    fn from(w: Word) -> Self {
        match w {
            Word::Null => 0,
            Word::I31(v) => I31_TAG | (u64::from(v.cast_unsigned()) & I31_MASK),
            Word::Host(n) => HOST_TAG | u64::from(n),
            Word::Object(w) | Word::Func(w) | Word::Js(w) => w,
        }
    }
}

// SAFETY: these are all its references, and it has nothing else that the collector is to know of.
unsafe impl Trace for WasmObject<'_> {
    fn trace(&self, t: &mut Tracer<'_>) {
        self.js.trace(t);
        // SAFETY: the object is initialized, and its references are only read.
        self.references(|slot| unsafe { &*slot }.trace(t));
    }

    fn relocate(&mut self, t: &mut Tracer<'_>) {
        self.js.relocate(t);
        // SAFETY: nobody else has the object now.
        self.references(|slot| unsafe { &mut *slot }.relocate(t));
    }
}

impl<'scope> WasmObject<'scope> {
    /// In `head`: an array of references.
    const REFS: u32 = 1 << 30;
    /// In `head`: an array of numbers, or a value of a script.
    const PLAIN: u32 = 1 << 31;
    /// The bits of `head` that are the type. 0 is that of no struct or array.
    pub const TYPE: u32 = Self::REFS - 1;
    const EXCEPTION: u32 = 0;
    const BOX: u32 = Self::PLAIN;
    /// In `len` of a struct: it says how many words there are, and which are references comes after them.
    pub(super) const LONG: u32 = 1 << 31;

    /// Where machine code finds the parts, from the address that a reference has.
    pub const HEAD: i32 = 0;
    pub const LEN: i32 = 4;
    pub const TAIL: i32 = size_of::<Self>() as i32;
    /// The bytes from one word of a struct, or one reference of an array, to the next.
    pub const STRIDE: i32 = size_of::<WordSlot<'static>>() as i32;

    pub fn get(w: u64) -> Option<&'scope Self> {
        Ptr::get(w)
    }

    /// What objects of type `id` have in `head`.
    pub fn head_of(id: u32, layout: &Layout) -> u32 {
        id | if !layout.array { 0 } else if layout.fields[0].is_ref { Self::REFS } else { Self::PLAIN }
    }

    /// The type.
    pub fn head(&self) -> u32 {
        self.head & Self::TYPE
    }

    pub fn is_array(&self) -> bool {
        self.head & !Self::TYPE != 0
    }

    pub fn js(&self) -> &WordSlot<'scope> {
        &self.js
    }

    pub fn length(&self) -> u32 {
        self.len
    }

    pub fn is_box(&self) -> bool {
        self.head == Self::BOX
    }

    fn tail(&self) -> *mut u8 {
        (&raw const *self).wrapping_add(1).cast::<u8>().cast_mut()
    }

    /// Word `i` of a struct or element `i` of an array of references.
    fn slot(&self, i: usize) -> *mut WordSlot<'scope> {
        self.tail().cast::<WordSlot<'scope>>().wrapping_add(i)
    }

    fn references(&self, mut f: impl FnMut(*mut WordSlot<'scope>)) {
        if self.head & Self::PLAIN != 0 {
            return;
        }
        if self.head & Self::REFS != 0 {
            return (0..self.len as usize).for_each(|i| f(self.slot(i)));
        }
        let mut each = |at: usize, mut map: u32| {
            while map != 0 {
                f(self.slot(at + map.trailing_zeros() as usize));
                map &= map - 1;
            }
        };
        if self.len & Self::LONG == 0 {
            return each(0, self.len);
        }
        let words = (self.len & !Self::LONG) as usize;
        let maps = self.slot(words).cast::<u32>();
        for i in 0..words.div_ceil(32) {
            // SAFETY: the maps come after the words.
            each(i * 32, unsafe { maps.wrapping_add(i).read() });
        }
    }

    fn place(mc: &Mutation<'scope>, head: u32, len: u32, tail: usize, fill: impl FnOnce(&mut [MaybeUninit<u8>])) -> Result<u64, WasmTrap> {
        if tail > Self::MOST_BYTES {
            return Err(WasmTrap::ArrayTooLarge);
        }
        let made = mc.gc_scope().try_alloc_tail(Self { head, len, js: WordSlot::new(0) }, tail, |t| {
            if head & Self::PLAIN != 0 {
                t.fill(MaybeUninit::new(0));
            } else {
                for slot in t.chunks_exact_mut(size_of::<WordSlot<'_>>()) {
                    // SAFETY: there is room for it, and objects are aligned to eight bytes.
                    unsafe { slot.as_mut_ptr().cast::<WordSlot<'_>>().write(WordSlot::new(0)) };
                }
            }
            fill(t);
        });
        made.map(Ptr::of).map_err(|_| WasmTrap::ArrayTooLarge)
    }

    /// Bytes that an object may have in all: 1 GB.
    const MOST_BYTES: usize = 1 << 30;

    pub fn boxed(&self) -> u64 {
        // SAFETY: the value is all that comes after it.
        unsafe { self.tail().cast::<u64>().read() }
    }

    pub fn boxed_value(mc: &Mutation<'scope>, bits: u64) -> u64 {
        Self::place(mc, Self::BOX, 0, size_of::<u64>(), |t| {
            t.write_copy_of_slice(&bits.to_ne_bytes());
        })
        .unwrap_or_default()
    }

    /// A struct whose fields are zero.
    pub fn alloc(mc: &Mutation<'scope>, id: u32, layout: &Layout) -> Result<u64, WasmTrap> {
        let words = layout.words as usize * size_of::<WordSlot<'_>>();
        Self::place(mc, id, layout.map, words + size_of_val(&*layout.maps).next_multiple_of(8), |t| {
            for (to, map) in t[words..].chunks_exact_mut(size_of::<u32>()).zip(&layout.maps) {
                to.write_copy_of_slice(&map.to_ne_bytes());
            }
        })
    }

    /// An array whose elements are zero. Fails if it is too large.
    pub fn alloc_array(mc: &Mutation<'scope>, id: u32, len: u32, layout: &Layout) -> Result<u64, WasmTrap> {
        let bytes = (len as usize).checked_mul(Self::size(layout.fields[0])).ok_or(WasmTrap::ArrayTooLarge)?;
        Self::place(mc, Self::head_of(id, layout), len, bytes, |_| {})
    }

    /// The tag is the last word.
    pub fn exception(mc: &Mutation<'scope>, tag: ScopeLocal<'scope, WasmTag<'scope>>, layout: &Layout) -> Result<u64, WasmTrap> {
        let w = Self::alloc(mc, Self::EXCEPTION, layout)?;
        if let Some(o) = Self::get(w) {
            o.write(mc, Field { is_ref: true, index: layout.words - 1, storage: WasmStorageType::I8 }, 0, (Ptr::of(tag), 0));
        }
        Ok(w)
    }

    /// The tag of an exception.
    pub fn tag(&self) -> u64 {
        let words = if self.len & Self::LONG == 0 { u32::BITS - self.len.leading_zeros() } else { self.len & !Self::LONG };
        // SAFETY: an exception has at least this word, and it is a reference: the last one.
        unsafe { &*self.slot(words as usize - 1) }.get()
    }

    /// The bytes of an element of an array.
    fn size(f: Field) -> usize {
        if f.is_ref { size_of::<WordSlot<'_>>() } else { f.bytes() }
    }

    /// Where field `f`, or that element `i`, is.
    fn at(&self, f: Field, i: u32) -> *mut u8 {
        if self.is_array() {
            debug_assert!(i < self.len, "elements are looked for where they are");
            self.tail().wrapping_add(i as usize * Self::size(f))
        } else {
            self.slot(f.index as usize).cast()
        }
    }

    /// Field `f` of a struct, or element `i` of an array, which it has.
    pub fn read(&self, f: Field, i: u32) -> (u64, u128) {
        let at = self.at(f, i);
        // SAFETY: the object has it, so it is there, and nobody else writes to it now.
        unsafe {
            if f.is_ref {
                return ((*at.cast::<WordSlot<'_>>()).get(), 0);
            }
            if f.is_vector() {
                let next = if self.is_array() { 8 } else { size_of::<WordSlot<'_>>() };
                let (lo, hi) = (at.cast::<u64>().read(), at.wrapping_add(next).cast::<u64>().read());
                return (lo, u128::from(lo) | (u128::from(hi) << u64::BITS));
            }
            let bytes = if self.is_array() { f.bytes() } else { 8 };
            let v = match bytes {
                1 => u64::from(at.read()),
                2 => u64::from(at.cast::<u16>().read()),
                4 => u64::from(at.cast::<u32>().read()),
                _ => at.cast::<u64>().read(),
            };
            (v, 0)
        }
    }

    pub fn write(&self, mc: &Mutation<'scope>, f: Field, i: u32, (s, v): (u64, u128)) {
        let at = self.at(f, i);
        // SAFETY: as in `read`.
        unsafe {
            if f.is_ref {
                return (*at.cast::<WordSlot<'_>>()).set(mc.gc_scope(), s);
            }
            if f.is_vector() {
                let next = if self.is_array() { 8 } else { size_of::<WordSlot<'_>>() };
                at.cast::<u64>().write(u64::try_from(v & u128::from(u64::MAX)).unwrap_or(0));
                return at.wrapping_add(next).cast::<u64>().write(u64::try_from(v >> u64::BITS).unwrap_or(0));
            }
            // In a struct it is the word that a register would have.
            let [b, ..] = s.to_le_bytes();
            let half = u16::try_from(s & SHORT_MASK).unwrap_or(0);
            let low = u32::try_from(s & u64::from(u32::MAX)).unwrap_or(0);
            match (f.bytes(), self.is_array()) {
                (1, true) => at.write(b),
                (2, true) => at.cast::<u16>().write(half),
                (4, true) => at.cast::<u32>().write(low),
                (1, false) => at.cast::<u64>().write(u64::from(b)),
                (2, false) => at.cast::<u64>().write(u64::from(half)),
                (4, false) => at.cast::<u64>().write(u64::from(low)),
                _ => at.cast::<u64>().write(s),
            }
        }
    }

    /// The bytes of elements `at..at + n` of an array of numbers, which it has.
    fn bytes(&self, f: Field, at: u32, n: u32) -> *mut u8 {
        debug_assert!(self.head & Self::PLAIN != 0 && at + n <= self.len, "checked before");
        let _ = n;
        self.tail().wrapping_add(at as usize * f.bytes())
    }
}

/// The registers that an instruction on objects reads and writes, and what else it needs. None of them runs a script or has anything collected.
pub struct Objects<'a, 'scope> {
    pub mc: &'a Mutation<'scope>,
    pub types: &'a WasmTypes,
    /// The function's first register, and how many it has.
    pub registers: *mut u64,
    pub count: usize,
    pub instance: &'scope WasmInstance<'scope>,
    pub code: &'a j8bytecode::Code,
    /// What the work was besides the instruction itself.
    pub work: usize,
}

impl<'scope> Objects<'_, 'scope> {
    fn word(&self, r: usize) -> u64 {
        assert!(r < self.count, "a register of the function");
        // SAFETY: it is there, and nobody else uses the registers meanwhile. Those that the instruction reads were written.
        unsafe { self.registers.add(r).read() }
    }

    /// The value in register `r`, of field `f`'s width.
    fn get(&self, r: usize, f: Field) -> (u64, u128) {
        let lo = self.word(r);
        if f.is_vector() { (lo, u128::from(lo) | (u128::from(self.word(r + 1)) << u64::BITS)) } else { (lo, 0) }
    }

    fn set_word(&mut self, r: usize, w: u64) {
        assert!(r < self.count, "a register of the function");
        // SAFETY: as in `word`.
        unsafe { self.registers.add(r).write(w) }
    }

    fn set(&mut self, r: usize, f: Field, (s, v): (u64, u128)) {
        if f.is_vector() {
            self.set_word(r, u64::try_from(v & u128::from(u64::MAX)).unwrap_or(0));
            self.set_word(r + 1, u64::try_from(v >> u64::BITS).unwrap_or(0));
        } else {
            self.set_word(r, s);
        }
    }

    fn width(f: Field) -> usize {
        if f.is_vector() { 2 } else { 1 }
    }

    /// The instance's canonical id of the type index in constant `k`.
    fn ty(&self, k: usize) -> usize {
        match self.code.constants.get(k) {
            Some(Constant::Type(t)) => *t as usize,
            _ => 0,
        }
    }

    fn ref_type(&self, k: u16) -> Option<WasmRefType> {
        match self.code.constants.get(usize::from(k)) {
            Some(Constant::RefType(r)) => Some(*r),
            _ => None,
        }
    }

    /// The field that constant `k` says.
    fn field(&self, k: usize) -> Result<Field, WasmTrap> {
        match self.code.constants.get(k) {
            Some(&Constant::Field { word, storage }) => Ok(Field::new(word, storage)),
            _ => Err(WasmTrap::Unsupported),
        }
    }

    fn layout(&self, id: u32) -> Arc<Layout> {
        self.types.0.borrow().get(id).layout.clone()
    }

    fn array(&self, k: u16) -> (u32, Arc<Layout>, Field) {
        let id = self.instance.ty(self.ty(usize::from(k)));
        let layout = self.layout(id);
        let f = layout.fields[0];
        (id, layout, f)
    }

    /// A struct of the module's type `ty`, and its layout.
    fn structure(&self, ty: usize) -> Result<(u64, Arc<Layout>), WasmTrap> {
        let id = self.instance.ty(ty);
        let layout = self.layout(id);
        let obj = WasmObject::alloc(self.mc, id, &layout)?;
        self.instance.made(ty, obj);
        Ok((obj, layout))
    }

    fn object<'s>(w: u64, null: WasmTrap) -> Result<&'s WasmObject<'s>, WasmTrap>
    where
        'scope: 's,
    {
        WasmObject::get(w).ok_or(null)
    }

    fn range(len: u32, at: u64, n: u64) -> Result<(u32, u32), WasmTrap> {
        let (at, n) = (Slot(at).u32(), Slot(n).u32());
        match at.checked_add(n) {
            Some(e) if e <= len => Ok((at, n)),
            _ => Err(WasmTrap::OutOfBoundsArray),
        }
    }

    fn unpack(f: Field, s: u64, signed: bool) -> u64 {
        let (bits, mask) = match f.storage {
            WasmStorageType::I8 => (u8::BITS, BYTE_MASK),
            WasmStorageType::I16 => (u16::BITS, SHORT_MASK),
            WasmStorageType::Val(_) => return s,
        };
        let s = s & mask;
        if signed && s >> (bits - 1) != 0 { (s | !mask) & u64::from(u32::MAX) } else { s }
    }

    /// Bytes `at..at + n * size` of data segment `seg`.
    fn data(&self, seg: u16, at: u32, n: u32, size: usize) -> Result<&'scope [u8], WasmTrap> {
        let start = at as usize;
        let end = (n as usize).checked_mul(size).and_then(|n| n.checked_add(start)).ok_or(WasmTrap::OutOfBoundsMemory)?;
        self.instance.data(usize::from(seg)).get(start..end).ok_or(WasmTrap::OutOfBoundsMemory)
    }

    /// Items `at..at + n` of element segment `seg`.
    fn elems(&self, seg: u16, at: u32, n: u32) -> Result<&'scope [WordSlot<'scope>], WasmTrap> {
        let end = at.checked_add(n).ok_or(WasmTrap::OutOfBoundsTable)?;
        self.instance.elem(usize::from(seg)).get(at as usize..end as usize).ok_or(WasmTrap::OutOfBoundsTable)
    }

    /// Fills elements `at..` of `o` from a segment.
    fn init(&self, o: &WasmObject<'scope>, f: Field, at: u32, items: &Segment<'scope>) {
        match items {
            Segment::Data(bytes) => {
                let to = o.bytes(f, at, u32::try_from(bytes.len() / f.bytes()).unwrap_or(0));
                // SAFETY: that many elements were looked for, and no segment is in the heap.
                unsafe { core::ptr::copy_nonoverlapping(bytes.as_ptr(), to, bytes.len()) };
            }
            Segment::Elements(items) => {
                for (i, item) in (at..).zip(*items) {
                    o.write(self.mc, f, i, (item.get(), 0));
                }
            }
        }
    }

    /// Whether `v` is what the cast at `pc` asks for.
    pub fn cast(&self, v: u64, w: Insn) -> Result<bool, WasmTrap> {
        let to = match self.code.constants.get(usize::from(w.b())) {
            Some(&(Constant::RefType(to) | Constant::Cast { to, .. })) => to,
            _ => return Err(WasmTrap::Unsupported),
        };
        Ok(super::WasmStore::is_a(&self.types.0.borrow(), self.instance, v, to))
    }

    /// Runs the GC instruction at `pc` (see `j8bytecode::Op` for its fields).
    #[expect(clippy::too_many_lines, reason = "one arm per GC instruction")]
    pub fn run(&mut self, op: Op, pc: usize, w: Insn) -> Result<(), WasmTrap> {
        let mc = self.mc;
        let (d, a, b) = (usize::from(w.d()), usize::from(w.a()), usize::from(w.b()));
        match op {
            Op::StructNew => {
                let (obj, layout) = self.structure(self.ty(d))?;
                if let Some(o) = WasmObject::get(obj) {
                    let mut r = b;
                    for &f in &layout.fields {
                        o.write(mc, f, 0, self.get(r, f));
                        r += Self::width(f);
                    }
                }
                self.set_word(b, obj);
            }
            Op::StructNewDefault => {
                let (obj, _) = self.structure(self.ty(w.imm32() as usize))?;
                self.set_word(d, obj);
            }
            Op::StructGet | Op::StructGetS | Op::StructGetU => {
                let f = self.field(b)?;
                let (s, v) = Self::object(self.word(a), WasmTrap::NullStructure)?.read(f, 0);
                self.set(d, f, (Self::unpack(f, s, op == Op::StructGetS), v));
            }
            Op::StructSet => {
                let f = self.field(b)?;
                Self::object(self.word(a), WasmTrap::NullStructure)?.write(mc, f, 0, self.get(d, f));
            }
            Op::ArrayNew => {
                let (id, layout, f) = self.array(w.d());
                let v = self.get(b, f);
                let n = Slot(self.word(b + Self::width(f))).u32();
                self.work += n as usize;
                let obj = WasmObject::alloc_array(mc, id, n, &layout)?;
                if let Some(o) = WasmObject::get(obj)
                    && v != (0, 0)
                {
                    for i in 0..n {
                        o.write(mc, f, i, v);
                    }
                }
                self.set_word(b, obj);
            }
            Op::ArrayNewDefault => {
                let (id, layout, _) = self.array(w.b());
                let n = Slot(self.word(a)).u32();
                self.work += n as usize;
                let obj = WasmObject::alloc_array(mc, id, n, &layout)?;
                self.set_word(d, obj);
            }
            Op::ArrayNewFixed => {
                let (id, layout, f) = self.array(w.d());
                let n = u32::from(w.a());
                self.work += n as usize;
                let obj = WasmObject::alloc_array(mc, id, n, &layout)?;
                if let Some(o) = WasmObject::get(obj) {
                    for i in 0..n {
                        o.write(mc, f, i, self.get(b + i as usize * Self::width(f), f));
                    }
                }
                self.set_word(b, obj);
            }
            Op::ArrayNewData | Op::ArrayNewElem => {
                let (id, layout, f) = self.array(w.d());
                let (s, n) = (Slot(self.word(b)).u32(), Slot(self.word(b + 1)).u32());
                let items = if op == Op::ArrayNewData { Segment::Data(self.data(w.a(), s, n, f.bytes())?) } else { Segment::Elements(self.elems(w.a(), s, n)?) };
                self.work += n as usize;
                let obj = WasmObject::alloc_array(mc, id, n, &layout)?;
                if let Some(o) = WasmObject::get(obj) {
                    self.init(o, f, 0, &items);
                }
                self.set_word(b, obj);
            }
            Op::ArrayOf => {}
            Op::ArrayGet | Op::ArrayGetS | Op::ArrayGetU | Op::ArraySet => {
                let Some(of) = pc.checked_sub(1).and_then(|pc| self.code.insns.get(pc)).filter(|w| w.op() == Some(Op::ArrayOf)) else { return Err(WasmTrap::Unsupported) };
                let f = self.field(of.imm32() as usize)?;
                let o = Self::object(self.word(a), WasmTrap::NullArray)?;
                let i = Self::range(o.len, self.word(b), 1)?.0;
                if op == Op::ArraySet {
                    o.write(mc, f, i, self.get(d, f));
                } else {
                    let (s, v) = o.read(f, i);
                    self.set(d, f, (Self::unpack(f, s, op == Op::ArrayGetS), v));
                }
            }
            Op::ArrayLen => {
                let o = Self::object(self.word(a), WasmTrap::NullArray)?;
                self.set_word(d, u64::from(o.len));
            }
            Op::ArrayFill => {
                let o = Self::object(self.word(b), WasmTrap::NullArray)?;
                let f = self.layout(o.head()).fields[0];
                let v = self.get(b + 2, f);
                let (at, n) = Self::range(o.len, self.word(b + 1), self.word(b + 2 + Self::width(f)))?;
                self.work += n as usize;
                for i in at..at + n {
                    o.write(mc, f, i, v);
                }
            }
            Op::ArrayCopy => {
                let dst = Self::object(self.word(b), WasmTrap::NullArray)?;
                let src = Self::object(self.word(b + 2), WasmTrap::NullArray)?;
                let n = self.word(b + 4);
                let (da, n) = Self::range(dst.len, self.word(b + 1), n)?;
                let (sa, _) = Self::range(src.len, self.word(b + 3), u64::from(n))?;
                self.work += n as usize;
                let f = self.layout(dst.head()).fields[0];
                if f.is_ref {
                    // They may be the same array: what is read must not have been written.
                    let copy = |i: u32| dst.write(mc, f, da + i, src.read(f, sa + i));
                    if da <= sa { (0..n).for_each(copy) } else { (0..n).rev().for_each(copy) }
                } else {
                    // SAFETY: both have these elements, which are of one size.
                    unsafe { core::ptr::copy(src.bytes(f, sa, n), dst.bytes(f, da, n), n as usize * f.bytes()) };
                }
            }
            Op::ArrayInitData | Op::ArrayInitElem => {
                let o = Self::object(self.word(b), WasmTrap::NullArray)?;
                let (da, s, n) = (self.word(b + 1), Slot(self.word(b + 2)).u32(), self.word(b + 3));
                let (da, n) = Self::range(o.len, da, n)?;
                let f = self.layout(o.head()).fields[0];
                let items = if op == Op::ArrayInitData { Segment::Data(self.data(w.d(), s, n, f.bytes())?) } else { Segment::Elements(self.elems(w.d(), s, n)?) };
                self.work += n as usize;
                self.init(o, f, da, &items);
            }
            Op::RefFunc => self.set_word(d, self.instance.funcs[w.imm32() as usize].get().map_or(0, Ptr::of)),
            Op::RefTest | Op::RefTestNull | Op::RefCast | Op::RefCastNull => {
                let v = self.word(a);
                let ok = self.cast(v, w)?;
                if matches!(op, Op::RefTest | Op::RefTestNull) {
                    self.set_word(d, u64::from(ok));
                } else if ok {
                    self.set_word(d, v);
                } else {
                    return Err(WasmTrap::CastFailure);
                }
            }
            Op::AnyConvertExtern | Op::ExternConvertAny => {
                let v = self.word(a);
                self.set_word(d, v);
            }
            Op::RefI31 => {
                let v = Slot(self.word(a)).u32().cast_signed();
                self.set_word(d, u64::from(Word::I31(v)));
            }
            Op::I31GetS | Op::I31GetU => {
                let Word::I31(v) = Word::decode(self.word(a), Hierarchy::Any) else { return Err(WasmTrap::NullI31) };
                let v = if op == Op::I31GetS { u64::from(v.cast_unsigned()) } else { u64::from(v.cast_unsigned()) & I31_MASK };
                self.set_word(d, v);
            }
            _ => return Err(WasmTrap::Unsupported),
        }
        Ok(())
    }
}

/// What an array is filled with.
enum Segment<'scope> {
    Data(&'scope [u8]),
    Elements(&'scope [WordSlot<'scope>]),
}
