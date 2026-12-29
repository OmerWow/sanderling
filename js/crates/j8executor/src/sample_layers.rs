//! Diagnostic build only. Sample which layer currently owns the script thread.
//! Each scope restores the previous layer, including re-entry from the DOM.
//! No page text or addresses are recorded.

use std::cell::Cell;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

thread_local! {
    static STATE: Arc<AtomicU32> = Arc::new(AtomicU32::new(0));
    static RUNNING: Cell<bool> = const { Cell::new(false) };
}

pub struct Guard(u32, std::marker::PhantomData<*mut ()>);

impl Drop for Guard {
    #[inline]
    fn drop(&mut self) {
        STATE.with(|s| s.store(self.0, Relaxed));
    }
}

#[inline]
fn change(f: impl FnOnce(u32) -> u32) -> Guard {
    STATE.with(|s| {
        // Only this thread writes. The sampler only reads the integer.
        let before = s.load(Relaxed);
        s.store(f(before), Relaxed);
        Guard(before, std::marker::PhantomData)
    })
}

#[inline]
pub fn layer(id: u32) -> Guard {
    change(|old| old & 0xff00_0000 | (id << 16))
}

#[inline]
pub fn generic(op: u16) -> Guard {
    change(|old| {
        let from_machine = matches!((old >> 16) & 255, 2 | 8..=10);
        let id = if from_machine { 4 } else { 3 };
        old & 0xff00_0000 | (id << 16) | u32::from(op)
    })
}

pub fn phase(id: u32) -> Guard {
    if id == 1 && !RUNNING.with(|started| started.replace(true)) {
        let state = STATE.with(Arc::clone);
        let _worker = thread::Builder::new().name("JS timing sampler".into()).spawn(move || sample(state)).expect("start sampler");
    }
    change(|old| old & 0x00ff_ffff | (id << 24))
}

fn sample(state: Arc<AtomicU32>) {
    let pid = std::process::id();
    let mut sequence = 1_u32;
    let mut batch = String::new();
    while Arc::strong_count(&state) > 1 {
        // Dither the interval to avoid sampling the same point of each frame.
        sequence = sequence.wrapping_mul(1664525).wrapping_add(1013904223);
        thread::sleep(Duration::from_micros(620 + u64::from(sequence >> 22)));
        let value = state.load(Relaxed);
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_micros();
        use std::fmt::Write;
        let _ = write!(&mut batch, " {stamp},{value}");
        if batch.len() >= 1500 {
            eprintln!("JS_LAYERS {pid}{batch}");
            batch.clear();
        }
    }
    if !batch.is_empty() {
        eprintln!("JS_LAYERS {pid}{batch}");
    }
}
