//! Sanderling: receives the messages of libwayland, which come as for C's `vprintf`.

use std::ffi::CStr;
use std::os::raw::{c_char, c_int, c_void};

extern "C" {
    // Of the C library. `list` is a `va_list`, which is passed as one pointer on all systems that
    // have libwayland and Rust's standard library: either it is a pointer, or C passes the address
    // of a copy. Here it is only handed on.
    fn vsnprintf(
        buffer: *mut c_char,
        size: usize,
        format: *const c_char,
        list: *const c_void,
    ) -> c_int;
}

/// A `wl_log_func_t`.
///
/// # Safety
///
/// Only for libwayland: `format` must be a string of C, and `list` a `va_list` that fits to it.
pub(crate) unsafe extern "C" fn write(format: *const c_char, list: *const c_void) {
    let mut buffer = [0 as c_char; 256];
    let length = unsafe { vsnprintf(buffer.as_mut_ptr(), buffer.len(), format, list) };
    // If it does not work, better the message without its values than none.
    let message = if length > 0 { buffer.as_ptr() } else { format };
    log::error!("{}", unsafe { CStr::from_ptr(message) }.to_string_lossy());
}
