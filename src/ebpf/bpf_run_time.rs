//! Run time of APerf's own BPF programs. Each BPF object adds the run time of its programs to its
//! APERF_RUN_NS map (`programs/aperf_run_time.h`), so nothing host-wide, such as the kernel's BPF
//! runtime stats, needs to be enabled.

use anyhow::{anyhow, Result};
use aya::maps::{MapData, PerCpuArray};
use aya::Ebpf;
use log::warn;
use std::sync::Mutex;

/// A loaded BPF object's APERF_RUN_NS map, kept open so its run time stays readable after its
/// programs are unloaded.
struct RunNsMap {
    name: String,
    map: PerCpuArray<MapData, u64>,
    /// The run time at the last read that succeeded.
    last_ns: u64,
}

static RUN_NS_MAPS: Mutex<Vec<RunNsMap>> = Mutex::new(Vec::new());

/// Count the run time of the programs of `ebpf` as APerf's, under `name`.
pub fn register(ebpf: &mut Ebpf, name: &str) -> Result<()> {
    let map = ebpf
        .take_map("APERF_RUN_NS")
        .ok_or_else(|| anyhow!("APERF_RUN_NS missing from eBPF object"))?;
    let map = PerCpuArray::try_from(map)?;
    RUN_NS_MAPS.lock().unwrap().push(RunNsMap {
        name: name.to_string(),
        map,
        last_ns: 0,
    });
    Ok(())
}

/// The name of each registered BPF object and the ns its programs have run, summed over all CPUs.
/// An object whose run time cannot be read reports its last read run time, so that a sum over the
/// objects never goes down.
pub fn run_time_ns() -> Vec<(String, u64)> {
    RUN_NS_MAPS
        .lock()
        .unwrap()
        .iter_mut()
        .map(|run_ns| {
            match run_ns.map.get(&0, 0) {
                Ok(values) => run_ns.last_ns = values.iter().sum(),
                Err(e) => warn!("Cannot read the BPF run time of {}: {e}", run_ns.name),
            }
            (run_ns.name.clone(), run_ns.last_ns)
        })
        .collect()
}
