use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::sync::Arc;
use alloc::vec::Vec;

use j8bytecode::{WasmCompositeType, WasmFieldType, WasmFuncType, WasmHeapType, WasmModule, WasmRefType, WasmStorageType, WasmSubType, WasmValType};

use super::gc::WasmObject;

const REC: u32 = 1 << 31;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hierarchy {
    Func,
    Extern,
    Any,
    Exn,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Field {
    pub is_ref: bool,
    pub index: u32,
    pub storage: WasmStorageType,
}

impl Field {
    /// The one that `index` words come before.
    pub fn new(index: u32, storage: WasmStorageType) -> Self {
        Self { is_ref: matches!(storage, WasmStorageType::Val(WasmValType::Ref(_))), index, storage }
    }

    pub fn is_vector(self) -> bool {
        self.storage == WasmStorageType::Val(WasmValType::V128)
    }

    pub fn bytes(self) -> usize {
        match self.storage {
            WasmStorageType::I8 => 1,
            WasmStorageType::I16 => 2,
            WasmStorageType::Val(WasmValType::I32 | WasmValType::F32) => 4,
            WasmStorageType::Val(WasmValType::V128) => 16,
            WasmStorageType::Val(_) => 8,
        }
    }
}

/// Where the fields of a struct are: each has a word, a vector two, in the order of the type. So the fields of a type are at the same places in all of its subtypes.
/// The elements of an array, which has one field here, take only as many bytes as they need.
#[derive(Clone, Debug, Default)]
pub struct Layout {
    pub fields: Box<[Field]>,
    pub array: bool,
    pub words: u32,
    /// Which words are references, a bit for each; if there are too many, how many words there are and [`WasmObject::LONG`], and `maps` has the bits.
    pub map: u32,
    pub maps: Box<[u32]>,
}

impl Layout {
    pub fn new<'a>(storages: impl IntoIterator<Item = &'a WasmStorageType>, array: bool) -> Self {
        let mut words = 0;
        let fields: Box<[Field]> = storages
            .into_iter()
            .map(|&storage| {
                let f = Field::new(words, storage);
                words += storage.words();
                f
            })
            .collect();
        let mut maps = alloc::vec![0u32; words.div_ceil(u32::BITS) as usize];
        for f in fields.iter().filter(|f| f.is_ref) {
            maps[(f.index / u32::BITS) as usize] |= 1 << (f.index % u32::BITS);
        }
        // The highest bit says that they are elsewhere.
        let short = words < u32::BITS;
        let map = if short { maps.first().copied().unwrap_or(0) } else { words | WasmObject::LONG };
        Self { fields, array, words, map, maps: if short { Box::default() } else { maps.into() } }
    }
}

pub struct TypeInfo {
    pub sub: WasmSubType,
    /// How many types it is below.
    pub depth: usize,
    pub layout: Arc<Layout>,
}

pub struct Types {
    /// The first is of no type.
    list: Vec<TypeInfo>,
    /// For each of `list`, its first [`Self::DEPTHS`] supertypes, from the outermost on to itself: machine code looks for a type at that type's own depth.
    pub supers: Vec<[u32; Self::DEPTHS]>,
    groups: BTreeMap<Box<[WasmSubType]>, u32>,
}

impl Default for Types {
    fn default() -> Self {
        let sub = WasmSubType { is_final: true, supertype: None, composite: WasmCompositeType::Struct(Box::default()) };
        Self { list: alloc::vec![TypeInfo { sub, depth: 0, layout: Arc::default() }], supers: alloc::vec![[u32::MAX; Self::DEPTHS]], groups: BTreeMap::new() }
    }
}

impl Types {
    pub const DEPTHS: usize = 8;

    pub fn get(&self, id: u32) -> &TypeInfo {
        &self.list[id as usize]
    }

    pub fn canonicalize(&mut self, module: &WasmModule) -> Vec<u32> {
        let mut ids: Vec<u32> = Vec::with_capacity(module.types.len());
        let mut start = 0u32;
        for &n in &module.groups {
            let end = start + n;
            let key: Box<[WasmSubType]> = module.types[start as usize..end as usize].iter().map(|t| t.map(&|i| if (start..end).contains(&i) { REC | (i - start) } else { ids[i as usize] })).collect();
            let base = self.group(key);
            ids.extend(base..base + n);
            start = end;
        }
        ids
    }

    pub fn char_array(&mut self) -> u32 {
        let field = WasmFieldType { storage: WasmStorageType::I16, mutable: true };
        self.group(Box::new([WasmSubType { is_final: true, supertype: None, composite: WasmCompositeType::Array(field) }]))
    }

    pub fn func(&mut self, ty: &WasmFuncType) -> u32 {
        self.group(Box::new([WasmSubType { is_final: true, supertype: None, composite: WasmCompositeType::Func(ty.clone()) }]))
    }

    fn group(&mut self, key: Box<[WasmSubType]>) -> u32 {
        if let Some(&base) = self.groups.get(&key) {
            return base;
        }
        let base = u32::try_from(self.list.len()).unwrap_or(u32::MAX);
        for t in &key {
            let sub = t.map(&|i| if i & REC == 0 { i } else { base + (i & !REC) });
            let layout = match &sub.composite {
                WasmCompositeType::Struct(fs) => Layout::new(fs.iter().map(|f: &WasmFieldType| &f.storage), false),
                WasmCompositeType::Array(f) => Layout::new([&f.storage], true),
                WasmCompositeType::Func(_) => Layout::default(),
            };
            let (depth, mut supers) = sub.supertype.map_or((0, [u32::MAX; Self::DEPTHS]), |s| (self.get(s).depth + 1, self.supers[s as usize]));
            if let Some(own) = supers.get_mut(depth) {
                *own = u32::try_from(self.list.len()).unwrap_or(u32::MAX);
            }
            self.supers.push(supers);
            self.list.push(TypeInfo { sub, depth, layout: Arc::new(layout) });
        }
        self.groups.insert(key, base);
        base
    }

    pub fn sub(&self, a: u32, b: u32) -> bool {
        let mut t = Some(a);
        while let Some(x) = t {
            if x == b {
                return true;
            }
            t = self.get(x).sub.supertype;
        }
        false
    }

    pub fn hierarchy(&self, h: WasmHeapType) -> Hierarchy {
        match h {
            WasmHeapType::Func | WasmHeapType::NoFunc => Hierarchy::Func,
            WasmHeapType::Extern | WasmHeapType::NoExtern => Hierarchy::Extern,
            WasmHeapType::Exn | WasmHeapType::NoExn => Hierarchy::Exn,
            WasmHeapType::Concrete(i) if matches!(self.get(i).sub.composite, WasmCompositeType::Func(_)) => Hierarchy::Func,
            _ => Hierarchy::Any,
        }
    }

    pub fn abstract_of(&self, id: u32) -> WasmHeapType {
        match self.get(id).sub.composite {
            WasmCompositeType::Func(_) => WasmHeapType::Func,
            WasmCompositeType::Struct(_) => WasmHeapType::Struct,
            WasmCompositeType::Array(_) => WasmHeapType::Array,
        }
    }

    pub fn heap_sub(&self, a: WasmHeapType, b: WasmHeapType) -> bool {
        use WasmHeapType as H;
        match (a, b) {
            _ if a == b => true,
            (H::Concrete(x), H::Concrete(y)) => self.sub(x, y),
            (H::Concrete(x), _) => self.heap_sub(self.abstract_of(x), b),
            (H::None, _) => self.hierarchy(b) == Hierarchy::Any,
            (H::NoFunc, _) => self.hierarchy(b) == Hierarchy::Func,
            (H::NoExtern, H::Extern) | (H::NoExn, H::Exn) | (H::I31 | H::Struct | H::Array, H::Eq) | (H::I31 | H::Struct | H::Array | H::Eq, H::Any) => true,
            _ => false,
        }
    }

    pub fn ref_sub(&self, a: WasmRefType, b: WasmRefType) -> bool {
        (!a.nullable || b.nullable) && self.heap_sub(a.heap, b.heap)
    }

    pub fn val_sub(&self, a: WasmValType, b: WasmValType) -> bool {
        match (a, b) {
            (WasmValType::Ref(x), WasmValType::Ref(y)) => self.ref_sub(x, y),
            _ => a == b,
        }
    }
}
