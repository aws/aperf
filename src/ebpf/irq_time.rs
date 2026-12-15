//! Times the kernel functions a collector names, per CPU, with eBPF entry and exit probes. Meant
//! for functions that run in interrupt context, which neither a process's CPU time nor a cpu-clock
//! profile can see.

use crate::data::common::utils::{hardirq_time_accounted, own_tgid_and_pidns};
use crate::ebpf::{bpf_run_time, preconditions, program};
use anyhow::{anyhow, bail, Result};
use aya::maps::PerCpuArray;
use aya::programs::{KProbe, Program};
use aya::{Btf, Ebpf, EbpfLoader};
use log::{debug, warn};

static IRQ_TIME_BPF: &[u8] =
    aya::include_bytes_aligned!(concat!(env!("OUT_DIR"), "/irq_time.bpf.o"));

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
    /// None if the kernel has no BTF, so only kprobes can attach.
    btf: Option<Btf>,
    /// The tgid and pid namespace whose calls are left out, or zeros to time every call.
    exclusion: (u32, u64, u64),
    /// Each timed function and the object timing it.
    functions: Vec<(String, Ebpf)>,
}

impl IrqTimeProbes {
    /// No function is timed yet. Fails without the capabilities to load eBPF.
    pub fn new() -> Result<Self> {
        preconditions::check_capabilities().map_err(|e| anyhow!(e))?;
        let btf = Btf::from_sys_fs()
            .map_err(|e| debug!("Kernel BTF unavailable, so fentry cannot attach: {e}"))
            .ok();
        // Calls while a thread of this process runs are already part of its CPU time, unless the
        // kernel accounts hardirq time separately.
        let exclusion = match hardirq_time_accounted() {
            true => (0, 0, 0),
            false => own_tgid_and_pidns()?,
        };
        Ok(Self {
            btf,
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
        let mut ebpf = attach_function(
            self.btf.as_ref(),
            function,
            fallback_to_kprobe,
            self.exclusion,
        )?;
        // Check its time can be read.
        if total_ns(&ebpf).is_none() {
            bail!("cannot read its time");
        }
        if let Err(e) = bpf_run_time::register(&mut ebpf, function) {
            debug!("Not counting the run time of the probes of {function}: {e:#}");
        }
        self.functions.push((function.to_string(), ebpf));
        Ok(())
    }

    pub fn is_empty(&self) -> bool {
        self.functions.is_empty()
    }

    /// Each function's name and the ns it has run since attach, summed over all CPUs. A function
    /// whose time cannot be read is left out.
    pub fn read(&self) -> Vec<(String, u64)> {
        let mut function_ns = Vec::new();
        for (name, ebpf) in &self.functions {
            match total_ns(ebpf) {
                Some(total_ns) => function_ns.push((name.clone(), total_ns)),
                None => warn!("Cannot read the time of {name}"),
            }
        }
        function_ns
    }
}

/// The ns the function an instance of the program times has run, summed over all CPUs.
fn total_ns(ebpf: &Ebpf) -> Option<u64> {
    let values = ebpf
        .map("IRQ_TIME_ACC")
        .and_then(|map| PerCpuArray::<_, ProbeAcc>::try_from(map).ok())
        .and_then(|map| map.get(&0, 0).ok())?;
    Some(values.iter().map(|acc| acc.total_ns).sum())
}

fn attach_function(
    btf: Option<&Btf>,
    kernel_fn: &str,
    fallback_to_kprobe: bool,
    exclusion: (u32, u64, u64),
) -> Result<Ebpf> {
    let (exclude_tgid, pidns_dev, pidns_ino) = exclusion;
    let load = || {
        EbpfLoader::new()
            .btf(btf)
            .override_global("exclude_tgid", &exclude_tgid, true)
            .override_global("pidns_dev", &pidns_dev, true)
            .override_global("pidns_ino", &pidns_ino, true)
            .load(IRQ_TIME_BPF)
    };
    // Each attempt attaches the exit first, so an entry never leaves a start that no exit clears.
    // A failed attempt drops its object, which unloads whatever program did attach.
    let fentry_fexit_error = match btf {
        Some(btf) => {
            let mut ebpf = load()?;
            let attached =
                attach_programs(&mut ebpf, &["aperf_fexit", "aperf_fentry"], |program| {
                    match program {
                        Program::FEntry(program) => {
                            program.load(kernel_fn, btf)?;
                            program.attach()?;
                        }
                        Program::FExit(program) => {
                            program.load(kernel_fn, btf)?;
                            program.attach()?;
                        }
                        _ => bail!("not an fentry or fexit program"),
                    }
                    Ok(())
                });
            let Err(fentry_fexit_error) = attached else {
                return Ok(ebpf);
            };
            fentry_fexit_error
        }
        None => anyhow!("no kernel BTF"),
    };
    if !fallback_to_kprobe {
        warn!("Not timing {kernel_fn}: fentry/fexit is unavailable ({fentry_fexit_error:#}), and kprobes cost too much at its call rate");
        return Err(fentry_fexit_error);
    }
    let mut ebpf = load()?;
    attach_programs(&mut ebpf, &["aperf_kretprobe", "aperf_kprobe"], |program| {
        let program: &mut KProbe = program.try_into()?;
        program.load()?;
        program.attach(kernel_fn, 0)?;
        Ok(())
    })
    .map_err(|kprobe_error| {
        anyhow!("fentry/fexit: {fentry_fexit_error:#}; kprobe: {kprobe_error:#}")
    })?;
    warn!("Timing {kernel_fn} with kprobes, which cost more per call, since fentry/fexit is unavailable: {fentry_fexit_error:#}");
    Ok(ebpf)
}

/// Load and attach the programs named `names`, in order, with `attach`.
fn attach_programs(
    ebpf: &mut Ebpf,
    names: &[&str],
    mut attach: impl FnMut(&mut Program) -> Result<()>,
) -> Result<()> {
    names
        .iter()
        .try_for_each(|name| attach(program(ebpf, name)?))
}
