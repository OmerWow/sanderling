//! Machine code that lasts from one run of the program to the next.
//!
//! A program that loads the same scripts each time it starts, as a browser does with those of its extensions, compiles the
//! same functions each time. Here their machine code is kept in a file, and a function gets it at its first call. That is
//! as good as compiling it again: machine code has no addresses in it and tests the types that it goes by. What it does
//! depend on is the function's bytecode, by whose digest it is found, and the program itself, for which the file is
//! marked.

use core::hash::Hasher as _;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::string::{String, ToString};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::vec::Vec;

use j8bytecode::{Code, Constant};
use j8executor::{Machine, Nature, Shelf, Site, Source};
use j8framework::ScriptText;
use rustc_hash::FxHasher;
use sha2::{Digest as _, Sha256};

use crate::Executable;
use crate::script::Merged;

type Digest = [u8; 32];

/// Where the files are, and the scripts they are for.
struct Library {
    folder: PathBuf,
    scheme: String,
    shelves: Mutex<HashMap<String, Arc<Kept>>>,
}

static LIBRARY: OnceLock<Library> = OnceLock::new();

/// Keeps the machine code of all scripts whose address begins with `scheme`, such as `extension://`, in `folder`: one file for
/// each host. For scripts that the user installed, as it tells which ones ran. Only the first call counts.
///
/// Whoever can write to the folder can have the program run any code.
pub fn keep(folder: PathBuf, scheme: &str) {
    LIBRARY.get_or_init(|| Library { folder, scheme: scheme.to_string(), shelves: Mutex::default() });
}

/// The machine code of scripts that pages load again and again while the program runs: those of a site have most of their scripts in common. The
/// second time it is kept, so that nothing is for a script that is loaded once.
#[derive(Default)]
struct Again {
    /// By a hash of the text and its length: some addresses are another one each time. Two scripts under the same would only share a
    /// shelf, on which each function is found by its bytecode.
    scripts: HashMap<(u64, usize), Loads>,
    /// How many scripts were loaded.
    clock: u64,
}

struct Loads {
    /// None until the second one.
    kept: Option<Arc<Kept>>,
    last: u64,
}

impl Again {
    /// So many scripts are remembered. Those that were not loaded for the longest time go.
    const MOST: usize = 512;
    /// And so many of them with machine code.
    const KEPT: usize = 64;
    /// All that machine code takes no more than this, once the next script with some is loaded.
    const SIZE: usize = 32 << 20;
    /// Shorter ones hardly have functions that are worth it.
    const SHORT: usize = 1000;

    fn load(&mut self, key: (u64, usize)) -> Option<Arc<Kept>> {
        self.clock += 1;
        let last = self.clock;
        if let Some(loads) = self.scripts.get_mut(&key) {
            loads.last = last;
            let kept = Arc::clone(loads.kept.get_or_insert_with(|| Arc::new(Kept::for_now())));
            self.make_room(Self::KEPT, |loads| loads.kept.is_some());
            while self.size() > Self::SIZE {
                self.make_room(0, |loads| loads.kept.as_ref().is_some_and(|kept| kept.functions().size > 0));
            }
            return Some(kept);
        }
        self.scripts.insert(key, Loads { kept: None, last });
        self.make_room(Self::MOST, |_| true);
        None
    }

    /// Of all memory with the code of these scripts. One function keeps what was made at the same time, for other scripts too.
    fn size(&self) -> usize {
        let mut memories = HashMap::new();
        for kept in self.scripts.values().filter_map(|loads| loads.kept.as_ref()) {
            memories.extend(&kept.functions().memories);
        }
        memories.values().sum()
    }

    /// Leaves `most` of those that `counts` is so for.
    fn make_room(&mut self, most: usize, counts: impl Fn(&Loads) -> bool) {
        if self.scripts.values().filter(|loads| counts(loads)).count() > most
            && let Some(oldest) = self.scripts.iter().filter(|(_, loads)| counts(loads)).min_by_key(|(_, loads)| loads.last).map(|(&key, _)| key)
        {
            self.scripts.remove(&oldest);
        }
    }
}

/// The code of the scripts that belong together with `text` from `address`, if it is to be kept.
pub fn shelf(address: &str, text: &ScriptText) -> Option<Arc<Kept>> {
    static AGAIN: OnceLock<Mutex<Again>> = OnceLock::new();
    if ["https://", "http://"].iter().any(|scheme| address.starts_with(scheme)) {
        if text.len() < Again::SHORT {
            return None;
        }
        let mut hash = FxHasher::default();
        hash.write(text.read().as_bytes());
        return AGAIN.get_or_init(Mutex::default).lock().unwrap_or_else(PoisonError::into_inner).load((hash.finish(), text.len()));
    }
    let library = LIBRARY.get()?;
    let host = address.strip_prefix(&library.scheme)?.split('/').next()?;
    // It becomes the name of a file.
    if !(1..=64).contains(&host.len()) || !host.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return None;
    }
    let mut shelves = library.shelves.lock().unwrap_or_else(PoisonError::into_inner);
    let new = || Arc::new(Kept::new(library.folder.join(host).with_extension("code")));
    Some(Arc::clone(shelves.entry(host.to_string()).or_insert_with(new)))
}

/// Writes what is new to the files. This also happens each time there was nothing to compile for a while.
pub fn save() {
    let Some(library) = LIBRARY.get() else { return };
    let shelves: Vec<_> = library.shelves.lock().unwrap_or_else(PoisonError::into_inner).values().cloned().collect();
    for shelf in shelves {
        // Without the file the next run compiles again.
        let _ = shelf.save();
    }
}

/// The machine code of the functions that belong together, by the digest of their bytecode.
pub struct Kept {
    /// None if it is only kept while the program runs.
    file: Option<PathBuf>,
    functions: Mutex<Functions>,
}

#[derive(Default)]
struct Functions {
    /// None until the file was read.
    all: Option<HashMap<Digest, Function>>,
    /// Whether there are some that the file does not have.
    new: bool,
    /// Of the code that was made while the program runs.
    size: usize,
    /// Where it is, and how much is there, if there is no file.
    memories: HashMap<usize, usize>,
}

struct Function {
    memory: Arc<Executable>,
    /// Where in `memory`.
    at: usize,
    size: usize,
    entries: Box<[u32]>,
    /// The functions merged into it: the instruction that calls, and the digest of the bytecode.
    merged: Box<[(u32, Digest)]>,
    /// How often the file was written since a run called it.
    age: u8,
}

impl Function {
    fn code(&self) -> &[u8] {
        &self.memory.bytes()[self.at..self.at + self.size]
    }
}

impl Kept {
    /// All the code of one file. One extension's takes one or two megabytes.
    const MOST: usize = 16 << 20;

    /// All that is made of one script of a page.
    const MOST_FOR_NOW: usize = 4 << 20;

    /// The file loses functions that so many writers of it did not call.
    const OLD: u8 = 8;

    fn new(file: PathBuf) -> Self {
        Self { file: Some(file), functions: Mutex::default() }
    }

    fn for_now() -> Self {
        Self { file: None, functions: Mutex::new(Functions { all: Some(HashMap::new()), ..Functions::default() }) }
    }

    fn functions(&self) -> MutexGuard<'_, Functions> {
        self.functions.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The machine code of `source`, and the instructions it can be entered at, which are at `at` in `memory`, for the next run. It has the
    /// functions `merged` in it, as the sites from number `first`.
    #[expect(clippy::too_many_arguments, reason = "the parts of a function's machine code")]
    pub(crate) fn keep(&self, source: &Source, entries: &[u32], first: usize, merged: &[Merged<'_>], memory: &Arc<Executable>, at: usize, size: usize) {
        // No function has that digest, so that nothing is merged at those before.
        let before = std::iter::repeat_n((u32::MAX, [0; 32]), first);
        let merged = before.chain(merged.iter().map(|Merged { called, .. }| (called.pc, digest(&called.source.code, called.source.nature())))).collect();
        let digest = digest(&source.code, source.nature());
        let mut functions = self.functions();
        let Functions { all: Some(all), new, size: sum, memories } = &mut *functions else { return };
        if self.file.is_none() {
            if *sum + size > Self::MOST_FOR_NOW {
                return;
            }
            *sum += size;
            memories.insert(memory.base(), memory.bytes().len());
        }
        all.insert(digest, Function { memory: Arc::clone(memory), at, size, entries: entries.into(), merged, age: 0 });
        *new = true;
    }

    fn save(&self) -> std::io::Result<()> {
        let Some(file) = &self.file else { return Ok(()) };
        let mut functions = self.functions();
        let Functions { all: Some(all), new, .. } = &mut *functions else { return Ok(()) };
        if !core::mem::take(new) {
            return Ok(());
        }
        let mut order: Vec<_> = all.iter().filter(|(_, f)| f.age < Self::OLD).collect();
        order.sort_unstable_by_key(|&(digest, f)| (f.age, *digest));
        let mut bytes = Vec::new();
        for (digest, f) in order {
            if bytes.len() + f.size > Self::MOST {
                break;
            }
            bytes.extend_from_slice(digest);
            bytes.push(f.age + 1);
            for n in [f.entries.len(), f.merged.len(), f.size] {
                bytes.extend_from_slice(&u32::try_from(n).unwrap_or(u32::MAX).to_le_bytes());
            }
            bytes.extend(f.entries.iter().flat_map(|n| n.to_le_bytes()));
            for (pc, digest) in &f.merged {
                bytes.extend_from_slice(&pc.to_le_bytes());
                bytes.extend_from_slice(digest);
            }
            bytes.extend_from_slice(f.code());
        }
        drop(functions);
        let Some(mark) = mark(&bytes) else { return Ok(()) };
        if let Some(folder) = file.parent() {
            fs::create_dir_all(folder)?;
        }
        // Another program may read the file meanwhile, or write to it.
        let part = file.with_extension(std::format!("{}.part", std::process::id()));
        fs::write(&part, [&mark[..], &bytes].concat())?;
        fs::rename(&part, file).inspect_err(|_| {
            let _ = fs::remove_file(&part);
        })
    }

    /// What the file has, if this program wrote it and it is whole.
    fn read(file: &Path) -> Option<HashMap<Digest, Function>> {
        let bytes = fs::read(file).ok()?;
        let (marked, bytes) = bytes.split_first_chunk::<32>()?;
        if mark(bytes)? != *marked {
            return None;
        }
        let mut found = Vec::new();
        let mut rest = bytes;
        while !rest.is_empty() {
            let (digest, after) = rest.split_first_chunk::<32>()?;
            let (&age, after) = after.split_first()?;
            let (entries, after) = number(after)?;
            let (merged, after) = number(after)?;
            let (size, after) = number(after)?;
            let (entries, after) = after.split_at_checked(entries.checked_mul(4)?)?;
            let (merged, after) = after.split_at_checked(merged.checked_mul(36)?)?;
            let (code, after) = after.split_at_checked(size)?;
            let merged = merged.as_chunks::<36>().0.iter().map(|m| Some((number(m)?.0 as u32, *m.last_chunk::<32>()?))).collect::<Option<Box<[_]>>>()?;
            found.push((*digest, age, entries.as_chunks::<4>().0.iter().map(|n| u32::from_le_bytes(*n)).collect::<Box<[u32]>>(), merged, code));
            rest = after;
        }
        let memory = Arc::new(Executable::new(&found.iter().map(|f| f.4).collect::<Vec<_>>())?);
        let mut at = 0;
        let functions = found.into_iter().map(|(digest, age, entries, merged, code)| {
            let function = Function { memory: Arc::clone(&memory), at, size: code.len(), entries, merged, age };
            at += code.len().next_multiple_of(Executable::ALIGN);
            (digest, function)
        });
        Some(functions.collect())
    }
}

impl Shelf for Kept {
    fn find(&self, code: &Code, nature: Nature) -> Option<Machine> {
        let mut functions = self.functions();
        let all = functions.all.get_or_insert_with(|| self.file.as_deref().and_then(Self::read).unwrap_or_default());
        let function = all.get_mut(&digest(code, nature))?;
        function.age = 0;
        let sites = function.merged.iter().map(|&(pc, merged)| Site::later(pc, Arc::new(move |code: &Code, nature| digest(code, nature) == merged))).collect();
        // SAFETY: a program that is the same one made it for the same bytecode, see `mark` and `digest`.
        unsafe { Machine::new(crate::launcher()?, function.memory.base() + function.at, &function.entries, sites, Box::new(Arc::clone(&function.memory))) }
    }

    fn lasts(&self) -> bool {
        self.file.is_some()
    }

    fn as_any(self: Arc<Self>) -> Arc<dyn core::any::Any + Send + Sync> {
        self
    }
}

fn number(bytes: &[u8]) -> Option<(usize, &[u8])> {
    let (n, rest) = bytes.split_first_chunk::<4>()?;
    Some((u32::from_le_bytes(*n) as usize, rest))
}

/// Of all that the machine code of a function depends on. What the compiler goes by besides, such as how properties were found,
/// the code tests when it runs.
fn digest(code: &Code, nature: Nature) -> Digest {
    let mut all = Vec::with_capacity(16 + code.insns.len() * 8);
    let mut word = |w: u64| all.extend_from_slice(&w.to_le_bytes());
    word(u64::from(code.registers) << 32 | u64::from(code.params));
    word(u64::from(nature.wraps_this) << 1 | u64::from(nature.derived));
    word(code.insns.len() as u64);
    code.insns.iter().for_each(|w| word(w.bits()));
    word(code.handlers.len() as u64);
    for h in &*code.handlers {
        word(u64::from(h.start) << 32 | u64::from(h.end));
        word(u64::from(h.handler));
    }
    for constant in &*code.constants {
        match constant {
            Constant::Number(n) => {
                word(0);
                word(n.to_bits());
            }
            // The names of properties, some of which it treats in their own way.
            Constant::String(s) => word(match &**s {
                "length" => 1,
                "charCodeAt" => 6,
                name if !Source::is_common(name) => 7,
                _ => 2,
            }),
            Constant::Utf16(_) => word(3),
            Constant::JumpTable(cases) => {
                word(4);
                word(cases.len() as u64);
                cases.iter().for_each(|&c| word(u64::from(c)));
            }
            // The interpreter does what needs these.
            _ => word(5),
        }
    }
    Sha256::digest(&all).into()
}

/// The digest that a file with these bytes begins with. It is another one for another program or another processor.
fn mark(bytes: &[u8]) -> Option<Digest> {
    static PROGRAM: OnceLock<Option<Digest>> = OnceLock::new();
    let program = PROGRAM.get_or_init(|| {
        let file = fs::metadata(std::env::current_exe().ok()?).ok()?;
        let written = file.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?;
        let isa = crate::isa(true)?;
        let processor: Vec<String> = isa.isa_flags().iter().map(ToString::to_string).collect();
        let text = std::format!("{} {} {} {} {:?}", env!("CARGO_PKG_VERSION"), file.len(), written.as_nanos(), isa.triple(), processor);
        Some(Sha256::digest(text).into())
    });
    Some(Sha256::new().chain_update((*program)?).chain_update(bytes).finalize().into())
}
