//! Windows x64 diagnostic only. Sample the executing instruction of this
//! process's script thread during callbacks. Emit offsets into the browser
//! image for the linker map, never absolute addresses, registers or stacks.

use std::cell::Cell;
use std::fmt::Write;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use windows_sys::Win32::Foundation::DuplicateHandle;
use windows_sys::Win32::System::Diagnostics::Debug::{CONTEXT, CONTEXT_CONTROL_AMD64, GetThreadContext};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::{MEMORY_BASIC_INFORMATION, MEM_IMAGE, MEM_PRIVATE, VirtualQuery};
use windows_sys::Win32::System::ProcessStatus::{K32GetModuleInformation, MODULEINFO};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentThread, ResumeThread, SuspendThread,
    THREAD_GET_CONTEXT, THREAD_SUSPEND_RESUME,
};

thread_local! {
    static STATE: Arc<AtomicU8> = Arc::new(AtomicU8::new(0));
    static STARTED: Cell<bool> = const { Cell::new(false) };
}

pub struct Phase(u8, std::marker::PhantomData<*mut ()>);

impl Drop for Phase {
    fn drop(&mut self) {
        STATE.with(|s| s.store(self.0, Relaxed));
    }
}

pub fn phase(id: u8, classify: fn(usize) -> Option<u32>) -> Phase {
    if id == 1 && !STARTED.with(|s| s.replace(true)) && std::env::var_os("SANDERLING_SLOW_STEPS").is_some() {
        let state = STATE.with(Arc::clone);
        // Obtain a restricted handle to this very thread before starting the observer.
        let mut handle = std::ptr::null_mut();
        let process = unsafe { GetCurrentProcess() };
        let rights = THREAD_GET_CONTEXT | THREAD_SUSPEND_RESUME;
        if unsafe { DuplicateHandle(process, GetCurrentThread(), process, &mut handle, rights, 0, 0) } != 0 {
            // SAFETY: a successful DuplicateHandle hands us an owned handle.
            let script = unsafe { OwnedHandle::from_raw_handle(handle) };
            thread::Builder::new().name("Callback profiler".into())
                .spawn(move || sample(state, script, classify)).expect("start diagnostic thread");
        }
    }
    Phase(STATE.with(|s| s.swap(id, Relaxed)), std::marker::PhantomData)
}

// The Windows x64 ABI requires a 16-byte aligned context.
#[repr(C, align(16))]
struct Control(CONTEXT);

fn instruction(script: &OwnedHandle) -> Option<usize> {
    let mut control = Control(unsafe { std::mem::zeroed() });
    control.0.ContextFlags = CONTEXT_CONTROL_AMD64;
    let handle = script.as_raw_handle();
    // SAFETY: the thread belongs to this same process. As in Chromium's
    // suspendable_thread_delegate_win, do not allocate, lock, log or unwind
    // between suspension and resumption. Resume even if the query fails.
    unsafe {
        if SuspendThread(handle) == u32::MAX {
            return None;
        }
        let captured = GetThreadContext(handle, &mut control.0);
        let resumed = ResumeThread(handle);
        if resumed == u32::MAX {
            std::process::abort();
        }
        (captured != 0).then_some(control.0.Rip as usize)
    }
}

fn location(pc: usize, image: &MODULEINFO) -> u32 {
    let offset = pc.wrapping_sub(image.lpBaseOfDll as usize);
    if offset < image.SizeOfImage as usize {
        return offset as u32;
    }
    // Distinguish other image code from dynamically generated code. Only
    // classify the sampled instruction after the script thread is running.
    let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    let size = size_of::<MEMORY_BASIC_INFORMATION>();
    if unsafe { VirtualQuery(pc as *const _, &mut info, size) } == size {
        match info.Type {
            MEM_IMAGE => return 1,
            MEM_PRIVATE => return 2,
            _ => (),
        }
    }
    3
}

fn sample(state: Arc<AtomicU8>, script: OwnedHandle, classify: fn(usize) -> Option<u32>) {
    let mut image: MODULEINFO = unsafe { std::mem::zeroed() };
    let module = unsafe { GetModuleHandleW(std::ptr::null()) };
    let size = size_of::<MODULEINFO>() as u32;
    if module.is_null() || unsafe { K32GetModuleInformation(GetCurrentProcess(), module, &mut image, size) } == 0 {
        return;
    }
    let mut sequence = 7_u32;
    let mut batch = String::new();
    let pid = std::process::id();
    while Arc::strong_count(&state) > 1 {
        sequence = sequence.wrapping_mul(1664525).wrapping_add(1013904223);
        thread::sleep(Duration::from_micros(620 + u64::from(sequence >> 22)));
        let phase = state.load(Relaxed);
        if phase == 0 {
            continue;
        }
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_micros();
        let Some(pc) = instruction(&script) else { continue };
        if state.load(Relaxed) != phase {
            continue;
        }
        let site = match location(pc, &image) {
            2 => classify(pc).unwrap_or(2),
            other => other,
        };
        let _ = write!(&mut batch, " {stamp},{phase},{site}");
        if batch.len() > 1200 {
            eprintln!("NATIVE_SAMPLES {pid}{batch}");
            batch.clear();
        }
    }
    if !batch.is_empty() {
        eprintln!("NATIVE_SAMPLES {pid}{batch}");
    }
}
