//! eBPF support shared by collectors: capability/precondition checks and kernel BTF, per-CPU
//! timing of kernel functions, and BPF program run time.

pub mod bpf_run_time;
pub mod irq_time;
pub mod preconditions;

use anyhow::{anyhow, Result};
use aya::programs::Program;
use aya::Ebpf;

/// The program named `name` in `ebpf`, or an error if the object has none.
pub fn program<'a>(ebpf: &'a mut Ebpf, name: &str) -> Result<&'a mut Program> {
    ebpf.program_mut(name)
        .ok_or_else(|| anyhow!("{name} missing from eBPF object"))
}
