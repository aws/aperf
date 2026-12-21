use crate::data::common::common_raw_data::parse_common_raw_time_series_data;
use crate::data::common::data_formats::AperfData;
use crate::data::common::time_series_data_processor::time_series_data_processor_with_sum_aggregate;
use crate::data::{Data, ProcessData, TimeEnum};
use crate::data_processing::ReportParams;
use anyhow::Result;
use chrono::Utc;
use log::warn;
use serde::{Deserialize, Serialize};
#[cfg(target_os = "linux")]
use {
    crate::data::common::common_raw_data::TimeSeriesDataBuilder, crate::data::CollectData,
    crate::data_collection::InitParams, crate::ebpf::irq_time::IrqTimeProbes,
    crate::ebpf::program_run_time_ns, crate::PDError,
};

/// Metric of the kernel's work on APerf's behalf outside the APerf process, in cores.
pub const KERNEL_OVERHEAD_METRIC: &str = "kernel_overhead";
/// Prefix of the kernel overhead series of each of APerf's eBPF programs' run time.
pub const BPF_PROGRAM_SERIES_PREFIX: &str = "aperf_bpf_";

const FUNCTION_COMPONENT: &str = "fn";
const BPF_TIME_COMPONENT: &str = "bpf";

/// Time that kernel functions running in interrupt context, and APerf's BPF programs, have run
/// since they were attached or loaded. It is reported as the kernel overhead in APerf stats.
#[derive(Serialize, Deserialize, Debug)]
pub struct AperfKernelTimesRaw {
    pub time: TimeEnum,
    pub data: String,
    #[cfg(target_os = "linux")]
    #[serde(skip)]
    functions: Option<IrqTimeProbes>,
}

impl AperfKernelTimesRaw {
    pub fn new() -> Self {
        AperfKernelTimesRaw {
            time: TimeEnum::DateTime(Utc::now()),
            data: String::new(),
            #[cfg(target_os = "linux")]
            functions: None,
        }
    }
}

#[cfg(target_os = "linux")]
impl CollectData for AperfKernelTimesRaw {
    fn prepare_data_collector(&mut self, init_params: &InitParams) -> Result<()> {
        if !init_params.ebpf_enabled {
            return Err(PDError::IgnoredDataPreparationError(
                "cannot time kernel functions (eBPF collection disabled), APerf self reported utilization may be incorrect"
                    .to_string(),
            )
            .into());
        }

        let functions = IrqTimeProbes::new()
            .map_err(|e| {
                PDError::IgnoredDataPreparationError(format!(
                    "cannot time kernel functions ({e:#}), APerf self reported utilization may be incorrect"
                ))
            })?
            .attach("perf_mux_hrtimer_handler")
            .attach("perf_swevent_hrtimer")
            .attach_with_kprobe_fallback("__perf_event_read")
            .attach_with_kprobe_fallback("arm_spe_pmu_irq_handler");

        // Off-CPU profiling registers its BPF run time later, so keep collecting it.
        if functions.is_empty() && !init_params.collect_off_cpu {
            return Err(PDError::IgnoredDataPreparationError(
                "no kernel function can be timed, APerf self reported utilization may be incorrect"
                    .to_string(),
            )
            .into());
        }

        self.functions = Some(functions);
        Ok(())
    }

    fn collect_data(&mut self, _init_params: &InitParams) -> Result<()> {
        self.time = TimeEnum::DateTime(Utc::now());
        let mut builder = TimeSeriesDataBuilder::new();
        builder.add_component_line(FUNCTION_COMPONENT);
        if let Some(functions) = &self.functions {
            for (name, ns) in functions.read() {
                builder.add_metric_line(&name, &ns.to_string());
            }
        }
        builder.add_component_line(BPF_TIME_COMPONENT);
        for (name, ns) in program_run_time_ns() {
            builder.add_metric_line(&name, &ns.to_string());
        }
        self.data = builder.get_data();
        Ok(())
    }

    fn finish_data_collection(&mut self, _init_params: &InitParams) -> Result<()> {
        // Dropping the Ebpf instances detaches and frees the probes.
        self.functions = None;
        Ok(())
    }
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct AperfKernelTimes;

impl AperfKernelTimes {
    pub fn new() -> Self {
        AperfKernelTimes
    }
}

const NS_PER_SECOND: f64 = 1_000_000_000.0;

impl ProcessData for AperfKernelTimes {
    fn has_report_entry(&self) -> bool {
        false
    }

    /// Build the kernel overhead metric, in cores, for APerf stats.
    fn process_raw_data(
        &mut self,
        _report_params: &ReportParams,
        raw_data: Vec<Data>,
    ) -> Result<AperfData> {
        let mut time_series_data_processor = time_series_data_processor_with_sum_aggregate!();
        time_series_data_processor.set_aggregate_series_name("total");

        for buffer in raw_data {
            let raw_value = match buffer {
                Data::AperfKernelTimesRaw(value) => value,
                _ => panic!("Invalid Data type in raw file"),
            };
            time_series_data_processor.proceed_to_time(raw_value.time);
            for (name, ns_by_component) in parse_common_raw_time_series_data(&raw_value.data) {
                for (component, ns) in ns_by_component {
                    match component.as_str() {
                        FUNCTION_COMPONENT => {
                            time_series_data_processor.add_accumulative_data_point(
                                KERNEL_OVERHEAD_METRIC,
                                &name,
                                ns / NS_PER_SECOND,
                            );
                        }
                        BPF_TIME_COMPONENT => {
                            time_series_data_processor.add_accumulative_data_point(
                                KERNEL_OVERHEAD_METRIC,
                                &format!("{BPF_PROGRAM_SERIES_PREFIX}{name}"),
                                ns / NS_PER_SECOND,
                            );
                        }
                        _ => warn!(
                            "Skipping {name} of unknown aperf_kernel_times component {component}"
                        ),
                    }
                }
            }
        }

        Ok(AperfData::TimeSeries(
            time_series_data_processor.get_time_series_data(),
        ))
    }
}
