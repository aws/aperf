use crate::analytics::{AnalyticalEngine, DataFindings};
use crate::data::aperf_kernel_times::{AperfKernelTimes, KERNEL_OVERHEAD_METRIC};
use crate::data::aperf_runlog::AperfRunlog;
use crate::data::aperf_stats::{self, AperfStats};
use crate::data::common::data_formats::{AperfData, DataFormat, ProcessedData, TimeSeriesData};
use crate::data::common::processed_data_accessor::ProcessedDataAccessor;
use crate::data::common::time_series_data_processor::{
    TimeSeriesDataAggregateMode, TimeSeriesDataEditor,
};
use crate::data::common::utils::{combine_value_ranges, topological_sort};
use crate::data::processes::Processes;
use crate::data::TimeEnum;
use crate::{data::Data, data::ReportData};
use crate::{get_data_name_from_type, ProcessMetric};
use anyhow::{bail, Result};
use log::{debug, error, info};
use std::collections::HashMap;
use std::io::{Seek, SeekFrom};
use std::path::PathBuf;
use std::str::FromStr;

#[derive(Clone, Debug)]
pub struct ReportParams {
    pub run_name: String,
    pub tmp_dir: PathBuf,
    pub run_data_dir: PathBuf,
    pub report_dir: PathBuf,
    /// Wall-clock start of `collect_data_serial`, which APerf stats are spread into seconds from.
    pub collection_start: Option<TimeEnum>,
    /// Wall-clock end of `collect_data_serial`.
    pub collection_end: Option<TimeEnum>,
    /// The collection interval in seconds, 1 if the run has no metadata.
    pub interval: u64,
    /// Whether the collection of PMU counters is "grouped" or "ungrouped". An empty \
    /// string means a legacy run before PMU config revamp.
    pub pmu_counter_mode: String,
    /// The PIDs of the APerf collector process itself and all long-running processes
    /// that it launched.
    pub aperf_process_pids: Vec<u32>,
    /// System page size in bytes at collection time
    pub page_size: u64,
    /// PMU multiplexing interval at beginning of collection time
    pub perf_event_mux_interval_ms: u64,
}

impl ReportParams {
    pub fn new() -> Self {
        ReportParams {
            run_name: String::new(),
            run_data_dir: PathBuf::new(),
            tmp_dir: PathBuf::new(),
            report_dir: PathBuf::new(),
            collection_start: None,
            collection_end: None,
            interval: 1,
            pmu_counter_mode: String::new(),
            aperf_process_pids: Vec::new(),
            page_size: 0,
            perf_event_mux_interval_ms: 0,
        }
    }
}

#[derive(Default)]
pub struct DataProcessingEngine {
    per_run_report_params: HashMap<String, ReportParams>,
    data_processors: HashMap<String, DataProcessor>,
}

impl DataProcessingEngine {
    pub fn new(per_run_report_params: HashMap<String, ReportParams>) -> Self {
        DataProcessingEngine {
            per_run_report_params,
            data_processors: HashMap::new(),
        }
    }

    pub fn add_data_processor(&mut self, data_processor: DataProcessor) {
        self.data_processors
            .insert(data_processor.data_name.to_string(), data_processor);
    }

    pub fn process_raw_data(&mut self, run_name: &str) -> Result<()> {
        let report_params = self
            .per_run_report_params
            .get(run_name)
            .unwrap_or_else(|| panic!("Processing data with unexpected run name {run_name}"));

        for data_processor in self.data_processors.values_mut() {
            data_processor.process_raw_data(report_params);
        }

        if self
            .data_processors
            .values()
            .filter(|data_processor| !data_processor.is_aperf_native_data)
            .map(|data_processor| data_processor.is_data_available_for_run(run_name) as usize)
            .sum::<usize>()
            == 0
        {
            bail!("Run {run_name} is invalid - no raw data could be processed.");
        }

        Ok(())
    }

    pub fn run_analytics(
        &mut self,
        processed_data_accessor: &mut ProcessedDataAccessor,
    ) -> HashMap<String, DataFindings> {
        let mut analytical_engine = AnalyticalEngine::default();
        for (data_name, data_processor) in &mut self.data_processors {
            analytical_engine.add_data_rules(
                data_name.clone(),
                data_processor.data.get_analytical_rules(),
            );
            analytical_engine
                .add_processed_data(data_name.clone(), &mut data_processor.processed_data);
        }

        info!("Running analytical rules");
        analytical_engine.run(processed_data_accessor);

        analytical_engine.findings
    }

    /// Logics to be run after all raw data has been processed.
    pub fn post_process_data(&mut self) {
        // Perform the inter-data post-processing logics first.
        copy_series_to_aperf_stats(&mut self.data_processors, &self.per_run_report_params);

        // Perform the intra-data logics for each data type.
        for data_processor in self.data_processors.values_mut() {
            data_processor.post_process_data();
        }
    }

    pub fn all_data_names(&self) -> impl Iterator<Item = &String> {
        self.data_processors.keys()
    }

    pub fn has_report_entry(&self, data_name: &str) -> bool {
        self.data_processors
            .get(data_name)
            .is_some_and(|data_processor| data_processor.data.has_report_entry())
    }

    pub fn get_processed_data(&self, data_name: &str) -> Option<&ProcessedData> {
        self.data_processors
            .get(data_name)
            .map(|data_processor| &data_processor.processed_data)
    }
}

/// Copy the series that the processes and aperf_kernel_times data add to APerf stats into the
/// aperf_stats data of each run.
fn copy_series_to_aperf_stats(
    data_processors: &mut HashMap<String, DataProcessor>,
    per_run_report_params: &HashMap<String, ReportParams>,
) {
    let aperf_stats_name = get_data_name_from_type::<AperfStats>();
    let Some(mut aperf_stats_data_processor) = data_processors.remove(aperf_stats_name) else {
        return;
    };
    for (run_name, aperf_stats) in aperf_stats_data_processor.processed_data.runs.iter_mut() {
        let (AperfData::TimeSeries(aperf_stats), Some(report_params)) =
            (aperf_stats, per_run_report_params.get(run_name))
        else {
            continue;
        };
        let run_data = |data_name| match data_processors
            .get(data_name)?
            .processed_data
            .runs
            .get(run_name)?
        {
            AperfData::TimeSeries(run_data) => Some(run_data),
            _ => None,
        };
        let interval_ms = report_params.interval as i64 * 1000;
        if let Some(processes) = run_data(get_data_name_from_type::<Processes>()) {
            let copies = processes_stats_series(processes, report_params);
            copy_series(aperf_stats, processes, interval_ms, copies);
        }
        if let Some(kernel_times) = run_data(get_data_name_from_type::<AperfKernelTimes>()) {
            let copies = aperf_kernel_times_stats_series(kernel_times);
            copy_series(aperf_stats, kernel_times, interval_ms, copies);
        }
        aperf_stats::sort_metric_names(aperf_stats);
    }
    data_processors.insert(aperf_stats_name.to_string(), aperf_stats_data_processor);
}

/// Copy each source metric and series of `source` in `copies` into its APerf stats metric and
/// series. Every metric copied into gets a "total" series that sums its series.
fn copy_series(
    aperf_stats: &mut TimeSeriesData,
    source: &TimeSeriesData,
    interval_ms: i64,
    copies: Vec<(&str, &str, String, &str)>,
) {
    if copies.is_empty() {
        return;
    }
    let mut editor = TimeSeriesDataEditor::new(aperf_stats);
    editor.start_series_copy(
        source,
        interval_ms,
        TimeSeriesDataAggregateMode::Sum,
        "total",
    );
    // Each copied series goes first, so copy in reverse to keep their order.
    for (source_metric, source_series, target_metric, target_series) in copies.into_iter().rev() {
        editor.copy_series(source_metric, source_series, &target_metric, target_series);
    }
    editor.finish_series_copy();
}

/// The series of the APerf process and all of its subprocesses to copy into APerf stats, to
/// monitor APerf performance in the report: each source metric and series, and the APerf stats
/// metric and series to copy it to.
fn processes_stats_series<'a>(
    processes_data: &'a TimeSeriesData,
    report_params: &ReportParams,
) -> Vec<(&'a str, &'a str, String, &'a str)> {
    let mut copies = Vec::new();
    for metric_name in &processes_data.sorted_metric_names {
        let process_metric = match ProcessMetric::from_str(metric_name) {
            // Skip metrics that are not too helpful.
            Ok(
                ProcessMetric::NumberProcesses
                | ProcessMetric::ResidentSetSize
                | ProcessMetric::VirtualMemorySize,
            )
            | Err(_) => continue,
            Ok(process_metric) => process_metric,
        };
        let Some(metric) = processes_data.metrics.get(metric_name) else {
            continue;
        };
        for aperf_process_pid in &report_params.aperf_process_pids {
            let pid_prefix = format!("{aperf_process_pid}_");
            if let Some(series) = metric
                .series
                .iter()
                .find(|s| s.series_name.starts_with(&pid_prefix))
            {
                // Drop pid and only keep the process name as the series name.
                let process_name = series
                    .series_name
                    .split_once('_')
                    .map_or(series.series_name.as_str(), |(_pid, name)| name);
                copies.push((
                    metric_name.as_str(),
                    series.series_name.as_str(),
                    aperf_stats::process_metric_name(&process_metric),
                    process_name,
                ));
            }
        }
    }
    copies
}

/// The kernel overhead series, of the kernel functions and APerf's BPF programs, to copy into
/// APerf stats, where they add to APerf's kernel space time as the kernel's work on APerf's behalf:
/// each source metric and series, and the APerf stats metric and series to copy it to.
fn aperf_kernel_times_stats_series(
    kernel_times_data: &TimeSeriesData,
) -> Vec<(&str, &str, String, &str)> {
    let Some(kernel_overhead) = kernel_times_data.metrics.get(KERNEL_OVERHEAD_METRIC) else {
        return Vec::new();
    };
    let target_metric_name = aperf_stats::process_metric_name(&ProcessMetric::KernelSpaceTime);
    kernel_overhead
        .series
        .iter()
        .filter(|series| !series.is_aggregate)
        .map(|series| {
            (
                KERNEL_OVERHEAD_METRIC,
                series.series_name.as_str(),
                target_metric_name.clone(),
                series.series_name.as_str(),
            )
        })
        .collect()
}

pub struct DataProcessor {
    pub data_name: &'static str,
    pub data: ReportData,
    pub processed_data: ProcessedData,
    pub is_aperf_native_data: bool,
}

impl DataProcessor {
    pub fn new(data_name: &'static str, data: ReportData) -> Self {
        DataProcessor {
            data_name,
            data,
            processed_data: ProcessedData::new(data_name.to_string()),
            is_aperf_native_data: vec![
                get_data_name_from_type::<AperfStats>(),
                get_data_name_from_type::<AperfRunlog>(),
            ]
            .contains(&data_name),
        }
    }

    pub fn process_raw_data(&mut self, report_params: &ReportParams) {
        let run_name = &report_params.run_name;
        debug!("Processing raw {} data of run {}", self.data_name, run_name);

        if let Err(e) = self.try_process_raw_data(report_params) {
            error!(
                "Error while processing raw {} data for run {run_name}: {:#?}",
                self.data_name, e
            );
            // Record the error to be shown in the frontend.
            self.processed_data
                .run_errors
                .insert(run_name.clone(), format!("{e:#}"));
        }
    }

    fn try_process_raw_data(&mut self, report_params: &ReportParams) -> Result<()> {
        let Some(raw_data) = self.read_raw_data(report_params)? else {
            // None means the raw data file is missing. Chances are it was not collected.
            return Ok(());
        };

        let processed_data = self.data.process_raw_data(report_params, raw_data)?;
        self.processed_data.data_format = processed_data.get_format_name();
        self.processed_data
            .runs
            .insert(report_params.run_name.clone(), processed_data);

        Ok(())
    }

    /// Helper function to attempt to read the raw data file and deserialize them
    /// back to a vector of Data. None if the raw data was not collected, error if
    /// it was collected but cannot be read.
    fn read_raw_data(&self, report_params: &ReportParams) -> Result<Option<Vec<Data>>> {
        let mut raw_data = Vec::new();

        // aperf_runlog does not have a raw data file with common format but
        // it should still be processed.
        if matches!(self.data, ReportData::AperfRunlog(_)) {
            return Ok(Some(raw_data));
        }

        let (mut raw_data_file, raw_data_file_path) =
            match self.data.get_raw_data_file(&report_params.run_data_dir) {
                Ok(raw_data_file) => raw_data_file,
                Err(e) => {
                    debug!(
                        "Raw {} data unavailable in run {}: {e}",
                        self.data_name, report_params.run_name
                    );
                    return Ok(None);
                }
            };

        if let Err(e) = raw_data_file.seek(SeekFrom::Start(0)) {
            bail!(
                "Failed to reset seek position to zero for raw data file {}: {e}",
                raw_data_file_path.display()
            );
        }

        loop {
            match bincode::deserialize_from::<_, Data>(&raw_data_file) {
                Ok(v) => raw_data.push(v),
                Err(e) => match *e {
                    // EOF
                    bincode::ErrorKind::Io(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                        break
                    }
                    // Ignore invalid enum variant errors, raw data wont be used by self.data
                    bincode::ErrorKind::Custom(ref msg)
                        if msg.contains("expected variant index") =>
                    {
                        break
                    }
                    e => {
                        bail!(
                            "Error when deserializing raw {} data for run {} at {}: {}",
                            self.data_name,
                            report_params.run_name,
                            raw_data_file_path.display(),
                            e
                        );
                    }
                },
            };
        }

        Ok(Some(raw_data))
    }

    /// After the raw data across all runs are processed, run additional data-processing logics
    /// which require all processed data to be available
    pub fn post_process_data(&mut self) {
        match self.processed_data.data_format {
            DataFormat::TimeSeries => post_process_time_series_data(&mut self.processed_data),
            DataFormat::Profile | DataFormat::Graph => {
                post_process_profiling_data(&mut self.processed_data)
            }
            _ => return,
        }
    }

    pub fn is_data_available_for_run(&self, run_name: &str) -> bool {
        self.processed_data
            .runs
            .get(run_name)
            .map_or(false, |processed_run_data| !processed_run_data.is_empty())
    }
}

/// Run post-processing logics for TimeSeriesData:
/// - Consolidate the value_ranges across different runs for TimeSeriesData, so that metric
///   graphs could have the same y-axis
/// - Consolidate sorted_metric_names across different runs, so that the frontend can know
///   what metric graphs to render as well the order of rendering
fn post_process_time_series_data(processed_data: &mut ProcessedData) {
    let mut per_run_sorted_metric_names: Vec<&Vec<String>> = Vec::new();
    let mut per_metric_value_ranges: HashMap<String, Vec<(u64, u64)>> = HashMap::new();

    // Collect every run's sorted metric name and every metric's value range
    for aperf_data in processed_data.runs.values() {
        match aperf_data {
            AperfData::TimeSeries(time_series_data) => {
                per_run_sorted_metric_names.push(&time_series_data.sorted_metric_names);
                for (metric_name, time_series_metric) in &time_series_data.metrics {
                    per_metric_value_ranges
                        .entry(metric_name.clone())
                        .or_insert(Vec::new())
                        .push(time_series_metric.value_range);
                }
            }
            _ => {
                error!("Data post-processing running into unexpected data format (expected TimeSeriesData)");
                return;
            }
        }
    }

    // Compute the cross-run sorted metric names and metric value range
    let sorted_metric_names = match topological_sort(&per_run_sorted_metric_names) {
        Ok(sorted_metric_names) => sorted_metric_names,
        Err(_) => {
            // If there are conflicting orders of the metric name, simply append all metric names
            let mut all_metric_names: Vec<String> = Vec::new();
            for cur_run_sorted_metric_names in per_run_sorted_metric_names {
                for metric_name in cur_run_sorted_metric_names {
                    if !all_metric_names.contains(metric_name) {
                        all_metric_names.push(metric_name.clone());
                    }
                }
            }
            all_metric_names
        }
    };
    let mut per_metric_combined_value_range: HashMap<String, (u64, u64)> = HashMap::new();
    for (metric_name, value_ranges) in per_metric_value_ranges {
        let combined_value_range = combine_value_ranges(value_ranges);
        per_metric_combined_value_range.insert(metric_name, combined_value_range);
    }

    for aperf_data in processed_data.runs.values_mut() {
        let time_series_data = match aperf_data {
            AperfData::TimeSeries(time_series_data) => time_series_data,
            _ => {
                error!("Data post-processing running into unexpected data format (expected TimeSeriesData)");
                return;
            }
        };
        // Update the TimeSeriesData with the cross-run sorted metric names
        time_series_data.sorted_metric_names = sorted_metric_names.clone();
        for (metric_name, time_series_metric) in &mut time_series_data.metrics {
            // Update every metric with cross-run combined value ranges
            if let Some(combined_value_range) = per_metric_combined_value_range.get(metric_name) {
                time_series_metric.value_range = combined_value_range.to_owned();
            }
        }
    }
}

/// Run post-processing for ProfilingData:
/// - if any run produced ProfilingData, ensure that the data_format of the ProcessedData
///   is profile (the legacy GraphData runs won't be shown in the frontend).
fn post_process_profiling_data(processed_data: &mut ProcessedData) {
    let any_profile = processed_data
        .runs
        .values()
        .any(|aperf_data| matches!(aperf_data, AperfData::Profile(_)));
    processed_data.data_format = if any_profile {
        DataFormat::Profile
    } else {
        DataFormat::Graph
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::common::data_formats::{
        GraphData, GraphGroup, ProfilingData, Series, TimeSeriesData, TimeSeriesMetric,
    };
    use crate::data::processes::Processes;

    /// A metric named `name` with one series per `(series_name, values)`. `value_range` is
    /// derived from the min/max across all series values.
    fn make_metric(name: &str, series: &[(&str, &[f64])]) -> TimeSeriesMetric {
        let mut metric = TimeSeriesMetric::new(name.to_string());
        metric.series = series
            .iter()
            .map(|(series_name, values)| Series {
                series_name: series_name.to_string(),
                values: values.to_vec(),
                is_aggregate: false,
            })
            .collect();
        let all_values = series.iter().flat_map(|(_, values)| values.iter().copied());
        let min = all_values.clone().fold(f64::INFINITY, f64::min);
        let max = all_values.fold(f64::NEG_INFINITY, f64::max);
        metric.value_range = (min as u64, max as u64);
        metric
    }

    /// A single-series metric named `name` with values `[range.0, range.1]` (so `value_range`
    /// is `range`).
    fn make_ranged_metric(name: &str, range: (u64, u64)) -> TimeSeriesMetric {
        make_metric(name, &[("agg", &[range.0 as f64, range.1 as f64])])
    }

    /// A TimeSeriesData holding `metrics`, with `sorted_metric_names` in the given order.
    fn make_time_series_data(metrics: Vec<TimeSeriesMetric>) -> TimeSeriesData {
        let mut ts = TimeSeriesData::default();
        for metric in metrics {
            ts.sorted_metric_names.push(metric.metric_name.clone());
            ts.metrics.insert(metric.metric_name.clone(), metric);
        }
        // One second per value of the longest series
        let num_times = ts
            .metrics
            .values()
            .flat_map(|metric| &metric.series)
            .map(|series| series.values.len())
            .max()
            .unwrap_or(0);
        ts.timestamps = (0..num_times as i64).map(|i| i * 1000).collect();
        ts
    }

    #[test]
    fn test_post_process_time_series_data() {
        let mut pd = ProcessedData::new("test".to_string());
        pd.data_format = DataFormat::TimeSeries;

        // run1 has metrics [a, b] with ranges (0,10) and (5,15)
        pd.runs.insert(
            "run1".to_string(),
            AperfData::TimeSeries(make_time_series_data(vec![
                make_ranged_metric("a", (0, 10)),
                make_ranged_metric("b", (5, 15)),
            ])),
        );
        // run2 has metrics [b, c] with ranges (3, 12) and (20, 30)
        pd.runs.insert(
            "run2".to_string(),
            AperfData::TimeSeries(make_time_series_data(vec![
                make_ranged_metric("b", (3, 12)),
                make_ranged_metric("c", (20, 30)),
            ])),
        );

        post_process_time_series_data(&mut pd);

        // Both runs end up with the same consolidated sorted_metric_names and value_ranges.
        for run_name in &["run1", "run2"] {
            let ts = match pd.runs.get(*run_name).unwrap() {
                AperfData::TimeSeries(ts) => ts,
                _ => panic!("expected TimeSeriesData"),
            };
            // Topological sort of [[a,b], [b,c]] yields [a,b,c].
            assert_eq!(ts.sorted_metric_names, vec!["a", "b", "c"]);
            // Per-metric ranges combined: min of starts, max of ends across the runs.
            // a only in run1: (0,10); b in both: (min(5,3), max(15,12)) = (3,15);
            // c only in run2: (20,30).
            if let Some(a) = ts.metrics.get("a") {
                assert_eq!(a.value_range, (0, 10));
            }
            assert_eq!(ts.metrics.get("b").unwrap().value_range, (3, 15));
            if let Some(c) = ts.metrics.get("c") {
                assert_eq!(c.value_range, (20, 30));
            }
        }
    }

    #[test]
    fn test_post_process_profiling_data() {
        // Branch 1: mixed Profile + Graph -> Profile wins (regardless of insertion order).
        let mut pd = ProcessedData::new("java_profile".to_string());
        pd.data_format = DataFormat::Graph;
        pd.runs
            .insert("run1".to_string(), AperfData::Graph(GraphData::default()));
        pd.runs.insert(
            "run2".to_string(),
            AperfData::Profile(ProfilingData::default()),
        );
        post_process_profiling_data(&mut pd);
        assert!(matches!(pd.data_format, DataFormat::Profile));

        // Branch 2: all runs are Graph -> ProcessedData stays Graph.
        let mut pd = ProcessedData::new("hotline".to_string());
        pd.data_format = DataFormat::Profile;
        let mut graph_data = GraphData::default();
        graph_data.graph_groups.push(GraphGroup::new("table_id_1"));
        pd.runs
            .insert("run1".to_string(), AperfData::Graph(graph_data));
        pd.runs
            .insert("run2".to_string(), AperfData::Graph(GraphData::default()));
        post_process_profiling_data(&mut pd);
        assert!(matches!(pd.data_format, DataFormat::Graph));
    }

    const APERF_PID: u32 = 4242;
    const SUB_PROCESS_PID: u32 = 4243;

    /// Build the `processes` + `aperf_stats` data processors for run "run1". The processes data
    /// has one "user_space_time" metric with a series for each name in `process_series_names`;
    /// aperf_stats starts with its own "aperf" metric.
    fn make_aperf_metric_processors(
        process_series_names: &[&str],
    ) -> HashMap<String, DataProcessor> {
        let processes_series: Vec<(&str, &[f64])> = process_series_names
            .iter()
            .map(|name| (*name, [0.0, 1.0, 2.0].as_slice()))
            .collect();

        [
            (
                get_data_name_from_type::<Processes>(),
                ReportData::Processes(Processes::new()),
                make_time_series_data(vec![make_metric("user_space_time", &processes_series)]),
            ),
            (
                get_data_name_from_type::<AperfStats>(),
                ReportData::AperfStats(AperfStats::new()),
                make_time_series_data(vec![make_metric("aperf", &[])]),
            ),
        ]
        .into_iter()
        .map(|(name, data, ts)| {
            let mut dp = DataProcessor::new(name, data);
            dp.processed_data
                .runs
                .insert("run1".to_string(), AperfData::TimeSeries(ts));
            (name.to_string(), dp)
        })
        .collect()
    }

    fn params_with_pids(aperf_process_pids: Vec<u32>) -> HashMap<String, ReportParams> {
        let mut rp = ReportParams::new();
        rp.run_name = "run1".to_string();
        rp.aperf_process_pids = aperf_process_pids;
        HashMap::from([("run1".to_string(), rp)])
    }

    /// The aperf_stats TimeSeriesData for "run1" after the copy.
    fn aperf_stats_result(data_processors: &HashMap<String, DataProcessor>) -> TimeSeriesData {
        match &data_processors[get_data_name_from_type::<AperfStats>()]
            .processed_data
            .runs["run1"]
        {
            AperfData::TimeSeries(ts) => ts.clone(),
            _ => panic!("expected TimeSeriesData"),
        }
    }

    #[test]
    fn test_copy_aperf_process_metrics_copies_series() {
        // Two APerf processes (the collector + a subprocess) and one unrelated process.
        let aperf_series = format!("{APERF_PID}_aperf");
        let subprocess_series = format!("{SUB_PROCESS_PID}_perf");
        let mut data_processors =
            make_aperf_metric_processors(&[&aperf_series, &subprocess_series, "999_other"]);

        copy_series_to_aperf_stats(
            &mut data_processors,
            &params_with_pids(vec![APERF_PID, SUB_PROCESS_PID]),
        );

        let ts = aperf_stats_result(&data_processors);
        let copied = ts
            .metrics
            .get("processes_user_space_time")
            .expect("aperf process metric should be copied into aperf_stats");
        // The two copied APerf process series, plus the recreated "total" aggregate series
        // (the unrelated process series is not copied).
        assert_eq!(copied.series.len(), 3);
        let total = &copied.series[0];
        assert_eq!(total.series_name, "total");
        assert!(total.is_aggregate);
        // The total is the sum of the two copied series ([0,1,2] each) at every timestamp.
        assert_eq!(ts.timestamps, vec![0, 1000, 2000]);
        assert_eq!(total.values, vec![0.0, 2.0, 4.0]);
        for series in &copied.series[1..] {
            assert!(!series.is_aggregate);
            // The PID prefix is dropped from copied series names, keeping the process name.
            assert!(["aperf", "perf"]
                .iter()
                .any(|name| *name == series.series_name));
            assert_eq!(series.values, vec![0.0, 1.0, 2.0]);
        }
        // The metric stats are recomputed from the total series.
        assert_eq!(copied.stats.max, 4.0);
        assert_eq!(copied.stats.avg, 2.0);
        // The value range covers the copied values and the total's max.
        assert_eq!(copied.value_range, (0, 4));
        // Inserted at the front, ahead of the pre-existing "aperf" metric.
        assert_eq!(
            ts.sorted_metric_names,
            vec!["processes_user_space_time", "aperf"]
        );
    }

    #[test]
    fn test_copy_aperf_process_metrics_skips_when_pid_absent() {
        // Runs recorded by older aperf versions have no PID; nothing should be copied.
        let aperf_series = format!("{APERF_PID}_aperf");
        let mut data_processors = make_aperf_metric_processors(&[&aperf_series, "999_other"]);

        copy_series_to_aperf_stats(&mut data_processors, &params_with_pids(Vec::new()));

        assert_eq!(
            aperf_stats_result(&data_processors).sorted_metric_names,
            vec!["aperf"]
        );
    }

    #[test]
    fn test_copy_aperf_process_metrics_skips_when_aperf_process_missing() {
        // PID is known, but the processes data has no series for it (e.g. aperf filtered out).
        let mut data_processors = make_aperf_metric_processors(&["999_other"]);

        copy_series_to_aperf_stats(&mut data_processors, &params_with_pids(vec![APERF_PID]));

        assert_eq!(
            aperf_stats_result(&data_processors).sorted_metric_names,
            vec!["aperf"]
        );
    }

    /// The processors of make_aperf_metric_processors, but with processes and APerf stats at
    /// different timestamps, unlike the tests above where they share them.
    fn make_aperf_metric_processors_at(
        processes_timestamps: Vec<i64>,
        aperf_values: &[f64],
        aperf_stats_timestamps: Vec<i64>,
    ) -> HashMap<String, DataProcessor> {
        let aperf_series = format!("{APERF_PID}_aperf");
        let mut data_processors = make_aperf_metric_processors(&[&aperf_series]);
        let collect_values = vec![1.0; aperf_stats_timestamps.len()];
        for (data_name, timestamps, metric) in [
            (
                get_data_name_from_type::<Processes>(),
                processes_timestamps,
                make_metric("user_space_time", &[(aperf_series.as_str(), aperf_values)]),
            ),
            (
                get_data_name_from_type::<AperfStats>(),
                aperf_stats_timestamps,
                make_metric("aperf", &[("collect", &collect_values)]),
            ),
        ] {
            let mut ts = make_time_series_data(vec![metric]);
            ts.timestamps = timestamps;
            data_processors
                .get_mut(data_name)
                .unwrap()
                .processed_data
                .runs
                .insert("run1".to_string(), AperfData::TimeSeries(ts));
        }
        data_processors
    }

    #[test]
    fn test_copy_aperf_process_metrics_takes_one_sample_per_snapshot() {
        // Processes and APerf stats at different timestamps: the last processes sample (1000 ms) and
        // the extra one at the end (1550 ms) are both closest to the APerf stats snapshot at 1300 ms,
        // so the extra one takes the next snapshot.
        let mut data_processors =
            make_aperf_metric_processors_at(vec![1000, 1550], &[5.0, 7.0], vec![0, 1300, 1850]);

        copy_series_to_aperf_stats(&mut data_processors, &params_with_pids(vec![APERF_PID]));

        let ts = aperf_stats_result(&data_processors);
        assert_eq!(ts.timestamps, vec![0, 1300, 1850]);
        let aperf = ts.metrics["processes_user_space_time"]
            .series
            .iter()
            .find(|series| series.series_name == "aperf")
            .unwrap();
        assert!(aperf.values[0].is_nan());
        assert_eq!(aperf.values[1..], [5.0, 7.0]);
    }

    #[test]
    fn test_copy_aperf_process_metrics_pairs_within_half_an_interval() {
        // Processes and APerf stats at different timestamps: a processes sample 600 ms from an APerf
        // stats snapshot is put on it at a 2 s interval, but not at 1 s
        for (interval, timestamps) in [(1, vec![0, 1000, 1600]), (2, vec![0, 1000])] {
            let mut data_processors =
                make_aperf_metric_processors_at(vec![1600], &[5.0], vec![0, 1000]);
            let mut params = params_with_pids(vec![APERF_PID]);
            params.get_mut("run1").unwrap().interval = interval;

            copy_series_to_aperf_stats(&mut data_processors, &params);

            assert_eq!(aperf_stats_result(&data_processors).timestamps, timestamps);
        }
    }

    /// Add aperf_kernel_times data for "run1", with a 0.5-core kernel overhead series per name in
    /// `series_names` and their "total", at `timestamps`.
    fn insert_kernel_overhead(
        data_processors: &mut HashMap<String, DataProcessor>,
        series_names: &[&str],
        timestamps: Vec<i64>,
    ) {
        let values = vec![0.5; timestamps.len()];
        let mut series: Vec<(&str, &[f64])> = series_names
            .iter()
            .map(|name| (*name, values.as_slice()))
            .collect();
        series.push(("total", &values));
        let mut metric = make_metric(KERNEL_OVERHEAD_METRIC, &series);
        metric.series.last_mut().unwrap().is_aggregate = true;
        let mut ts = make_time_series_data(vec![metric]);
        ts.timestamps = timestamps;
        let data_name = get_data_name_from_type::<AperfKernelTimes>();
        let mut data_processor = DataProcessor::new(
            data_name,
            ReportData::AperfKernelTimes(AperfKernelTimes::new()),
        );
        data_processor
            .processed_data
            .runs
            .insert("run1".to_string(), AperfData::TimeSeries(ts));
        data_processors.insert(data_name.to_string(), data_processor);
    }

    fn series_names(metric: &TimeSeriesMetric) -> Vec<&str> {
        metric
            .series
            .iter()
            .map(|series| series.series_name.as_str())
            .collect()
    }

    #[test]
    fn test_copy_kernel_overhead_series_into_the_aperf_kernel_space_time() {
        let mut data_processors = make_aperf_metric_processors(&[]);
        insert_kernel_overhead(
            &mut data_processors,
            &["aperf_bpf_programs", "perf_mux_hrtimer_handler"],
            vec![0, 1000, 2000],
        );

        copy_series_to_aperf_stats(&mut data_processors, &params_with_pids(Vec::new()));

        let ts = aperf_stats_result(&data_processors);
        let metric = &ts.metrics["processes_kernel_space_time"];
        // The source's own "total" is not copied, but recomputed.
        assert_eq!(
            series_names(metric),
            vec!["total", "aperf_bpf_programs", "perf_mux_hrtimer_handler"]
        );
        assert_eq!(metric.series[0].values, vec![1.0; 3]);
    }

    #[test]
    fn test_copy_kernel_overhead_adds_to_the_aperf_kernel_space_time() {
        // APerf's kernel space time is at seconds 0 to 3, and the kernel overhead at seconds 0 to 2.
        let aperf_series = format!("{APERF_PID}_aperf");
        let mut data_processors = make_aperf_metric_processors(&[]);
        let processes = make_time_series_data(vec![make_metric(
            "kernel_space_time",
            &[(aperf_series.as_str(), &[0.25; 4])],
        )]);
        data_processors
            .get_mut(get_data_name_from_type::<Processes>())
            .unwrap()
            .processed_data
            .runs
            .insert("run1".to_string(), AperfData::TimeSeries(processes));
        insert_kernel_overhead(
            &mut data_processors,
            &["perf_mux_hrtimer_handler"],
            vec![0, 1000, 2000],
        );

        copy_series_to_aperf_stats(&mut data_processors, &params_with_pids(vec![APERF_PID]));

        let ts = aperf_stats_result(&data_processors);
        assert_eq!(ts.timestamps, vec![0, 1000, 2000, 3000]);
        let metric = &ts.metrics["processes_kernel_space_time"];
        assert_eq!(
            series_names(metric),
            vec!["total", "perf_mux_hrtimer_handler", "aperf"]
        );
        assert_eq!(metric.series[0].values, vec![0.75, 0.75, 0.75, 0.25]);
        assert_eq!(metric.series[2].values, vec![0.25; 4]);
    }
}
