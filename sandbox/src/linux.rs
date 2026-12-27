//! What holds a page process on Linux. It gives up its rights itself, before it knows anything about
//! a page. None of this needs an administrator, a helper program or user namespaces, which some
//! systems refuse.

use std::io;
use std::mem::offset_of;
use std::ptr;

use libc::{c_int, c_long, sock_filter, sock_fprog};

/// Locks this process in for good. It keeps what it has open, and otherwise cannot open files,
/// connect to anything, start programs, or reach other processes.
///
/// Call this while there is only one thread: the others would keep a part of their rights.
pub fn confine() -> io::Result<()> {
    // Nothing that is started from here could get more rights, such as with sudo. The other two
    // need this.
    // SAFETY: only numbers are passed.
    check(unsafe { libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) }.into())?;
    // The filter below already refuses everything that this does. It is there in case that the
    // filter has a hole. Systems from before 2021 do not have it.
    if let Err(error) = shut_out_files() {
        let is_missing = matches!(error.raw_os_error(), Some(libc::ENOSYS | libc::EOPNOTSUPP));
        if !is_missing {
            return Err(io::Error::other(format!("Landlock: {error}")));
        }
    }
    // There is nothing without it. Only very old or very small systems do not have it.
    filter_calls().map_err(|error| io::Error::other(format!("seccomp: {error}")))
}

/// Closes what the browser had open when it started this process, except for the error output.
/// Programs that the browser uses do not always see to that.
///
/// # Safety
///
/// Nothing in this process may use an open file yet.
pub unsafe fn close_inherited() -> io::Result<()> {
    // SAFETY: the caller promises that nobody uses them. The path ends with a zero.
    unsafe {
        let nothing = libc::open(c"/dev/null".as_ptr(), libc::O_RDWR | libc::O_CLOEXEC);
        check(nothing.into())?;
        for standard in [libc::STDIN_FILENO, libc::STDOUT_FILENO] {
            check(libc::dup2(nothing, standard).into())?;
        }
        let first = libc::STDERR_FILENO + 1;
        if libc::syscall(libc::SYS_close_range, first, c_int::MAX, 0) != 0 {
            // Before Linux 5.9.
            let mut limit: libc::rlimit = std::mem::zeroed();
            check(libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit).into())?;
            for file in first..limit.rlim_cur.min(65_536) as c_int {
                libc::close(file);
            }
        }
    }
    Ok(())
}

fn check(result: c_long) -> io::Result<c_long> {
    match result {
        -1 => Err(io::Error::last_os_error()),
        result => Ok(result),
    }
}

/// `struct landlock_ruleset_attr`
#[repr(C)]
#[derive(Default)]
struct Rules {
    files: u64,
    network: u64,
    scopes: u64,
}

/// Refuses all that Landlock knows how to refuse, without any exception.
fn shut_out_files() -> io::Result<()> {
    const ASK_VERSION: u32 = 1;
    // SAFETY: with this flag there are no other arguments.
    let version = check(unsafe {
        libc::syscall(
            libc::SYS_landlock_create_ruleset,
            ptr::null::<Rules>(),
            0_usize,
            ASK_VERSION,
        )
    })?;
    // The first version knew 13 rights. The next ones added moving, truncating and devices.
    let rights = match version {
        1 => 13,
        2 => 14,
        3 | 4 => 15,
        _ => 16,
    };
    let rules = Rules {
        files: (1 << rights) - 1,
        // Listening and connecting.
        network: if version >= 4 { 0b11 } else { 0 },
        // Sockets with a name of their own, and signals.
        scopes: if version >= 6 { 0b11 } else { 0 },
    };
    // Older systems refuse a longer structure only if it has something in the part that they do not
    // know.
    // SAFETY: the structure has the size that is given.
    unsafe {
        let rules = check(libc::syscall(
            libc::SYS_landlock_create_ruleset,
            &raw const rules,
            size_of::<Rules>(),
            0,
        ))?;
        let result = check(libc::syscall(libc::SYS_landlock_restrict_self, rules, 0));
        libc::close(rules as c_int);
        result?;
    }
    Ok(())
}

#[cfg(target_arch = "x86_64")]
const ARCHITECTURE: u32 = 0xc000_003e;
#[cfg(target_arch = "aarch64")]
const ARCHITECTURE: u32 = 0xc000_00b7;

/// Calls that only concern what the process already has. The frequent ones come first.
const ALLOWED: &[c_long] = &[
    libc::SYS_futex,
    libc::SYS_sched_yield,
    libc::SYS_madvise,
    libc::SYS_sendmsg,
    libc::SYS_recvmsg,
    libc::SYS_mmap,
    libc::SYS_munmap,
    libc::SYS_mprotect,
    libc::SYS_close,
    libc::SYS_read,
    libc::SYS_write,
    libc::SYS_epoll_pwait,
    libc::SYS_epoll_ctl,
    libc::SYS_epoll_create1,
    libc::SYS_ppoll,
    libc::SYS_eventfd2,
    libc::SYS_getrandom,
    libc::SYS_clock_gettime,
    libc::SYS_clock_getres,
    libc::SYS_clock_nanosleep,
    libc::SYS_nanosleep,
    libc::SYS_gettimeofday,
    libc::SYS_restart_syscall,
    libc::SYS_rt_sigaction,
    libc::SYS_rt_sigprocmask,
    libc::SYS_rt_sigreturn,
    libc::SYS_sigaltstack,
    libc::SYS_gettid,
    libc::SYS_getpid,
    libc::SYS_fstat,
    libc::SYS_dup,
    libc::SYS_lseek,
    libc::SYS_pread64,
    libc::SYS_readv,
    libc::SYS_writev,
    libc::SYS_sendto,
    libc::SYS_recvfrom,
    libc::SYS_getsockopt,
    libc::SYS_setsockopt,
    libc::SYS_shutdown,
    libc::SYS_memfd_create,
    libc::SYS_ftruncate,
    libc::SYS_mremap,
    libc::SYS_brk,
    libc::SYS_sched_getaffinity,
    libc::SYS_getcpu,
    libc::SYS_getrusage,
    libc::SYS_membarrier,
    libc::SYS_set_robust_list,
    libc::SYS_rseq,
    libc::SYS_exit,
    libc::SYS_exit_group,
    #[cfg(target_arch = "x86_64")]
    libc::SYS_epoll_wait,
    #[cfg(target_arch = "x86_64")]
    libc::SYS_poll,
];

/// Builds the program that the kernel runs for each call.
struct Filter(Vec<sock_filter>);

impl Filter {
    fn add(&mut self, code: u32, value: u32, if_true: u8, if_false: u8) {
        self.0.push(sock_filter {
            code: code as u16,
            jt: if_true,
            jf: if_false,
            k: value,
        });
    }

    fn load(&mut self, offset: usize) {
        self.add(
            libc::BPF_LD | libc::BPF_W | libc::BPF_ABS,
            offset as u32,
            0,
            0,
        );
    }

    /// Loads the lower half of an argument, which is all of a number.
    fn load_argument(&mut self, index: usize) {
        self.load(offset_of!(libc::seccomp_data, args) + 8 * index);
    }

    /// Skips the next `count` steps unless the loaded value is `value`.
    fn unless_equal_skip(&mut self, value: u32, count: u8) {
        self.add(libc::BPF_JMP | libc::BPF_JEQ | libc::BPF_K, value, 0, count);
    }

    fn mask(&mut self, bits: u32) {
        self.add(libc::BPF_ALU | libc::BPF_AND | libc::BPF_K, bits, 0, 0);
    }

    fn answer(&mut self, answer: u32) {
        self.add(libc::BPF_RET | libc::BPF_K, answer, 0, 0);
    }

    fn refuse(&mut self, error: c_int) {
        self.answer(libc::SECCOMP_RET_ERRNO | error as u32);
    }

    /// The call `number` is answered by the steps in `steps`, which must end with an answer.
    fn call(&mut self, number: c_long, steps: impl FnOnce(&mut Self)) {
        let mut inner = Self(Vec::new());
        steps(&mut inner);
        let count = u8::try_from(inner.0.len()).expect("a few steps");
        self.unless_equal_skip(number as u32, count);
        self.0.append(&mut inner.0);
    }

    /// Allows the loaded value if it is one of `values`, and refuses all others.
    fn only(&mut self, values: &[u32], error: c_int) {
        for value in values {
            self.unless_equal_skip(*value, 1);
            self.answer(libc::SECCOMP_RET_ALLOW);
        }
        self.refuse(error);
    }
}

fn filter() -> Vec<sock_filter> {
    let mut filter = Filter(Vec::with_capacity(200));
    // The numbers of the calls mean others in programs for 32 bits.
    filter.load(offset_of!(libc::seccomp_data, arch));
    filter.unless_equal_skip(ARCHITECTURE, 1);
    filter.add(libc::BPF_JMP | libc::BPF_JA, 1, 0, 0);
    filter.answer(libc::SECCOMP_RET_KILL_PROCESS);
    // What is not named here is refused below. That includes the second set of numbers that some
    // kernels have on x86-64, with a bit of its own.
    filter.load(offset_of!(libc::seccomp_data, nr));
    for number in ALLOWED {
        filter.unless_equal_skip(*number as u32, 1);
        filter.answer(libc::SECCOMP_RET_ALLOW);
    }

    filter.call(libc::SYS_fcntl, |filter| {
        filter.load_argument(1);
        let commands = [
            libc::F_GETFL,
            libc::F_SETFL,
            libc::F_GETFD,
            libc::F_SETFD,
            libc::F_DUPFD_CLOEXEC,
            libc::F_ADD_SEALS,
            libc::F_GET_SEALS,
        ];
        filter.only(&commands.map(|command| command as u32), libc::EPERM);
    });
    // Two ends that are connected to each other from the start. A datagram socket could still
    // write to others.
    filter.call(libc::SYS_socketpair, |filter| {
        filter.load_argument(0);
        filter.unless_equal_skip(libc::AF_UNIX as u32, 4);
        filter.load_argument(1);
        filter.mask(!(libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK) as u32);
        filter.unless_equal_skip(libc::SOCK_SEQPACKET as u32, 1);
        filter.answer(libc::SECCOMP_RET_ALLOW);
        filter.refuse(libc::EPERM);
    });
    // Threads, but not processes. The C library does without the newer call, whose arguments a
    // filter cannot see.
    filter.call(libc::SYS_clone3, |filter| filter.refuse(libc::ENOSYS));
    filter.call(libc::SYS_clone, |filter| {
        let thread = libc::CLONE_VM
            | libc::CLONE_FS
            | libc::CLONE_FILES
            | libc::CLONE_SIGHAND
            | libc::CLONE_THREAD
            | libc::CLONE_SYSVSEM;
        let harmless = libc::CLONE_SETTLS
            | libc::CLONE_PARENT_SETTID
            | libc::CLONE_CHILD_CLEARTID
            | libc::CLONE_CHILD_SETTID
            | libc::CLONE_DETACHED;
        filter.load_argument(0);
        filter.mask(!harmless as u32);
        filter.only(&[thread as u32], libc::EPERM);
    });
    // Signals for itself, for ending with `abort`. The JavaScript engine reads its own memory with
    // the other one, where it does not know whether there is any.
    for number in [libc::SYS_tgkill, libc::SYS_process_vm_readv] {
        filter.call(number, |filter| {
            filter.load_argument(0);
            filter.only(&[std::process::id()], libc::EPERM);
        });
    }
    filter.call(libc::SYS_prctl, |filter| {
        filter.load_argument(0);
        let options = [libc::PR_SET_NAME, libc::PR_GET_NAME, libc::PR_SET_VMA];
        filter.only(&options.map(|option| option as u32), libc::EINVAL);
    });
    // Reads the limits of this process. Setting one needs the third argument.
    filter.call(libc::SYS_prlimit64, |filter| {
        filter.load_argument(0);
        filter.unless_equal_skip(0, 5);
        filter.load_argument(2);
        filter.unless_equal_skip(0, 3);
        filter.load(offset_of!(libc::seccomp_data, args) + 8 * 2 + 4);
        filter.only(&[0], libc::EPERM);
    });
    // On which processors this thread may run.
    filter.call(libc::SYS_sched_setaffinity, |filter| {
        filter.load_argument(0);
        filter.only(&[0], libc::EPERM);
    });
    // The error output is not a console. Others have calls that type into one.
    filter.call(libc::SYS_ioctl, |filter| filter.refuse(libc::ENOTTY));
    // `File::metadata` tries this first, and can do without it.
    filter.call(libc::SYS_statx, |filter| filter.refuse(libc::ENOSYS));
    filter.refuse(libc::EACCES);
    filter.0
}

fn filter_calls() -> io::Result<()> {
    let mut filter = filter();
    let program = sock_fprog {
        len: filter.len() as u16,
        filter: filter.as_mut_ptr(),
    };
    // SAFETY: the program lives until the call returns.
    let result = check(unsafe {
        libc::syscall(
            libc::SYS_seccomp,
            libc::SECCOMP_SET_MODE_FILTER,
            libc::SECCOMP_FILTER_FLAG_TSYNC,
            &raw const program,
        )
    })?;
    match result {
        0 => Ok(()),
        // The number of a thread that has another filter.
        _ => Err(io::Error::other("a thread could not be locked in")),
    }
}
