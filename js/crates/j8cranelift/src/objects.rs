//! WebAssembly's structs, arrays and references to functions as Cranelift's instructions.
//!
//! Where a [`WasmObject`] has what is the same for all of a type, so that a load or store does it. What is rare, and all that allocates more than one small struct,
//! goes to the executor.

use std::ops::Range;

use cranelift_codegen::ir::condcodes::IntCC;
use cranelift_codegen::ir::types::{I8, I16, I32, I64, I64X2};
use cranelift_codegen::ir::{Block, InstBuilder, MemFlagsData, Type, Value};
use j8bytecode::{Constant, Insn, Op, WasmCompositeType, WasmHeapType, WasmRefType, WasmStorageType, WasmValType};
use j8executor::{WasmCtx, WasmField, WasmFunc, WasmMake, WasmObject, WasmSupertypes, WasmTableLayout, WasmTypeOf};
use j8framework::Layout;
use j8framework::paragc::WORD_PAYLOAD;

use crate::translate::Translator;

const NULL_REFERENCE: u64 = 9;
const NULL_STRUCTURE: u64 = 11;
const NULL_ARRAY: u64 = 12;
const NULL_I31: u64 = 13;
const CAST_FAILURE: u64 = 14;
const OUT_OF_BOUNDS_ARRAY: u64 = 15;

/// An i31 is this and its 31 bits.
const I31_TAG: u64 = 1 << 62;
const I31_MASK: u64 = (1 << 31) - 1;
/// What a reference to one of our objects has in its upper 16 bits.
const OBJECT_TAG: i64 = 0xfffe;

impl Translator<'_> {
    /// Translates instruction `pc` if it is one on objects. None if the function cannot be translated.
    pub fn object(&mut self, pc: usize, op: Op, w: Insn) -> Option<bool> {
        let (d, a, b) = (usize::from(w.d()), usize::from(w.a()), usize::from(w.b()));
        match op {
            Op::ArrayOf => {}
            Op::AnyConvertExtern | Op::ExternConvertAny => {
                let v = self.get(a)?;
                self.put(d, v)?;
            }
            Op::RefI31 => {
                let v = self.get(a)?;
                let v = self.b.ins().band_imm_s(v, I31_MASK.cast_signed());
                let v = self.b.ins().bor_imm_s(v, I31_TAG.cast_signed());
                self.put(d, v)?;
            }
            Op::I31GetS | Op::I31GetU => {
                let v = self.get(a)?;
                self.not_null(v, NULL_I31);
                let v = self.b.ins().ireduce(I32, v);
                let v = self.b.ins().ishl_imm_u(v, 1);
                let v = if op == Op::I31GetS { self.b.ins().sshr_imm_u(v, 1) } else { self.b.ins().ushr_imm_u(v, 1) };
                self.write(d, v)?;
            }
            Op::StructGet | Op::StructGetS | Op::StructGetU | Op::StructSet => {
                let f = self.field(b)?;
                let set = op == Op::StructSet;
                if f.is_ref && !Layout::PLAIN_WRITES {
                    return self.ask(pc, if set { [a..a + 1, d..d + 1] } else { [a..a + 1, 0..0] }, if set { 0..0 } else { d..d + 1 });
                }
                let object = self.get(a)?;
                self.not_null(object, NULL_STRUCTURE);
                let at = self.place(object);
                let behind = WasmObject::TAIL + i32::try_from(f.index).ok()?.checked_mul(WasmObject::STRIDE)?;
                self.move_field(f, at, behind, WasmObject::STRIDE, d, set.then_some(true), op == Op::StructGetS)?;
            }
            Op::ArrayGet | Op::ArrayGetS | Op::ArrayGetU | Op::ArraySet => {
                let of = self.f.code.insns.get(pc.checked_sub(1)?).filter(|w| w.op() == Some(Op::ArrayOf))?;
                let f = self.field(usize::try_from(of.imm32()).ok()?)?;
                let set = op == Op::ArraySet;
                if f.is_ref && !Layout::PLAIN_WRITES {
                    let ranges = [a..a + 1, b..b + 1, if set { d..d + 1 } else { 0..0 }];
                    return self.ask(pc, ranges, if set { 0..0 } else { d..d + 1 });
                }
                let object = self.get(a)?;
                self.not_null(object, NULL_ARRAY);
                let at = self.place(object);
                let i = self.read(b, I32)?;
                let len = self.b.ins().load(I32, MemFlagsData::trusted(), at, WasmObject::LEN);
                let out = self.b.ins().icmp(IntCC::UnsignedGreaterThanOrEqual, i, len);
                self.trap_if(out, OUT_OF_BOUNDS_ARRAY);
                let size = if f.is_ref { i64::from(WasmObject::STRIDE) } else { i64::try_from(f.bytes()).ok()? };
                let i = self.b.ins().uextend(I64, i);
                let i = self.b.ins().ishl_imm_u(i, i64::from(size.trailing_zeros()));
                let at = self.b.ins().iadd(at, i);
                self.move_field(f, at, WasmObject::TAIL, 8, d, set.then_some(false), op == Op::ArrayGetS)?;
            }
            Op::ArrayLen => {
                let object = self.get(a)?;
                self.not_null(object, NULL_ARRAY);
                let at = self.place(object);
                let len = self.b.ins().load(I32, MemFlagsData::trusted(), at, WasmObject::LEN);
                self.write(d, len)?;
            }
            Op::StructNew | Op::StructNewDefault => {
                let (k, to) = if op == Op::StructNew { (d, b) } else { (usize::try_from(w.imm32()).ok()?, d) };
                let ty = self.type_index(k)?;
                self.structure(pc, ty, to, op == Op::StructNew)?;
            }
            Op::ArrayNew => {
                let width = self.width(d)?;
                return self.ask(pc, [b..b + width + 1], b..b + 1);
            }
            Op::ArrayNewDefault => return self.ask(pc, [a..a + 1], d..d + 1),
            Op::ArrayNewFixed => {
                let width = self.width(d)?;
                return self.ask(pc, [b..b + a * width], b..b + 1);
            }
            Op::ArrayNewData | Op::ArrayNewElem => return self.ask(pc, [b..b + 2], b..b + 1),
            // An element may be a vector.
            Op::ArrayFill => return self.ask(pc, [b..(b + 5).min(self.count()?)], 0..0),
            Op::ArrayCopy => return self.ask(pc, [b..b + 5], 0..0),
            Op::ArrayInitData | Op::ArrayInitElem => return self.ask(pc, [b..b + 4], 0..0),
            Op::RefFunc => return self.ask(pc, [0..0], d..d + 1),
            Op::RefTest | Op::RefTestNull => {
                let v = self.get(a)?;
                let (yes, no, on) = (self.b.create_block(), self.b.create_block(), self.b.create_block());
                self.b.append_block_param(on, I64);
                self.to_cast(pc, v, self.target_type(b)?, yes, no)?;
                for (block, answer) in [(yes, 1), (no, 0)] {
                    self.b.switch_to_block(block);
                    let answer = self.b.ins().iconst(I64, answer);
                    self.b.ins().jump(on, &[answer.into()]);
                }
                self.b.switch_to_block(on);
                let answer = self.b.block_params(on)[0];
                self.put(d, answer)?;
            }
            Op::RefCast | Op::RefCastNull => {
                let v = self.get(a)?;
                let (yes, no) = (self.b.create_block(), self.trap_block(CAST_FAILURE));
                self.to_cast(pc, v, self.target_type(b)?, yes, no)?;
                self.b.switch_to_block(yes);
                self.b.seal_block(yes);
                self.put(d, v)?;
            }
            _ => return None,
        }
        Some(true)
    }

    /// Goes to `yes` if `v` is a `to` and to `no` if not. The instruction that asks is `pc`.
    pub fn to_cast(&mut self, pc: usize, v: Value, to: WasmRefType, yes: Block, no: Block) -> Option<()> {
        let null = if to.nullable { yes } else { no };
        if to.heap == WasmHeapType::None {
            self.b.ins().brif(v, no, &[], null, &[]);
            return Some(());
        }
        let is = |f: &WasmTypeOf| !matches!(f.sub.composite, WasmCompositeType::Func(_)) && f.depth < WasmSupertypes::DEPTHS;
        let types = self.f.types;
        let known = match to.heap {
            WasmHeapType::Concrete(i) => usize::try_from(i).ok().and_then(|i| Some((i, types.get(i).filter(|f| is(f))?))),
            _ => None,
        };
        let some = self.b.create_block();
        self.b.ins().brif(v, some, &[], null, &[]);
        self.b.switch_to_block(some);
        self.b.seal_block(some);
        let Some((i, ty)) = known else {
            let (pc, code) = (self.constant(pc as u64), self.constant(self.f.this));
            let answer = self.call(self.f.cast, &[self.ctx, pc, v, code]);
            self.b.ins().brif(answer, yes, &[], no, &[]);
            return Some(());
        };
        let tag = self.b.ins().ushr_imm_u(v, 48);
        let other = self.b.ins().icmp_imm_s(IntCC::NotEqual, tag, OBJECT_TAG);
        self.leave_if(other, no, &[]);
        let at = self.place(v);
        let head = self.b.ins().load(I32, MemFlagsData::trusted(), at, WasmObject::HEAD);
        let make = self.make(i)?;
        let want = self.b.ins().load(I32, MemFlagsData::trusted(), make, WasmMake::HEAD);
        let same = self.b.ins().icmp(IntCC::Equal, head, want);
        if ty.sub.is_final {
            self.b.ins().brif(same, yes, &[], no, &[]);
            return Some(());
        }
        self.leave_if(same, yes, &[]);
        // Objects know all types that they are below, the outermost first.
        let id = self.b.ins().band_imm_s(head, i64::from(WasmObject::TYPE));
        let id = self.b.ins().uextend(I64, id);
        let row = i64::try_from(size_of::<[u32; WasmSupertypes::DEPTHS]>()).ok()?;
        let id = self.b.ins().imul_imm_s(id, row);
        let supers = self.context(WasmCtx::SUPERS);
        let row = self.b.ins().iadd(supers, id);
        let above = self.b.ins().load(I32, MemFlagsData::trusted(), row, i32::try_from(ty.depth * size_of::<u32>()).ok()?);
        let want = self.b.ins().load(I32, MemFlagsData::trusted(), make, WasmMake::ID);
        let below = self.b.ins().icmp(IntCC::Equal, above, want);
        self.b.ins().brif(below, yes, &[], no, &[]);
        Some(())
    }

    /// What constant `k` casts to.
    pub fn target_type(&self, k: usize) -> Option<WasmRefType> {
        match self.f.code.constants.get(k) {
            Some(&(Constant::RefType(to) | Constant::Cast { to, .. })) => Some(to),
            _ => None,
        }
    }

    /// Calls the function that `callee` is, with the argument words in registers `from..to`: straight into its machine code when it belongs to the instance that runs
    /// and has some.
    pub fn call_reference(&mut self, callee: Value, from: usize, to: usize) -> Option<Value> {
        self.not_null(callee, NULL_REFERENCE);
        let (slow, join) = (self.b.create_block(), self.b.create_block());
        self.b.set_cold_block(slow);
        self.b.append_block_param(join, I64);
        if Layout::PLAIN_WRITES {
            let at = self.place(callee);
            let status = self.enter_function(at, slow, from, to)?;
            self.b.ins().jump(join, &[status.into()]);
        } else {
            self.b.ins().jump(slow, &[]);
        }
        self.b.switch_to_block(slow);
        self.spill(from..to)?;
        let (none, args) = (self.constant(0), self.file(from)?);
        let status = self.call(self.f.call_ref, &[self.ctx, none, callee, args]);
        self.b.ins().jump(join, &[status.into()]);
        self.b.switch_to_block(join);
        Some(self.b.block_params(join)[0])
    }

    /// Calls element `index` of a table, a function of type `ty` of the module: as [`Self::call_reference`] if it is of just this type. The executor sees to all
    /// that is wrong with the element.
    pub fn call_element(&mut self, table: u32, ty: u32, index: Value, from: usize, to: usize) -> Option<Value> {
        let (slow, join) = (self.b.create_block(), self.b.create_block());
        self.b.set_cold_block(slow);
        self.b.append_block_param(join, I64);
        if Layout::PLAIN_WRITES {
            let flags = MemFlagsData::trusted();
            let ours = self.context(WasmCtx::INSTANCE);
            let tables = self.b.ins().load(I64, flags, ours, WasmTableLayout::TABLES);
            let table = self.b.ins().load(I64, flags, tables, i32::try_from(table).ok()?.checked_mul(8)?);
            let table = self.place(table);
            let cells = self.b.ins().load(I64, flags, table, WasmTableLayout::CELLS);
            let none = self.b.ins().icmp_imm_s(IntCC::Equal, cells, 0);
            self.leave_if(none, slow, &[]);
            let cells = self.place(cells);
            let count = self.b.ins().load(I64, flags, cells, WasmTableLayout::COUNT);
            let outside = self.b.ins().icmp(IntCC::UnsignedGreaterThanOrEqual, index, count);
            self.leave_if(outside, slow, &[]);
            let first = self.b.ins().load(I64, flags, cells, WasmTableLayout::FIRST);
            let behind = self.b.ins().ishl_imm_u(index, 3);
            let cell = self.b.ins().iadd(first, behind);
            let callee = self.b.ins().load(I64, flags, cell, 0);
            let none = self.b.ins().icmp_imm_s(IntCC::Equal, callee, 0);
            self.leave_if(none, slow, &[]);
            let at = self.place(callee);
            let theirs = self.b.ins().load(I32, flags, at, WasmFunc::CANON);
            let make = self.make(usize::try_from(ty).ok()?)?;
            let want = self.b.ins().load(I32, flags, make, WasmMake::ID);
            let other = self.b.ins().icmp(IntCC::NotEqual, theirs, want);
            self.leave_if(other, slow, &[]);
            let status = self.enter_function(at, slow, from, to)?;
            self.b.ins().jump(join, &[status.into()]);
        } else {
            self.b.ins().jump(slow, &[]);
        }
        self.b.switch_to_block(slow);
        self.spill(from..to)?;
        let (what, args) = (self.constant((u64::from(table) << 32) | u64::from(ty)), self.file(from)?);
        let status = self.call(self.f.indirect, &[self.ctx, what, index, args]);
        self.b.ins().jump(join, &[status.into()]);
        self.b.switch_to_block(join);
        Some(self.b.block_params(join)[0])
    }

    /// Calls the function at `at`, or goes to `slow` if that is not of the instance that runs, or has no machine code yet.
    fn enter_function(&mut self, at: Value, slow: Block, from: usize, to: usize) -> Option<Value> {
        let theirs = self.b.ins().load(I64, MemFlagsData::trusted(), at, WasmFunc::INSTANCE);
        let theirs = self.place(theirs);
        let ours = self.context(WasmCtx::INSTANCE);
        let other = self.b.ins().icmp(IntCC::NotEqual, theirs, ours);
        self.leave_if(other, slow, &[]);
        let index = self.b.ins().uload32(MemFlagsData::trusted(), at, WasmFunc::INDEX);
        let index = self.b.ins().ishl_imm_u(index, 3);
        // Imported functions are of no instance, or of another one.
        let entries = self.constant(self.f.entries.wrapping_sub(u64::from(self.f.imports) * 8));
        let cell = self.b.ins().iadd(entries, index);
        self.enter(cell, slow, from, to)
    }

    // ---- parts ----

    /// Has the executor run instruction `pc`, one on objects, which reads the registers `uses` and writes `defs`.
    fn ask<const N: usize>(&mut self, pc: usize, uses: [Range<usize>; N], defs: Range<usize>) -> Option<bool> {
        for r in uses {
            self.spill(r)?;
        }
        let (pc, regs, code) = (self.constant(pc as u64), self.file(0)?, self.constant(self.f.this));
        let status = self.call(self.f.object, &[self.ctx, pc, regs, code]);
        self.check(status);
        self.unspill(defs)?;
        Some(true)
    }

    fn count(&self) -> Option<usize> {
        usize::try_from(self.f.registers).ok()
    }

    fn type_index(&self, k: usize) -> Option<usize> {
        match self.f.code.constants.get(k)? {
            Constant::Type(t) => usize::try_from(*t).ok(),
            _ => None,
        }
    }

    /// The registers of an element of the array type that constant `k` is.
    fn width(&self, k: usize) -> Option<usize> {
        match self.f.types.get(self.type_index(k)?)?.sub.composite {
            WasmCompositeType::Array(f) => usize::try_from(f.storage.words()).ok(),
            _ => None,
        }
    }

    fn field(&self, k: usize) -> Option<WasmField> {
        match self.f.code.constants.get(k)? {
            &Constant::Field { word, storage } => Some(WasmField::new(word, storage)),
            _ => None,
        }
    }

    /// Traps if `v` is null, unless it is known not to be.
    fn not_null(&mut self, v: Value, code: u64) {
        if self.some.insert(v) {
            let null = self.b.ins().icmp_imm_s(IntCC::Equal, v, 0);
            self.trap_if(null, code);
        }
    }

    /// The address that a reference has.
    fn place(&mut self, v: Value) -> Value {
        self.b.ins().band_imm_s(v, WORD_PAYLOAD.cast_signed())
    }

    /// The address of what there is on type `ty` of the module.
    fn make(&mut self, ty: usize) -> Option<Value> {
        let types = self.context(WasmCtx::TYPES);
        Some(self.b.ins().iadd_imm_s(types, i64::try_from(ty).ok()?.checked_mul(i64::from(WasmMake::SIZE))?))
    }

    /// Reads a field or element, `behind` bytes from `at`, into register `d`, or writes it from there; `set` then says whether it is a struct's, where it has a word
    /// of its own. The second half of a vector is `next` bytes from the first.
    #[expect(clippy::too_many_arguments, reason = "it is the same for structs and arrays")]
    fn move_field(&mut self, f: WasmField, at: Value, behind: i32, next: i32, d: usize, set: Option<bool>, signed: bool) -> Option<()> {
        let flags = MemFlagsData::trusted();
        let t: Type = match f.storage {
            WasmStorageType::I8 => I8,
            WasmStorageType::I16 => I16,
            WasmStorageType::Val(WasmValType::I32 | WasmValType::F32) => I32,
            WasmStorageType::Val(WasmValType::V128) => {
                for (r, behind) in [(d, behind), (d + 1, behind + next)] {
                    if set.is_some() {
                        let v = self.get(r)?;
                        self.b.ins().store(flags, v, at, behind);
                    } else {
                        let v = self.b.ins().load(I64, flags, at, behind);
                        self.put(r, v)?;
                    }
                }
                return Some(());
            }
            WasmStorageType::Val(_) => I64,
        };
        if set.is_some() {
            // What else is in the word is zero, or is never looked at.
            let v = self.get(d)?;
            let v = if t == I64 { v } else { self.b.ins().ireduce(t, v) };
            self.b.ins().store(flags, v, at, behind);
            return Some(());
        }
        let v = self.b.ins().load(t, flags, at, behind);
        let v = if signed && t != I64 && t != I32 { self.b.ins().sextend(I32, v) } else { v };
        self.write(d, v)
    }

    /// Makes a struct of type `ty` in register `to`, whose fields are in the registers from there on or zero.
    fn structure(&mut self, pc: usize, ty: usize, to: usize, given: bool) -> Option<()> {
        let WasmCompositeType::Struct(fields) = &self.f.types.get(ty)?.sub.composite else { return None };
        let words = usize::try_from(fields.iter().map(|f| f.storage.words()).sum::<u32>()).ok()?;
        let uses = to..to + if given { words } else { 0 };
        // Larger ones have more in them.
        if !Layout::PLAIN_WRITES || words >= 32 {
            self.ask(pc, [uses], to..to + 1)?;
            return Some(());
        }
        let flags = MemFlagsData::trusted();
        let (slow, join) = (self.b.create_block(), self.b.create_block());
        self.b.set_cold_block(slow);
        self.b.append_block_param(join, I64);
        let make = self.make(ty)?;
        let first = self.b.ins().load(I64, flags, make, WasmMake::BEFORE);
        let second = self.b.ins().load(I64, flags, make, WasmMake::BEFORE + 8);
        let none = self.b.ins().icmp_imm_s(IntCC::Equal, second, 0);
        self.leave_if(none, slow, &[]);
        let header = i32::try_from(Layout::ROOM_HEADER).ok()?;
        let tail = header + WasmObject::TAIL;
        let bytes = i64::from(tail) + i64::try_from(words * 8).ok()?;
        let room = self.context(WasmCtx::ROOM);
        let start = self.b.ins().load(I64, flags, room, i32::try_from(Layout::ROOM_CURSOR).ok()?);
        let limit = self.b.ins().load(I64, flags, room, i32::try_from(Layout::ROOM_LIMIT).ok()?);
        let left = self.b.ins().isub(limit, start);
        let full = self.b.ins().icmp_imm_s(IntCC::UnsignedLessThan, left, bytes);
        self.leave_if(full, slow, &[]);
        let end = self.b.ins().iadd_imm_s(start, bytes);
        self.b.ins().store(flags, end, room, i32::try_from(Layout::ROOM_CURSOR).ok()?);
        self.b.ins().store(flags, first, start, 0);
        self.b.ins().store(flags, second, start, 8);
        let zero = self.constant(0);
        let head = self.b.ins().load(I64, flags, make, WasmMake::HEAD);
        self.b.ins().store(flags, head, start, header + WasmObject::HEAD);
        self.b.ins().store(flags, zero, start, header + 8);
        let mut i = 0;
        while i < words {
            let at = tail + i32::try_from(i * 8).ok()?;
            if given {
                let v = self.get(to + i)?;
                self.b.ins().store(flags, v, start, at);
                i += 1;
            } else if i + 1 < words {
                let v = self.b.ins().splat(I64X2, zero);
                self.b.ins().store(flags, v, start, at);
                i += 2;
            } else {
                self.b.ins().store(flags, zero, start, at);
                i += 1;
            }
        }
        // The collector finds objects by these.
        let block = i64::try_from(Layout::ROOM_BLOCK).ok()?;
        let base = self.b.ins().band_imm_s(start, -block);
        let bit = self.b.ins().ushr_imm_u(start, 3);
        let one = self.b.ins().iconst(I64, 1);
        let bit = self.b.ins().ishl(one, bit);
        let place = self.b.ins().band_imm_s(start, block - 1);
        let place = self.b.ins().ushr_imm_u(place, 9);
        let place = self.b.ins().ishl_imm_u(place, 3);
        let place = self.b.ins().iadd(base, place);
        let starts = i32::try_from(Layout::ROOM_STARTS).ok()?;
        let before = self.b.ins().load(I64, flags, place, starts);
        let after = self.b.ins().bor(before, bit);
        self.b.ins().store(flags, after, place, starts);
        let object = self.b.ins().iadd_imm_s(start, i64::from(header));
        let object = self.b.ins().bor_imm_s(object, OBJECT_TAG << 48);
        self.b.ins().jump(join, &[object.into()]);
        self.b.switch_to_block(slow);
        self.ask(pc, [uses], to..to + 1)?;
        let object = self.get(to)?;
        self.b.ins().jump(join, &[object.into()]);
        self.b.switch_to_block(join);
        let object = self.b.block_params(join)[0];
        self.some.insert(object);
        self.put(to, object)
    }
}
