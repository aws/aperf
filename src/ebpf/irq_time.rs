//! Times the kernel functions a collector names, per CPU, with eBPF entry and exit probes. Meant
//! for functions that run in interrupt context, which neither a process's CPU time nor a cpu-clock
//! profile can see.

use crate::data::common::utils::{hardirq_time_accounted, own_tgid_and_pidns};
use crate::ebpf::EbpfProgram;
use anyhow::{anyhow, Context, Result};
use aya::maps::PerCpuArray;
use log::{debug, warn};

/// Userspace mirror of `struct probe_acc` in `ebpf/programs/irq_time.h`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
struct ProbeAcc {
    start_ns: u64,
    total_ns: u64,
}

const _: () = assert!(std::mem::size_of::<ProbeAcc>() == 16);

unsafe impl aya::Pod for ProbeAcc {}

/// Every timed function must run with IRQs off, since the probes keep one start timestamp per CPU.
#[derive(Debug)]
pub struct IrqTimeProbes {
    /// The tgid and pid namespace whose calls are left out, or zeros to time every call.
    exclusion: (u32, u64, u64),
    /// Each timed function and the program timing it.
    functions: Vec<(String, EbpfProgram)>,
}

impl IrqTimeProbes {
    /// No function is timed yet. The caller checks the run has eBPF permission.
    pub fn new() -> Result<Self> {
        // Calls while a thread of this process runs are already part of its CPU time, unless the
        // kernel accounts hardirq time separately.
        let exclusion = match hardirq_time_accounted() {
            true => (0, 0, 0),
            false => own_tgid_and_pidns()?,
        };
        Ok(Self {
            exclusion,
            functions: Vec::new(),
        })
    }

    /// Also time the kernel function `function` if fentry can attach to it.
    pub fn attach(mut self, function: &str) -> Self {
        if let Err(e) = self.try_attach(function, false) {
            debug!("Not timing {function}: {e:#}");
        }
        self
    }

    /// Also time the kernel function `function`, with kprobes if fentry cannot attach. Only for
    /// functions called rarely, since kprobes cost microseconds per call.
    pub fn attach_with_kprobe_fallback(mut self, function: &str) -> Self {
        if let Err(e) = self.try_attach(function, true) {
            debug!("Not timing {function}: {e:#}");
        }
        self
    }

    fn try_attach(&mut self, function: &str, fallback_to_kprobe: bool) -> Result<()> {
        let (exclude_tgid, pidns_dev, pidns_ino) = self.exclusion;

        let mut program = EbpfProgram::from_file("irq_time")
            .override_global("exclude_tgid", exclude_tgid)
            .override_global("pidns_dev", pidns_dev)
            .override_global("pidns_ino", pidns_ino)
            .create()?;

        // Each attempt attaches the exit before the entry, so an entry never leaves a start that no
        // exit clears.
        let fentry_fexit = program
            .load_fexit_function("aperf_fexit", function)
            .and_then(|()| program.load_fentry_function("aperf_fentry", function))
            .and_then(|()| program.attach_function("aperf_fexit"))
            .and_then(|()| program.attach_function("aperf_fentry"));

        if let Err(fentry_fexit_error) = fentry_fexit {
            if !fallback_to_kprobe {
                warn!("Not timing {function}: fentry/fexit is unavailable ({fentry_fexit_error:#}), and kprobes cost too much at its call rate");
                return Err(fentry_fexit_error);
            }
            // In case the previous attempt loaded anything
            let _ = program.unload_function("aperf_fexit");
            let _ = program.unload_function("aperf_fentry");

            program
                .load_kprobe_function("aperf_kretprobe", function)
                .and_then(|()| program.load_kprobe_function("aperf_kprobe", function))
                .and_then(|()| program.attach_function("aperf_kretprobe"))
                .and_then(|()| program.attach_function("aperf_kprobe"))
                .map_err(|kprobe_error| {
                    anyhow!("fentry/fexit: {fentry_fexit_error:#}; kprobe: {kprobe_error:#}")
                })?;

            warn!("Timing {function} with kprobes, which cost more per call, since fentry/fexit is unavailable: {fentry_fexit_error:#}");
        }

        // Check its time can be read.
        total_ns(&program)?;

        self.functions.push((function.to_string(), program));
        Ok(())
    }

    pub fn is_empty(&self) -> bool {
        self.functions.is_empty()
    }

    /// Each function's name and the ns it has run since attach, summed over all CPUs. A function
    /// whose time cannot be read is left out.
    pub fn read(&self) -> Vec<(String, u64)> {
        let mut function_ns = Vec::new();
        for (name, program) in &self.functions {
            match total_ns(program) {
                Ok(total_ns) => function_ns.push((name.clone(), total_ns)),
                Err(e) => warn!("Cannot read the time of {name}: {e:#}"),
            }
        }
        function_ns
    }
}

/// The ns the function an instance of the program times has run, summed over all CPUs.
fn total_ns(program: &EbpfProgram) -> Result<u64> {
    let acc: PerCpuArray<_, ProbeAcc> = program.get_map("IRQ_TIME_ACC")?;
    let values = acc.get(&0, 0).context("cannot read IRQ_TIME_ACC")?;
    Ok(values.iter().map(|acc| acc.total_ns).sum())
}
