//! A function of WebAssembly gets its machine code from another thread when the module is gone: what is written then has to be there still.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Sender, channel};

use j8builtins::Builtins;
use j8executor::{Compiled, Entry, Executor, Tier, Tiered, WasmJitFunction, WasmMachine, WebAssembly};
use j8framework::{CreateParams, Isolate, Source};
use j8platform::DefaultPlatform;

/// So many functions the module has, each with a word for its entry.
const FUNCTIONS: usize = 611;
const TABLE: usize = FUNCTIONS * size_of::<usize>();

/// Keeps the blocks that are freed and may hold the entries, and notes where they are.
struct Noting;

static FREED: [AtomicUsize; 64] = [const { AtomicUsize::new(0) }; 64];
static COUNT: AtomicUsize = AtomicUsize::new(0);

// SAFETY: the system's, but that some blocks are never given back.
unsafe impl GlobalAlloc for Noting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
        // Shared ones have their counts in front.
        if (TABLE..TABLE + 64).contains(&layout.size())
            && let Some(place) = FREED.get(COUNT.fetch_add(1, Ordering::SeqCst))
        {
            place.store(block.expose_provenance(), Ordering::SeqCst);
            return;
        }
        // SAFETY: the caller's.
        unsafe { System.dealloc(block, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Noting = Noting;

fn is_freed(address: usize) -> bool {
    FREED.iter().map(|place| place.load(Ordering::SeqCst)).any(|block| block != 0 && (block..block + TABLE).contains(&address))
}

/// Takes functions on, to compile them later.
struct Later(Sender<WasmJitFunction<'static>>);

impl Tier for Later {
    fn threshold(&self) -> u32 {
        0
    }

    fn enter(&self, _: &mut Entry<'_, '_, '_, '_, '_>) -> Tiered {
        Tiered::Interpret
    }

    fn osr(&self, _: &mut Entry<'_, '_, '_, '_, '_>, _: usize) -> Tiered {
        Tiered::Interpret
    }

    fn wasm(&self, f: &WasmJitFunction<'_>) -> Compiled<WasmMachine> {
        self.0.send(f.owned()).expect("somebody waits");
        Compiled::Coming
    }
}

#[test]
fn an_entry_is_noted_where_it_can_be_when_the_module_is_gone() {
    // (func (export "f")), and as many like it as there are to be
    let text = format!(
        "{{ const n = {FUNCTIONS}, leb = i => [i & 127 | 128, i >> 7], of = (id, ...body) => [id, ...leb(body.length), ...body], many = (...x) => Array(n).fill(x).flat();
        const bytes = [0, 97, 115, 109, 1, 0, 0, 0, 1, 4, 1, 96, 0, 0, ...of(3, ...leb(n), ...many(0)), 7, 5, 1, 1, 102, 0, 0, ...of(10, ...leb(n), ...many(2, 0, 11))];
        const {{ f }} = new WebAssembly.Instance(new WebAssembly.Module(new Uint8Array(bytes))).exports;
        for (let i = 0; i < 10; i++) f(); }}"
    );
    let platform = DefaultPlatform::default();
    let (sender, asked) = channel();
    let executor = Executor::default().with_wasm_tier(Later(sender));
    let mut isolate = Isolate::new(&platform, CreateParams::default());
    let context = isolate.create_context(&WebAssembly::from(Builtins));
    executor.eval(&mut isolate, &context, &Source { text: &text, file: "dropped.js" }).expect("the script runs");
    let function = asked.try_recv().expect("the function was to be compiled");
    let entries = usize::try_from(function.entries).expect("an address");
    assert!(!is_freed(entries), "the module is there");
    drop(context);
    for _ in 0..3 {
        isolate.collect();
    }
    drop(isolate);
    assert!(!is_freed(entries), "the entries went with the module, and the function is still being compiled");
    std::thread::spawn(move || function.install(Some((WasmMachine { call: 1, osr: 1 }, Box::new(()))))).join().expect("it is installed");
    assert!(is_freed(entries), "nobody has the entries any more");
}
