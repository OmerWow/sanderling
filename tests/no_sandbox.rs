//! Checks that no page opens where the system does not allow the sandbox, and that the browser says
//! why. The system is one on which a filter refuses the calls for it, as some containers do.
#![cfg(target_os = "linux")]

use std::fs;
use std::io::{self, Read, Write};
use std::net::TcpListener;
use std::os::unix::process::CommandExt;
use std::process::{Command, Output, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use libc::{c_long, sock_filter, sock_fprog};

const TIMEOUT: Duration = Duration::from_secs(60);

/// From here on, this process and those that it starts get this error for this call.
fn refuse(call: c_long, error: i32) -> io::Result<()> {
    let step = |code: u32, jt, jf, k| sock_filter {
        code: code as u16,
        jt,
        jf,
        k,
    };
    let mut filter = [
        // The number of the call comes first in what the filter sees.
        step(libc::BPF_LD | libc::BPF_W | libc::BPF_ABS, 0, 0, 0),
        step(libc::BPF_JMP | libc::BPF_JEQ | libc::BPF_K, 0, 1, call as u32),
        step(libc::BPF_RET | libc::BPF_K, 0, 0, libc::SECCOMP_RET_ERRNO | error as u32),
        step(libc::BPF_RET | libc::BPF_K, 0, 0, libc::SECCOMP_RET_ALLOW),
    ];
    let program = sock_fprog {
        len: filter.len() as u16,
        filter: filter.as_mut_ptr(),
    };
    // SAFETY: the program lives until the call returns.
    let is_set = unsafe {
        libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) == 0
            && libc::prctl(libc::PR_SET_SECCOMP, libc::SECCOMP_MODE_FILTER, &raw const program) == 0
    };
    is_set.then_some(()).ok_or_else(io::Error::last_os_error)
}

/// Reads a page as an agent does, with these settings, where the system refuses a call.
fn read(url: &str, settings: &str, (call, error): (c_long, i32)) -> Output {
    let folder = std::env::temp_dir().join(format!("sanderling-no-sandbox-{}", std::process::id()));
    fs::create_dir_all(folder.join("sanderling")).unwrap();
    fs::write(folder.join("sanderling/settings.json"), settings).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_sanderling"));
    command
        .args(["--read", url])
        .env("XDG_DATA_HOME", &folder)
        .env_remove("SANDERLING_PROCESSES")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // SAFETY: this only makes calls to the system.
    unsafe { command.pre_exec(move || refuse(call, error)) };
    let mut browser = command.spawn().unwrap();
    let end = Instant::now() + TIMEOUT;
    while browser.try_wait().unwrap().is_none() {
        if Instant::now() > end {
            browser.kill().unwrap();
            panic!("the page loads forever");
        }
        thread::sleep(Duration::from_millis(20));
    }
    let output = browser.wait_with_output().unwrap();
    fs::remove_dir_all(folder).unwrap();
    output
}

#[test]
fn no_page_opens_without_the_sandbox() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    let visits = Arc::new(AtomicUsize::new(0));
    let counted = visits.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let _ = stream.read(&mut [0; 4096]);
            counted.fetch_add(1, Ordering::Relaxed);
            let page = "<!DOCTYPE html><title>Birds</title><p>Three birds</p>";
            let length = page.len();
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{page}"
            );
        }
    });

    let missing_filters = (libc::SYS_seccomp, libc::ENOSYS);
    for (refused, reason) in [
        (missing_filters, "seccomp: Function not implemented"),
        ((libc::SYS_seccomp, libc::EPERM), "seccomp: Operation not permitted"),
        ((libc::SYS_landlock_create_ruleset, libc::EPERM), "Landlock: Operation not permitted"),
    ] {
        let output = read(&url, "{}", refused);
        let errors = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "{errors}");
        assert!(output.stdout.is_empty());
        for part in [reason, "\"sandbox\": false", "settings.json"] {
            assert!(errors.contains(part), "no {part:?} in {errors}");
        }
    }
    assert_eq!(visits.load(Ordering::Relaxed), 0, "a page was asked for");

    // The user wants it so, or the filter does it alone.
    for (settings, refused) in [
        (r#"{ "sandbox": false }"#, missing_filters),
        ("{}", (libc::SYS_landlock_create_ruleset, libc::ENOSYS)),
    ] {
        let output = read(&url, settings, refused);
        let text = String::from_utf8_lossy(&output.stdout);
        let errors = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success() && text.contains("Three birds"), "{text}\n{errors}");
    }
}
