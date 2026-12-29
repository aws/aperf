#![cfg(target_os = "linux")]

pub mod off_cpu;
pub mod on_cpu;
pub mod parser;

use std::borrow::Cow;

/// The information of a parsed Perf sample.
#[derive(Default, Debug)]
struct PerfSample<'a> {
    /// The PID that this sample belongs to.
    pid: i32,
    /// The name of the sampled thread.
    thread_name: Cow<'a, str>,
    /// The instruction addresses of the call chain, from leaf to root.
    call_chain: Vec<u64>,
    /// The samples as `(time_ms, count)` from the EPOCH: one with a count of 1 for a Perf
    /// sample, and the off-CPU microseconds of every block an off-CPU event touched.
    samples: Vec<(i64, u64)>,
}

fn clock_ns(clock_id: libc::clockid_t) -> u64 {
    let mut time = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    unsafe { libc::clock_gettime(clock_id, &mut time) };
    (time.tv_sec as u64)
        .saturating_mul(1_000_000_000)
        .saturating_add(time.tv_nsec as u64)
}

// See below constants in https://github.com/torvalds/linux/blob/master/include/uapi/linux/perf_event.h

/// It marks the case in a FORK event, where the child process has already exec'd and should
/// be treated as a regular process.
const PERF_RECORD_MISC_FORK_EXEC: u16 = 0x2000;
/// Sentinel inserted by the kernel into Perf sample callchain to mark that the following
/// are userspace addresses.
const PERF_CONTEXT_USER: u64 = 0xffff_ffff_ffff_fe00;
/// The bound of Perf Context.
const PERF_CONTEXT_MAX: u64 = 0xffff_ffff_ffff_f000;
