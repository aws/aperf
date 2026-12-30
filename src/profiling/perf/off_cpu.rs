#![cfg(target_os = "linux")]
//! Off-CPU half of the perf profile collector: loads and attaches the eBPF
//! program, runs a process that drains the COUNTS map every second into the
//! on-disk event stream, and reads the stacks and counters at stop. Events are
//! symbolized later, in `parser.rs`, during the chronological replay of perf.data.

use crate::data::common::utils::get_sub_process_duration_seconds;
use crate::data::TimeEnum;
use crate::data_collection::InitParams;
use crate::ebpf::{preconditions, EbpfProgram};
use crate::profiling::block_width_ms;
use crate::profiling::perf::clock_ns;
use crate::{register_sub_process_pid, PDError};
use anyhow::{ensure, Result};
use aya::maps::{HashMap as AyaHashMap, PerCpuArray, StackTraceMap};
use log::{debug, error, warn};
use nix::sys::prctl;
use nix::sys::signal::{self, SigSet, Signal};
use nix::sys::time::TimeSpec;
use nix::sys::wait::{waitpid, WaitStatus};
use nix::unistd::{fork, getpid, getppid, ForkResult, Pid};
use std::collections::HashMap;
use std::fs;
use std::io::{BufReader, Read, Write};
use std::mem::{offset_of, size_of, size_of_val};
use std::os::unix::fs::OpenOptionsExt;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Profile only this process (tgid); 0 profiles all processes.
const OFF_CPU_TARGET_TGID: u32 = 0;
/// Ignore off-CPU stretches (switch-out to switch-in) shorter than this; 0 keeps them all.
const OFF_CPU_MIN_BLOCK_NS: u64 = 0;
/// Keep the program running this long past the planned end, since work after the load (static
/// data, a later prepare) delays the collection; stop() cuts at the real collection end.
const OFF_CPU_STOP_BUFFER_S: u64 = 3;
/// How often the process drains the maps in the eBPF program.
const OFF_CPU_DRAIN_INTERVAL: Duration = Duration::from_secs(1);

// Indices into the per-CPU `OFF_CPU_STATS` map, mirroring `OFF_CPU_STAT_*` in `off_cpu.h`.
pub const OFF_CPU_STAT_START_UPDATE_FAILED: u32 = 0;
pub const OFF_CPU_STAT_COUNTS_UPDATE_FAILED: u32 = 1;
pub const OFF_CPU_STAT_KSTACK_FAILED: u32 = 2;
pub const OFF_CPU_STAT_KSTACK_COLLISION: u32 = 3;
pub const OFF_CPU_STAT_USTACK_FAILED: u32 = 4;
pub const OFF_CPU_STAT_USTACK_COLLISION: u32 = 5;
pub const OFF_CPU_STAT_SWITCHES_TOTAL: u32 = 6;
pub const OFF_CPU_STAT_EVENTS_TOTAL: u32 = 7;
pub const OFF_CPU_STAT_TOTAL_NS: u32 = 8;
pub const OFF_CPU_STAT_KSTACK_COLLISION_NS: u32 = 9;
pub const OFF_CPU_STAT_KSTACK_FAILED_NS: u32 = 10;
pub const OFF_CPU_STAT_USTACK_COLLISION_NS: u32 = 11;
pub const OFF_CPU_STAT_USTACK_FAILED_NS: u32 = 12;
pub const OFF_CPU_STAT_USTACK_KTHREAD: u32 = 21;
pub const OFF_CPU_STAT_USTACK_KTHREAD_NS: u32 = 22;
pub const OFF_CPU_STAT_RUNNABLE: u32 = 23;

/// Off-CPU block-duration bands (counts), mirror of `OFF_CPU_STAT_BLOCK_*` in `off_cpu.h`; emitted
/// to pick a minimum block time to ignore.
const OFF_CPU_BLOCK_BANDS: [(&str, u32); 8] = [
    ("BLOCK_LT_10US", 20),
    ("BLOCK_LT_100US", 13),
    ("BLOCK_LT_1MS", 14),
    ("BLOCK_LT_10MS", 15),
    ("BLOCK_LT_100MS", 16),
    ("BLOCK_LT_1S", 17),
    ("BLOCK_LT_10S", 18),
    ("BLOCK_GE_10S", 19),
];

/// Userspace mirror of `struct off_cpu_key` in `ebpf/programs/off_cpu.h`; its `_Static_assert`s
/// pin the C layout and the asserts below pin this one.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct OffCpuKey {
    pub pid: u32,
    pub comm: [u8; 16],
    pub mid_buckets: u32,
    pub kstack_id: i64,
    pub ustack_id: i64,
    pub bucket: u64,
}

const _: () = assert!(size_of::<OffCpuKey>() == 48);
const _: () = assert!(offset_of!(OffCpuKey, kstack_id) == 24);

unsafe impl aya::Pod for OffCpuKey {}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct OffCpuValue {
    pub switch_in_ns: u64,
    pub head_ns: u64,
    pub mid_ns: u64,
    pub tail_ns: u64,
}

unsafe impl aya::Pod for OffCpuValue {}

/// One COUNTS entry (off-CPU time summed per key), or one thread still off-CPU at finish, written
/// to the per-run events file and symbolized at finish against the resolver state at switch-in.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct OffCpuEvent {
    pub key: OffCpuKey,
    pub value: OffCpuValue,
}

const _: () = assert!(size_of::<OffCpuEvent>() == 80);

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct OffCpuStart {
    pub ts_ns: u64,
    pub tgid: u32,
    pub kstack_miss: u8,
    pub ustack_miss: u8,
    _pad: u16,
    pub kstack_id: i64,
    pub ustack_id: i64,
    pub comm: [u8; 16],
}

const _: () = assert!(size_of::<OffCpuStart>() == 48);

unsafe impl aya::Pod for OffCpuStart {}

/// What stop hands back: the off-CPU start, its bucket grid, both stack maps, and the
/// counters.
pub struct OffCpuCapture {
    pub start_time_ms: i64,
    pub block_width_ms: u64,
    pub epoch_offset_ns: u64,
    pub kstacks: HashMap<u32, Vec<u64>>,
    pub ustacks: HashMap<u32, Vec<u64>>,
    pub stats: Vec<(&'static str, u64)>,
}

/// The off-CPU half of the merged perf collector: holds the eBPF handle and the events file, runs
/// the drain process while recording, and reads the stacks and counters at stop.
#[derive(Debug)]
pub struct OffCpuProfiler {
    program: EbpfProgram,
    events_file: fs::File,
    drain_process: Option<Pid>,
    bucket_ns: u64,
    stop_at_ns: u64,
    epoch_offset_ns: u64,
    start_time_ms: i64,
}

impl OffCpuProfiler {
    /// Load and attach the eBPF program, and start the drain process.
    pub fn start(init_params: &InitParams) -> Result<Self> {
        if !init_params.ebpf_enabled {
            return Err(PDError::DependencyError(
                "Off-CPU eBPF profiling cannot run (eBPF collection disabled); drop --profile-off-cpu to profile on-CPU only"
                    .to_string(),
            )
            .into());
        }
        preconditions::warn_if_kallsyms_hidden();

        // Off-CPU events have no rate limit, so buckets below 100 ms would store too many stacks.
        let bucket_ns = block_width_ms(init_params).max(100) * 1_000_000;
        let stop_at_ns = clock_ns(libc::CLOCK_MONOTONIC).saturating_add(
            (get_sub_process_duration_seconds(init_params) + OFF_CPU_STOP_BUFFER_S)
                .saturating_mul(1_000_000_000),
        );
        let epoch_offset_ns =
            clock_ns(libc::CLOCK_REALTIME).saturating_sub(clock_ns(libc::CLOCK_MONOTONIC));

        let loaded = EbpfProgram::from_file("off_cpu")
            .override_global("target_tgid", OFF_CPU_TARGET_TGID)
            .override_global("min_block_ns", OFF_CPU_MIN_BLOCK_NS)
            .override_global("stop_at_ns", stop_at_ns)
            .override_global("bucket_ns", bucket_ns)
            .override_global("epoch_offset_ns", epoch_offset_ns)
            .create()
            .and_then(|mut program| {
                program.load_btf_tracepoint_function("aperf_off_cpu", "sched_switch")?;
                Ok(program)
            });

        let mut program = match loaded {
            Ok(program) => program,
            Err(e) => {
                debug!("Off-CPU eBPF load error: {e:?}");
                let summary = format!("{e:#}");
                let eperm = e.chain().any(|cause| {
                    cause
                        .downcast_ref::<std::io::Error>()
                        .is_some_and(|io| io.raw_os_error() == Some(libc::EPERM))
                });
                let hint = match preconditions::memlock_hint() {
                    Some(hint) if eperm => format!("; {hint}"),
                    _ => String::new(),
                };
                return Err(PDError::DependencyError(format!(
                    "Off-CPU eBPF profiling cannot run (load failed): {}{hint}; drop --profile-off-cpu to profile on-CPU only",
                    summary.lines().next().unwrap_or_default()
                ))
                .into());
            }
        };

        let attach_failed = |e: anyhow::Error| -> anyhow::Error {
            PDError::DependencyError(format!(
                "Off-CPU eBPF profiling cannot run (attach failed): {e:#}; drop --profile-off-cpu to profile on-CPU only"
            ))
            .into()
        };
        let events_file = fs::OpenOptions::new()
            .append(true)
            .create(true)
            .mode(0o600)
            .open(events_file_path(&init_params.run_data_dir))
            .map_err(|e| attach_failed(e.into()))?;

        let start_time_ms = (clock_ns(libc::CLOCK_REALTIME) / 1_000_000) as i64;
        program
            .attach_function("aperf_off_cpu")
            .map_err(attach_failed)?;
        debug!("Off-CPU eBPF profiling attached to sched:sched_switch.");

        let mut profiler = OffCpuProfiler {
            program,
            events_file,
            drain_process: None,
            bucket_ns,
            stop_at_ns,
            epoch_offset_ns,
            start_time_ms,
        };
        profiler.start_drain_process().map_err(attach_failed)?;
        Ok(profiler)
    }

    /// Fork the process that drains the COUNTS map with constant intervals during collection.
    fn start_drain_process(&mut self) -> Result<()> {
        let aperf = getpid();
        match unsafe { fork() }? {
            ForkResult::Parent { child } => {
                register_sub_process_pid(child.as_raw() as u32);
                self.drain_process = Some(child);
                Ok(())
            }
            ForkResult::Child => {
                let result = catch_unwind(AssertUnwindSafe(|| self.drain_until_stopped(aperf)));
                if let Ok(Err(e)) = &result {
                    error!("Off-CPU drain process failed: {e:?}");
                }
                let failed = !matches!(result, Ok(Ok(())));
                unsafe { libc::_exit(failed.into()) }
            }
        }
    }

    /// Drain every interval until stop() sends SIGTERM. Only run by the drain process.
    fn drain_until_stopped(&mut self, aperf: Pid) -> Result<()> {
        prctl::set_name(c"aperf_off_cpu")?;
        // Blocked, so that no signal interrupts a drain and Ctrl-C is left to APerf.
        SigSet::all().thread_block()?;
        let mut stop_signal = SigSet::empty();
        stop_signal.add(Signal::SIGTERM);
        // Also stop when APerf dies.
        prctl::set_pdeathsig(Signal::SIGTERM)?;
        ensure!(getppid() == aperf, "APerf has already exited");

        let mut next_drain = Instant::now() + OFF_CPU_DRAIN_INTERVAL;
        loop {
            let timeout = TimeSpec::from(next_drain.saturating_duration_since(Instant::now()));
            let signal = unsafe {
                libc::sigtimedwait(stop_signal.as_ref(), std::ptr::null_mut(), timeout.as_ref())
            };
            if signal == libc::SIGTERM {
                break;
            }

            // The kernel only writes the current bucket, so drain two behind to avoid racing an in-flight update.
            let cutoff = ((clock_ns(libc::CLOCK_MONOTONIC) + self.epoch_offset_ns)
                / self.bucket_ns)
                .saturating_sub(2);
            if let Err(e) = self
                .drain_counts(cutoff)
                .and_then(|drained| self.write_events(drained))
            {
                debug!("Off-CPU drain failed this tick: {e:?}");
            }

            next_drain = (next_drain + OFF_CPU_DRAIN_INTERVAL).max(Instant::now());
        }

        Ok(())
    }

    /// Stop the drain process, detach, drain the remaining COUNTS entries, and close threads still
    /// off-CPU.
    pub fn stop(&mut self, init_params: &InitParams) -> Result<OffCpuCapture> {
        if let Some(pid) = self.drain_process.take() {
            signal::kill(pid, Signal::SIGTERM)?;
            let status = waitpid(pid, None)?;
            if !matches!(status, WaitStatus::Exited(_, 0)) {
                warn!("The off-CPU drain process ended early, so the off-CPU profile may be incomplete: {status:?}");
                // It may have died in the middle of a write, so cut the partial event.
                let size = self.events_file.metadata()?.len();
                self.events_file
                    .set_len(size - size % size_of::<OffCpuEvent>() as u64)?;
            }
        }

        let _ = self.program.unload_function("aperf_off_cpu");

        // End at the real collection end, on the kernel's clock. The program stops at stop_at_ns,
        // so a START entry may belong to a thread that woke after it.
        let end_ns = match init_params.collection_end {
            Some(TimeEnum::DateTime(end)) => (end.timestamp_nanos_opt().unwrap_or_default() as u64)
                .saturating_sub(self.epoch_offset_ns),
            _ => clock_ns(libc::CLOCK_MONOTONIC),
        }
        .min(self.stop_at_ns);
        let mut drained = self.drain_counts(u64::MAX).unwrap_or_else(|e| {
            debug!("Off-CPU final drain failed: {e:?}");
            Vec::new()
        });
        let (mut unfinished, mut unfinished_ns) = (0, 0);
        if let Ok(start) = self
            .program
            .get_map::<AyaHashMap<_, u32, OffCpuStart>>("START")
        {
            let end_epoch_ns = end_ns + self.epoch_offset_ns;
            for (_, s) in start.iter().flatten() {
                let off_cpu_ns = end_ns.saturating_sub(s.ts_ns);
                unfinished += 1;
                // Blocked after the collection ended.
                if off_cpu_ns == 0 {
                    continue;
                }
                unfinished_ns += off_cpu_ns;
                let (mid_buckets, head_ns, mid_ns, tail_ns) =
                    split_off_cpu_stretch_by_bucket(end_epoch_ns, off_cpu_ns, self.bucket_ns);
                drained.push(OffCpuEvent {
                    key: OffCpuKey {
                        pid: s.tgid,
                        comm: s.comm,
                        mid_buckets,
                        kstack_id: s.kstack_id,
                        ustack_id: s.ustack_id,
                        bucket: end_epoch_ns / self.bucket_ns,
                    },
                    value: OffCpuValue {
                        switch_in_ns: end_ns,
                        head_ns,
                        mid_ns,
                        tail_ns,
                    },
                });
            }
        }
        if let Err(e) = self.write_events(drained) {
            debug!("Off-CPU final event write failed: {e:?}");
        }

        // Stack ids are stable (no REUSE_STACKID), so one dump at stop resolves every event's ids.
        let dump_stacks = |name: &str| -> HashMap<u32, Vec<u64>> {
            self.program
                .get_map::<StackTraceMap<_>>(name)
                .ok()
                .map(|stacks| {
                    stacks
                        .iter()
                        .filter_map(Result::ok)
                        .map(|(id, trace)| {
                            (id, trace.frames().iter().map(|frame| frame.ip).collect())
                        })
                        .collect()
                })
                .unwrap_or_default()
        };
        let kstacks = dump_stacks("KSTACK_TRACES");
        let ustacks = dump_stacks("USTACK_TRACES");

        let stats = self
            .program
            .get_map::<PerCpuArray<_, u64>>("OFF_CPU_STATS")
            .ok();
        let stat = |idx: u32| -> u64 {
            stats
                .as_ref()
                .and_then(|map| map.get(&idx, 0).ok())
                .map_or(0, |values| values.iter().sum())
        };
        let mut counters = vec![
            (
                "START_UPDATE_FAILED",
                stat(OFF_CPU_STAT_START_UPDATE_FAILED),
            ),
            (
                "COUNTS_UPDATE_FAILED",
                stat(OFF_CPU_STAT_COUNTS_UPDATE_FAILED),
            ),
            ("KSTACK_FAILED", stat(OFF_CPU_STAT_KSTACK_FAILED)),
            ("KSTACK_COLLISION", stat(OFF_CPU_STAT_KSTACK_COLLISION)),
            ("USTACK_FAILED", stat(OFF_CPU_STAT_USTACK_FAILED)),
            ("USTACK_COLLISION", stat(OFF_CPU_STAT_USTACK_COLLISION)),
            ("USTACK_KTHREAD", stat(OFF_CPU_STAT_USTACK_KTHREAD)),
            ("SWITCHES_TOTAL", stat(OFF_CPU_STAT_SWITCHES_TOTAL)),
            ("RUNNABLE", stat(OFF_CPU_STAT_RUNNABLE)),
            ("EVENTS_TOTAL", stat(OFF_CPU_STAT_EVENTS_TOTAL)),
            ("UNFINISHED", unfinished),
            ("KSTACK_TRACES_OCCUPANCY", kstacks.len() as u64),
            ("USTACK_TRACES_OCCUPANCY", ustacks.len() as u64),
            ("TOTAL_US", stat(OFF_CPU_STAT_TOTAL_NS) / 1000),
            ("UNFINISHED_US", unfinished_ns / 1000),
            (
                "KSTACK_COLLISION_US",
                stat(OFF_CPU_STAT_KSTACK_COLLISION_NS) / 1000,
            ),
            (
                "KSTACK_FAILED_US",
                stat(OFF_CPU_STAT_KSTACK_FAILED_NS) / 1000,
            ),
            (
                "USTACK_COLLISION_US",
                stat(OFF_CPU_STAT_USTACK_COLLISION_NS) / 1000,
            ),
            (
                "USTACK_FAILED_US",
                stat(OFF_CPU_STAT_USTACK_FAILED_NS) / 1000,
            ),
            (
                "USTACK_KTHREAD_US",
                stat(OFF_CPU_STAT_USTACK_KTHREAD_NS) / 1000,
            ),
        ];
        for (name, idx) in OFF_CPU_BLOCK_BANDS {
            let count = stat(idx);
            if count > 0 {
                counters.push((name, count));
            }
        }
        Ok(OffCpuCapture {
            start_time_ms: self.start_time_ms,
            block_width_ms: self.bucket_ns / 1_000_000,
            epoch_offset_ns: self.epoch_offset_ns,
            kstacks,
            ustacks,
            stats: counters,
        })
    }

    /// Drain and return COUNTS entries up through `drain_through_bucket`. Callers stay two
    /// buckets behind while attached: get+remove isn't atomic with the kernel's lookup+add, which can
    /// outlive its bucket.
    fn drain_counts(&mut self, drain_through_bucket: u64) -> Result<Vec<OffCpuEvent>> {
        let mut counts: AyaHashMap<_, OffCpuKey, OffCpuValue> =
            self.program.get_map_mut("COUNTS")?;
        let keys: Vec<OffCpuKey> = counts.keys().flatten().collect();
        let mut drained = Vec::new();
        for key in keys {
            if key.bucket > drain_through_bucket {
                continue;
            }
            if let Ok(value) = counts.get(&key, 0) {
                let _ = counts.remove(&key);
                drained.push(OffCpuEvent { key, value });
            }
        }
        Ok(drained)
    }

    fn write_events(&mut self, mut events: Vec<OffCpuEvent>) -> Result<()> {
        // Each drain window is disjoint from the next, so sorting per drain keeps the whole file
        // globally switch_in_ns-ordered for the streaming interleave at finish.
        events.sort_by_key(|event| event.value.switch_in_ns);
        self.events_file.write_all(unsafe {
            std::slice::from_raw_parts(events.as_ptr().cast(), size_of_val(events.as_slice()))
        })?;
        Ok(())
    }
}

pub fn events_file_path(run_data_dir: &Path) -> PathBuf {
    run_data_dir.join("off_cpu_events")
}

/// Stream the per-run events file back as an iterator, so finish can interleave
/// events without buffering the whole file in memory.
pub fn read_events(events_path: &Path) -> impl Iterator<Item = OffCpuEvent> {
    let mut reader = fs::File::open(events_path).ok().map(BufReader::new);
    std::iter::from_fn(move || {
        let mut bytes = [0u8; size_of::<OffCpuEvent>()];
        reader.as_mut()?.read_exact(&mut bytes).ok()?;
        Some(unsafe { std::ptr::read_unaligned(bytes.as_ptr().cast()) })
    })
}

/// Splits one off-CPU stretch ending at `wake_epoch_ns` the way the kernel does: the buckets fully
/// covered between its first and wake-up buckets, and its time in the first bucket (0 if it
/// touched only one), in those middle buckets, and in the wake-up bucket.
fn split_off_cpu_stretch_by_bucket(
    wake_epoch_ns: u64,
    off_cpu_ns: u64,
    bucket_ns: u64,
) -> (u32, u64, u64, u64) {
    let in_bucket_ns = wake_epoch_ns % bucket_ns;
    if off_cpu_ns <= in_bucket_ns {
        return (0, 0, 0, off_cpu_ns);
    }
    let head_ns = off_cpu_ns - in_bucket_ns;
    if head_ns <= bucket_ns {
        return (0, head_ns, 0, in_bucket_ns);
    }
    let mid_buckets = (head_ns - 1) / bucket_ns;
    let mid_ns = mid_buckets * bucket_ns;
    (mid_buckets as u32, head_ns - mid_ns, mid_ns, in_bucket_ns)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_split_off_cpu_stretch_by_bucket() {
        let ns_per_ms = 1_000_000;
        // (wake-up, off-CPU ms) -> (middle buckets, head ms, mid ms, tail ms), 100 ms buckets.
        for (wake, delta, want) in [
            (80, 60, (0, 0, 0, 60)),
            (170, 120, (0, 50, 0, 70)),
            (210, 80, (0, 70, 0, 10)),
            (240, 150, (1, 10, 100, 40)),
            (260, 250, (1, 90, 100, 60)),
            (300, 100, (0, 100, 0, 0)),
            (300, 200, (1, 100, 100, 0)),
            (301, 102, (1, 1, 100, 1)),
            (350, 340, (2, 90, 200, 50)),
        ] {
            let (mid_buckets, head_ns, mid_ns, tail_ns) = split_off_cpu_stretch_by_bucket(
                wake * ns_per_ms,
                delta * ns_per_ms,
                100 * ns_per_ms,
            );
            assert_eq!(
                (
                    mid_buckets,
                    head_ns / ns_per_ms,
                    mid_ns / ns_per_ms,
                    tail_ns / ns_per_ms
                ),
                want,
                "wake {wake} delta {delta}"
            );
        }
    }
}
