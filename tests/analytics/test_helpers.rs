use aperf::computations::Statistics;
use aperf::data::common::data_formats::{
    AperfData, KeyValueData, KeyValueGroup, ProcessedData, Series, TimeSeriesData, TimeSeriesMetric,
};
use aperf::data::common::processed_data_accessor::ProcessedDataAccessor;
use aperf::data::TimeEnum;
use chrono::DateTime;
use std::collections::HashMap;

/// Creates a TimeSeriesData with the specified metrics.
/// Each metric can have multiple series. The last series in each metric is marked as aggregate.
///
/// # Arguments
/// * `metrics` - Vector of (metric_name, Vec<(series_name, values)>)
///   - If series_name is None, the series has no name
///   - The last series in each metric is marked as the aggregate series
pub fn create_time_series_data_multi_series(
    metrics: Vec<(&str, Vec<(Option<&str>, Vec<f64>)>)>,
) -> TimeSeriesData {
    let mut ts_data = TimeSeriesData::default();
    for (metric_name, series_list) in metrics {
        let mut metric = TimeSeriesMetric::new(metric_name.to_string());
        let num_series = series_list.len();

        for (idx, (series_name, values)) in series_list.into_iter().enumerate() {
            let is_aggregate = idx == num_series - 1;
            if ts_data.timestamps.len() < values.len() {
                ts_data.timestamps = (0..values.len() as i64).map(|i| i * 1000).collect();
            }
            let series = Series {
                series_name: series_name.unwrap_or("").to_string(),
                values: values.clone(),
                is_aggregate,
            };

            if is_aggregate {
                metric.stats = Statistics::from_values(&values);
                metric.stats_series_idx = idx;
            }

            metric.series.push(series);
        }

        ts_data.metrics.insert(metric_name.to_string(), metric);
    }
    ts_data
}

/// Creates a TimeSeriesData with single series per metric (for backward compatibility).
/// Each metric has one aggregate series with the provided values.
///
/// # Arguments
/// * `metrics` - Vector of (metric_name, values)
pub fn create_time_series_data(metrics: Vec<(&str, Vec<f64>)>) -> TimeSeriesData {
    let multi_series: Vec<(&str, Vec<(Option<&str>, Vec<f64>)>)> = metrics
        .into_iter()
        .map(|(name, values)| (name, vec![(None, values)]))
        .collect();
    create_time_series_data_multi_series(multi_series)
}

/// Creates a KeyValueData with the specified key-value pairs.
/// All pairs are placed in a single unnamed group.
///
/// # Arguments
/// * `key_values` - Vector of (key, value) tuples
pub fn create_key_value_data(key_values: Vec<(&str, &str)>) -> KeyValueData {
    let mut kv_data = KeyValueData::default();
    let mut group = KeyValueGroup::default();
    for (key, value) in key_values {
        group.key_values.insert(key.to_string(), value.to_string());
    }
    kv_data.key_value_groups.insert(String::new(), group);
    kv_data
}

/// Creates a ProcessedData containing data from multiple runs.
///
/// # Arguments
/// * `data_name` - Name of the data type
/// * `runs` - Vector of (run_name, aperf_data) tuples
pub fn create_processed_data(data_name: &str, runs: Vec<(&str, AperfData)>) -> ProcessedData {
    let mut processed_data = ProcessedData::new(data_name.to_string());
    for (run_name, aperf_data) in runs {
        processed_data.data_format = aperf_data.get_format_name();
        processed_data.runs.insert(run_name.to_string(), aperf_data);
    }
    processed_data
}

/// Test-only extension trait for DataFindings to access private fields
pub trait DataFindingsExt {
    fn has_findings_for_run(&self, run_name: &str) -> bool;
    fn num_runs_with_findings(&self) -> usize;
    fn has_findings_for_metric(&self, run_name: &str, metric_name: &str) -> bool;
    fn num_metrics_with_findings(&self, run_name: &str) -> usize;
}

impl DataFindingsExt for aperf::analytics::DataFindings {
    fn has_findings_for_run(&self, run_name: &str) -> bool {
        // Access via serialization to avoid exposing private fields
        let json = serde_json::to_value(self).unwrap();
        json["per_run_findings"]
            .as_object()
            .map(|obj| obj.contains_key(run_name))
            .unwrap_or(false)
    }

    fn num_runs_with_findings(&self) -> usize {
        let json = serde_json::to_value(self).unwrap();
        json["per_run_findings"]
            .as_object()
            .map(|obj| obj.len())
            .unwrap_or(0)
    }

    fn has_findings_for_metric(&self, run_name: &str, metric_name: &str) -> bool {
        let json = serde_json::to_value(self).unwrap();
        json["per_run_findings"][run_name]["findings"]
            .as_object()
            .map(|obj| obj.contains_key(metric_name))
            .unwrap_or(false)
    }

    fn num_metrics_with_findings(&self, run_name: &str) -> usize {
        let json = serde_json::to_value(self).unwrap();
        json["per_run_findings"][run_name]["findings"]
            .as_object()
            .map(|obj| obj.len())
            .unwrap_or(0)
    }
}

/// Creates an accessor with the FROM and TO of the runs, which are collected from 0 to 100 s.
pub fn create_accessor_with_time_ranges(
    per_run_from_time: HashMap<String, i64>,
    per_run_to_time: HashMap<String, i64>,
) -> ProcessedDataAccessor {
    let collection_times = |ms: i64| -> HashMap<String, TimeEnum> {
        let time = TimeEnum::DateTime(DateTime::from_timestamp_millis(ms).unwrap());
        per_run_from_time
            .keys()
            .chain(per_run_to_time.keys())
            .map(|run_name| (run_name.clone(), time))
            .collect()
    };
    let (start_times, end_times) = (collection_times(0), collection_times(100_000));
    ProcessedDataAccessor::from_time_ranges(
        per_run_from_time,
        per_run_to_time,
        start_times,
        end_times,
    )
}
