//! Starts a program of the user's, outside the sandbox, that must not get anything of the browser's
//! but two pipes. The standard library passes on every handle that happens to be inheritable.

use std::env;
use std::ffi::{OsStr, OsString};
use std::io::{self, PipeReader, PipeWriter, pipe};
use std::mem::size_of_val;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::ptr;
use std::time::Duration;

use windows_sys::Win32::Foundation::{HANDLE_FLAG_INHERIT, SetHandleInformation, WAIT_OBJECT_0};
use windows_sys::Win32::System::Threading::{
    CREATE_NO_WINDOW, CREATE_UNICODE_ENVIRONMENT, CreateProcessW, EXTENDED_STARTUPINFO_PRESENT,
    PROC_THREAD_ATTRIBUTE_HANDLE_LIST, PROCESS_INFORMATION, STARTF_USESTDHANDLES, STARTUPINFOEXW,
    TerminateProcess, WaitForSingleObject,
};

use crate::launch::{Attributes, block, check, command_line, wide};

/// A program outside the sandbox. It goes on when this is dropped.
pub struct Outside {
    process: OwnedHandle,
}

impl Outside {
    /// Returns whether the program has ended by then.
    pub fn wait(&mut self, limit: Duration) -> bool {
        let limit = u32::try_from(limit.as_millis()).unwrap_or(u32::MAX - 1);
        // SAFETY: the handle is open.
        unsafe { WaitForSingleObject(self.process.as_raw_handle(), limit) == WAIT_OBJECT_0 }
    }

    pub fn end(&mut self) {
        // SAFETY: the handle is open. A process that has already ended is fine.
        unsafe { TerminateProcess(self.process.as_raw_handle(), 1) };
    }
}

/// Starts `program` in its own folder, without a window, and with pipes for its input and output.
/// It gets the variables of the environment that `is_passed_on` is true for. The arguments must not
/// need quotes.
pub fn spawn_outside(
    program: &Path,
    arguments: &[&str],
    is_passed_on: impl Fn(&OsStr) -> bool,
) -> io::Result<(Outside, PipeWriter, PipeReader)> {
    let (program, line) = how_to_run(program, arguments)?;
    let folder = program.folder;
    let variables = env::vars_os().filter(|(name, _)| is_passed_on(name));
    let environment = block(variables.collect());

    let (its_input, input) = pipe()?;
    let (output, its_output) = pipe()?;
    let mut handles = [its_input.as_raw_handle(), its_output.as_raw_handle()];
    for handle in handles {
        // SAFETY: the handle is open.
        check(unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) })?;
    }
    let mut attributes = Attributes::new(1)?;
    // SAFETY: this is a list of handles, and it stays where it is until the program has started.
    unsafe {
        attributes.set(
            PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
            handles.as_mut_ptr().cast(),
            size_of_val(&handles),
        )?;
    }
    let mut startup = STARTUPINFOEXW::default();
    startup.StartupInfo.cb = size_of_val(&startup) as u32;
    startup.lpAttributeList = attributes.list();
    startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    startup.StartupInfo.hStdInput = handles[0];
    startup.StartupInfo.hStdOutput = handles[1];
    let mut process = PROCESS_INFORMATION::default();
    // SAFETY: all strings end with a zero, and everything lives until the call returns.
    check(unsafe {
        CreateProcessW(
            wide(program.file.as_os_str()).as_ptr(),
            wide(&line).as_mut_ptr(),
            ptr::null(),
            ptr::null(),
            1,
            CREATE_UNICODE_ENVIRONMENT | CREATE_NO_WINDOW | EXTENDED_STARTUPINFO_PRESENT,
            environment.as_ptr().cast(),
            wide(folder.as_os_str()).as_ptr(),
            &startup.StartupInfo,
            &mut process,
        )
    })?;
    // SAFETY: the call succeeded, so these are ours.
    let process = unsafe {
        drop(OwnedHandle::from_raw_handle(process.hThread));
        OwnedHandle::from_raw_handle(process.hProcess)
    };
    Ok((Outside { process }, input, output))
}

struct Program {
    file: PathBuf,
    folder: PathBuf,
}

/// Windows needs its command line to run batch files.
fn how_to_run(program: &Path, arguments: &[&str]) -> io::Result<(Program, OsString)> {
    let refuse = |why| Err(io::Error::new(io::ErrorKind::InvalidInput, why));
    let Some(folder) = program.parent().map(Path::to_owned) else {
        return refuse("the program is in no folder");
    };
    let text = program.as_os_str().to_string_lossy();
    if text.contains('"') {
        return refuse("the name of the program has a quote in it");
    }
    let is_batch = program.extension().is_some_and(|ending| {
        ending.eq_ignore_ascii_case("bat") || ending.eq_ignore_ascii_case("cmd")
    });
    let line = command_line(program, arguments);
    if !is_batch {
        let file = program.to_owned();
        return Ok((Program { file, folder }, line));
    }
    // It would put the value of a variable there, also between quotes.
    if text.contains('%') {
        return refuse("the name of the batch file has a percent sign in it");
    }
    let windows = PathBuf::from(env::var_os("SystemRoot").unwrap_or("C:\\Windows".into()));
    let file = windows.join("System32\\cmd.exe");
    // With /s it takes off the outer quotes, and leaves the rest as it is.
    let mut whole = command_line(&file, &["/d", "/e:on", "/v:off", "/s", "/c"]);
    whole.push(" \"");
    whole.push(line);
    whole.push("\"");
    Ok((Program { file, folder }, whole))
}
