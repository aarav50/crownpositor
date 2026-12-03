//! Lets the compositor's main thread get onto a CPU the moment it wakes.
//!
//! The main thread only needs about a millisecond of CPU per frame. At normal
//! priority, though, it can wait 3–5 ms behind the GPU driver's high-priority
//! kworkers and background work, and then the frame misses vblank and shows
//! up as a small, random stutter. A low SCHED_RR priority puts it first in
//! line, as KWin and Mutter do. This needs CAP_SYS_NICE, given with
//! `setcap cap_sys_nice+ep /usr/bin/compositor`. Without it the compositor
//! stays at normal priority and says so in the log.

/// Low on purpose: above every normal task, below audio (PipeWire asks for
/// 20 and up) and kernel threads that need to stay responsive.
const PRIORITY: libc::c_int = 2;

/// A backstop against a runaway loop: a thread at real-time priority that has
/// used this much CPU without blocking gets SIGXCPU, so the session ends
/// instead of the desktop freezing. A busy frame comes nowhere near it.
const RTTIME_SOFT_US: libc::rlim_t = 2_000_000;
const RTTIME_HARD_US: libc::rlim_t = 3_000_000;

/// Call on the main thread once every helper thread has started.
/// `SCHED_RESET_ON_FORK` means threads started later and the apps the session
/// launches do not inherit the real-time priority.
pub fn raise_main_thread() {
    if std::env::var_os("CROWN_NO_REALTIME").is_some() {
        tracing::info!("real-time scheduling turned off by CROWN_NO_REALTIME");
        return;
    }
    let limit = libc::rlimit {
        rlim_cur: RTTIME_SOFT_US,
        rlim_max: RTTIME_HARD_US,
    };
    // Safety: plain syscalls on this thread with valid, initialised arguments.
    unsafe {
        if libc::setrlimit(libc::RLIMIT_RTTIME, &limit) != 0 {
            tracing::warn!(
                err = %std::io::Error::last_os_error(),
                "cannot cap real-time CPU time, staying at normal priority"
            );
            return;
        }
        let param = libc::sched_param {
            sched_priority: PRIORITY,
        };
        if libc::sched_setscheduler(0, libc::SCHED_RR | libc::SCHED_RESET_ON_FORK, &param) != 0 {
            tracing::warn!(
                err = %std::io::Error::last_os_error(),
                "cannot raise the main thread to real-time priority; frames may wait behind \
                 other work (grant it with: setcap cap_sys_nice+ep on the compositor binary)"
            );
            return;
        }
    }
    tracing::info!(
        priority = PRIORITY,
        "main thread runs at real-time priority (SCHED_RR)"
    );
}
