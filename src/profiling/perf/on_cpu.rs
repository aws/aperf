use crate::computations::version::Version;
use crate::data::common::utils::get_sub_process_duration_seconds;
use crate::data_collection::InitParams;
use crate::{run_command, run_command_and_wait, PDError};
use anyhow::Result;
use chrono::Utc;
use log::{debug, warn};
use nix::sys::signal::{self, Signal};
use nix::unistd::{self, Pid};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};

#[derive(Debug)]
pub struct OnCpuProfiler {
    child: Child,
    start_time_ms: i64,
}

impl OnCpuProfiler {
    pub fn start(init_params: &InitParams) -> Result<Self> {
        warn_if_restricted()?;

        let frequency = init_params.perf_frequency.to_string();
        let raw_data_path = raw_data_path(&init_params.run_data_dir);
        let raw_data_path = raw_data_path.to_string_lossy();
        let duration_s = get_sub_process_duration_seconds(init_params).to_string();
        let mut args = vec![
            "record",
            "-a",
            "-q",
            "-g",
            "-k",
            "1",
            "-F",
            &frequency,
            "-e",
            "cpu-clock:pppH",
            "-o",
            &raw_data_path,
        ];

        // Build-IDs go in the mmap records, so perf skips its exit pass over the profile and no
        // longer copies binaries to ~/.debug, which significantly reduces finish stage time.
        let build_id_mmap = supports_build_id_mmap();
        if build_id_mmap {
            args.extend(["--buildid-mmap", "--no-buildid-cache"]);
        }

        args.extend(["--", "sleep", &duration_s]);

        let start_time_ms = Utc::now().timestamp_millis();
        let child = run_command("perf", args, Stdio::null(), Stdio::inherit()).map_err(|e| {
            PDError::DependencyError(format!("Skipping Perf profile collection due to: {e}"))
        })?;
        debug!("Recording Perf profiling data (--buildid-mmap: {build_id_mmap}).");
        Ok(OnCpuProfiler {
            child,
            start_time_ms,
        })
    }

    pub fn start_time_ms(&self) -> i64 {
        self.start_time_ms
    }

    pub fn stop(&mut self, signal: Signal) -> Result<()> {
        signal::kill(Pid::from_raw(self.child.id() as i32), signal)?;
        debug!("Waiting for perf profile collection to complete...");
        self.child.wait()?;
        debug!("'perf record' executed successfully.");
        Ok(())
    }
}

pub fn raw_data_path(run_data_dir: &Path) -> PathBuf {
    run_data_dir.join("raw_perf_cpu_profile")
}

fn supports_build_id_mmap() -> bool {
    // Both the kernel and perf needs to be at least 5.12 to record Build-IDs in mmap records.
    let minimum = "5.12";
    Version::current_kernel().at_least(minimum)
        && run_command_and_wait("perf", ["--version"], "perf", None).is_ok_and(|output| {
            output.status.success()
                && String::from_utf8_lossy(&output.stdout)
                    .trim()
                    .strip_prefix("perf version ")
                    .is_some_and(|version| Version::new(version).at_least(minimum))
        })
}

/// Warn about the kernel settings that keep a non-root `perf record` from CPU events or kernel
/// symbols.
fn warn_if_restricted() -> Result<()> {
    if unistd::geteuid().is_root() {
        return Ok(());
    }

    //  Check kernel.perf_event_paranoid
    // -1: Allow use of almost all events by all users (mmap perf_event_open for hotline)
    //  0: Allow CPU event Data
    //          Disallow ftrace function tracepoint by users without CAP_SYS_ADMIN
    //          Disallow raw tracepoint access by users without CAP_SYS_ADMIN
    //  1: Allow Kernel Profiling (perf will fail, but generate 0 byte perf.data)
    //          Disallow CPU event access by users without CAP_SYS_ADMIN
    //  2: Disallow everything (perf will fail, but generate 0 byte perf.data)
    //          Disallow kernel profiling by users without CAP_SYS_ADMIN
    let paranoid_value = fs::read_to_string("/proc/sys/kernel/perf_event_paranoid")?
        .trim()
        .parse::<i32>()
        .unwrap_or(4);
    if paranoid_value > 0 {
        warn!("kernel.perf_event_paranoid is not <=0, which disallows access to CPU event data. Run `sudo sysctl -w kernel.perf_event_paranoid=-1`");
    }

    //  Check kernel.kptr_restrict
    //  0: the address is hashed before printing. (This is the equivalent to %p.)
    //  1: (symbols skewed if not root) kernel pointers replaced with 0's unless the user has CAP_SYSLOG.
    //  2: (symbols may be skewed, perf may fail even with root on older perf) kernel pointers replaced with 0's regardless of privileges.
    let kptr_value = fs::read_to_string("/proc/sys/kernel/kptr_restrict")?
        .trim()
        .parse::<i32>()
        .unwrap_or(-1);
    if kptr_value > 0 {
        warn!("kernel.kptr_restrict is not 0, which may result in missing kernel symbols. Run `sudo sysctl -w kernel.kptr_restrict=0`");
    }
    Ok(())
}
