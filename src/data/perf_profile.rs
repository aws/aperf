use crate::data::common::data_formats::{AperfData, GraphData, GraphGroup, ProfilingData};
use crate::data::common::utils::copy_graph_and_update_graph_data;
use crate::data::{Data, ProcessData};
use crate::data_processing::ReportParams;
use crate::find_file;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
#[cfg(target_os = "linux")]
use {
    crate::data::CollectData,
    crate::data_collection::InitParams,
    crate::profiling::perf::off_cpu::{self, OffCpuProfiler},
    crate::profiling::perf::on_cpu::{self, OnCpuProfiler},
    crate::profiling::perf::parser::{build_profiling_data, OffCpuInputs, OnCpuInputs},
    log::{error, warn},
    nix::sys::signal::Signal,
    std::str::FromStr,
};

// Dummy struct used to maintain the Data enum order after the flamegraph
// data type was removed. This is to avoid deserialization failure and
// maintain backward compatibility.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct FlamegraphRaw {
    pub data: String,
}
#[cfg(target_os = "linux")]
impl FlamegraphRaw {
    pub fn new() -> Self {
        FlamegraphRaw {
            data: String::new(),
        }
    }
}
#[cfg(target_os = "linux")]
impl CollectData for FlamegraphRaw {
    fn is_static() -> bool {
        true
    }
}

fn perf_profiler_event_output_path(run_data_dir: &PathBuf) -> PathBuf {
    run_data_dir.join("parsed_perf_data.out")
}

fn off_cpu_profiler_event_output_path(run_data_dir: &Path) -> PathBuf {
    run_data_dir.join("parsed_off_cpu_data.out")
}

fn perf_profiler_data_path(run_data_dir: &PathBuf) -> PathBuf {
    run_data_dir.join("perf_profiler_data.json")
}

#[derive(Serialize, Deserialize, Debug)]
pub struct PerfProfileRaw {
    pub data: String,
    #[cfg(target_os = "linux")]
    #[serde(skip)]
    on_cpu_profiler: Option<OnCpuProfiler>,
    #[cfg(target_os = "linux")]
    #[serde(skip)]
    off_cpu_profiler: Option<OffCpuProfiler>,
}

#[cfg(target_os = "linux")]
impl PerfProfileRaw {
    pub fn new() -> Self {
        PerfProfileRaw {
            data: String::new(),
            on_cpu_profiler: None,
            off_cpu_profiler: None,
        }
    }
}

#[cfg(target_os = "linux")]
impl CollectData for PerfProfileRaw {
    fn prepare_data_collector(&mut self, init_params: &InitParams) -> Result<()> {
        // Load before spawning perf, so a load failure is fatal without leaving a perf child.
        if init_params.collect_off_cpu {
            self.off_cpu_profiler = Some(OffCpuProfiler::load(init_params)?);
        }

        let mut on_cpu_profiler = OnCpuProfiler::start(init_params)?;
        if let Some(off_cpu) = self.off_cpu_profiler.as_mut() {
            if let Err(e) = off_cpu.attach(&init_params.run_data_dir) {
                // SIGTERM, not SIGKILL, so perf reaps its sleep child before exiting.
                let _ = on_cpu_profiler.stop(Signal::SIGTERM);
                return Err(e);
            }
        }
        self.on_cpu_profiler = Some(on_cpu_profiler);
        Ok(())
    }

    fn collect_data(&mut self, _init_params: &InitParams) -> Result<()> {
        if let Some(off_cpu) = self.off_cpu_profiler.as_mut() {
            off_cpu.collect();
        }
        Ok(())
    }

    fn finish_data_collection(&mut self, init_params: &InitParams) -> Result<()> {
        let Some(mut on_cpu_profiler) = self.on_cpu_profiler.take() else {
            return Ok(());
        };

        // Stop off-CPU before perf, so perf.data's mmap/exec records cover every off-CPU event.
        let off_cpu_enabled = self.off_cpu_profiler.is_some();
        let off_cpu_result = self.off_cpu_profiler.take().and_then(|mut off_cpu| {
            match off_cpu.finish(init_params) {
                Ok(result) => Some(result),
                Err(e) => {
                    error!("Off-CPU eBPF profiling finish failed: {e:?}");
                    None
                }
            }
        });

        let signal = Signal::from_str(&init_params.end_signal).unwrap_or(Signal::SIGTERM);
        if let Err(e) = on_cpu_profiler.stop(signal) {
            error!("'perf' did not exit successfully: {e}");
            return Ok(());
        }

        let event_output_path_buf = perf_profiler_event_output_path(&init_params.run_data_dir);
        let event_output_path = if init_params.save_profile_events {
            Some(event_output_path_buf.as_path())
        } else {
            None
        };
        let off_cpu_event_output_path_buf =
            off_cpu_profiler_event_output_path(&init_params.run_data_dir);
        let off_cpu_event_output_path = if init_params.save_profile_events {
            Some(off_cpu_event_output_path_buf.as_path())
        } else {
            None
        };

        let raw_perf_data_path = on_cpu::raw_data_path(&init_params.run_data_dir);
        let raw_off_cpu_data_path = off_cpu::events_file_path(&init_params.run_data_dir);

        // Parse raw Perf profile and build ProfilingData
        let mut profiling_data = build_profiling_data(
            init_params,
            OnCpuInputs {
                raw_data_path: &raw_perf_data_path,
                start_time_ms: on_cpu_profiler.start_time_ms(),
                events_output_path: event_output_path,
            },
            off_cpu_result.as_ref().map(|capture| OffCpuInputs {
                raw_data_path: &raw_off_cpu_data_path,
                events_output_path: off_cpu_event_output_path,
                capture,
            }),
        );

        if let Some(stats) = off_cpu_result.as_ref().map(|capture| &capture.stats) {
            if let Some(off_cpu_profiler) = profiling_data.profilers.get_mut("off_cpu") {
                let metadata = &mut off_cpu_profiler
                    .metadata
                    .key_value_groups
                    .entry(String::new())
                    .or_default()
                    .key_values;
                metadata.insert("unit".to_string(), "microseconds".to_string());
                for (name, value) in stats {
                    metadata.insert(name.to_string(), value.to_string());
                }
            }
            let lost = |name: &str| {
                stats
                    .iter()
                    .find(|(n, _)| *n == name)
                    .map_or(0, |(_, v)| *v)
            };
            let (start_lost, counts_lost) =
                (lost("START_UPDATE_FAILED"), lost("COUNTS_UPDATE_FAILED"));
            if start_lost > 0 || counts_lost > 0 {
                warn!(
                    "Off-CPU eBPF profiling lost data in the kernel: START_UPDATE_FAILED={start_lost}, COUNTS_UPDATE_FAILED={counts_lost}"
                );
            }
        }

        if let Ok(json) = serde_json::to_string(&profiling_data) {
            fs::write(perf_profiler_data_path(&init_params.run_data_dir), json)?;
        }
        if off_cpu_enabled {
            fs::remove_file(&raw_off_cpu_data_path).ok();
        }
        // The raw Perf profile could be huge and it becomes useless once it
        // leaves the system, so remove it from the run data, unless the profile
        // events are saved, which are checked against it.
        if !init_params.save_profile_events {
            if let Err(e) = fs::remove_file(&raw_perf_data_path) {
                error!(
                    "Failed to remove raw Perf profile at {}: {e}",
                    raw_perf_data_path.display()
                );
            }
        }

        Ok(())
    }

    fn is_perf_profile() -> bool {
        true
    }
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct PerfProfile;

impl PerfProfile {
    pub fn new() -> Self {
        PerfProfile
    }
}

impl ProcessData for PerfProfile {
    fn process_raw_data(
        &mut self,
        report_params: &ReportParams,
        _raw_data: Vec<Data>,
    ) -> Result<AperfData> {
        // Still attempt to process perf script + inferno generated flamegraphs for
        // backward compatibility
        let mut graph_data = GraphData::default();
        graph_data.graph_groups.push(GraphGroup::new("default"));
        graph_data.graph_groups.push(GraphGroup::new("reverse"));
        [false, true].iter().for_each(|&is_reverse| {
            // Match both the current (`flamegraph.svg`) and legacy (`<run>-flamegraph.svg`) naming.
            let filename = if is_reverse {
                find_file(
                    &report_params.run_data_dir,
                    r"reverse-flamegraph\.svg$",
                    None,
                )
            } else {
                find_file(
                    &report_params.run_data_dir,
                    r"flamegraph\.svg$",
                    Some(r"reverse-flamegraph\.svg$"),
                )
            };
            if let Ok(filename) = filename {
                copy_graph_and_update_graph_data(
                    &report_params.run_data_dir,
                    &report_params.report_dir,
                    &filename,
                    &report_params.run_name,
                    if is_reverse { "reverse" } else { "default" },
                    "cpu",
                    "Perf CPU Profile".to_string(),
                    &mut graph_data,
                );
            }
        });

        // Deserialize the ProfilerData generated at the end of record.
        let profiling_data =
            match fs::read_to_string(perf_profiler_data_path(&report_params.run_data_dir))
                .ok()
                .and_then(|json| serde_json::from_str::<ProfilingData>(&json).ok())
            {
                Some(profiling_data) => profiling_data,
                // If ProfilerData could not be read, chaces are this run was created before the
                // introduction of ProfilingData, so fall back to the old GraphData.
                None => return Ok(AperfData::Graph(graph_data)),
            };

        Ok(AperfData::Profile(profiling_data))
    }
}
