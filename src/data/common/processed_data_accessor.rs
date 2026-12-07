use crate::computations::{round_to_decimals, Statistics};
use crate::data::aperf_stats::AperfStats;
use crate::data::common::compression::{base64_chunks, zlib_encoder};
use crate::data::common::data_formats::{
    AperfData, DataFormat, KeyValueData, ProcessedData, Profiler, Series, TimeSeriesData,
    TimeSeriesMetric,
};
use crate::data::TimeEnum;
use crate::get_data_name_from_type;
use crate::profiling::{FrameType, ThreadState};
use regex::Regex;
use std::collections::HashMap;
use std::fmt::Write;
use std::io::Write as _;

/// This struct is created to allow for accessing the processed data within the specified
/// time range, without modifying the original processed data. Such design allow APerf to
/// hold only one copy of the processed data, and they can be accessed for any time range
/// with minimal performance cost.
#[derive(Debug)]
pub struct ProcessedDataAccessor {
    /// The start of the time range for every run data
    per_run_from_time: HashMap<String, i64>,
    /// The end of the time range for every run data
    per_run_to_time: HashMap<String, i64>,
    /// Wall-clock start of every run's `collect_data_serial`.
    per_run_start_time: HashMap<String, TimeEnum>,
    /// Wall-clock end of every run's `collect_data_serial`.
    per_run_end_time: HashMap<String, TimeEnum>,
    /// The cache for a metric's series stat within the time range, in the format of
    /// (run_name, metric_name, series_name), to mitigate the computation cost of stats.
    time_series_metric_stat_cache: HashMap<(String, String, String), Statistics>,
    /// Cache of whether time range has been applied per run per profiler.
    profiler_time_range_cache: HashMap<String, HashMap<String, bool>>,
}

impl ProcessedDataAccessor {
    pub fn new() -> Self {
        ProcessedDataAccessor {
            per_run_from_time: HashMap::new(),
            per_run_to_time: HashMap::new(),
            per_run_start_time: HashMap::new(),
            per_run_end_time: HashMap::new(),
            time_series_metric_stat_cache: HashMap::new(),
            profiler_time_range_cache: HashMap::new(),
        }
    }

    pub fn from_time_ranges(
        per_run_from_time: HashMap<String, i64>,
        per_run_to_time: HashMap<String, i64>,
        per_run_start_time: HashMap<String, TimeEnum>,
        per_run_end_time: HashMap<String, TimeEnum>,
    ) -> Self {
        ProcessedDataAccessor {
            per_run_from_time,
            per_run_to_time,
            per_run_start_time,
            per_run_end_time,
            time_series_metric_stat_cache: HashMap::new(),
            profiler_time_range_cache: HashMap::new(),
        }
    }

    /// Returns the index range of a run's timestamps (and series values) within the seconds
    /// [from_time, to_time] since the run's start. A negative bound counts back from the run's
    /// end. Use the first or last timestamp when the run's start or end is not specified.
    fn time_range_index(
        &self,
        data_name: &str,
        run_name: &str,
        timestamps: &[i64],
    ) -> (usize, usize) {
        // Ignore time range for APerf stats, since it contains data before and after the collection.
        if data_name == get_data_name_from_type::<AperfStats>() {
            return (0, timestamps.len());
        }

        let wall_ms = |times: &HashMap<String, TimeEnum>| match times.get(run_name) {
            Some(TimeEnum::DateTime(time)) => Some(time.timestamp_millis()),
            _ => None,
        };
        let (Some(start_ms), Some(end_ms)) = (
            wall_ms(&self.per_run_start_time).or(timestamps.first().copied()),
            wall_ms(&self.per_run_end_time).or(timestamps.last().copied()),
        ) else {
            return (0, 0);
        };
        let rounded_end_ms = start_ms + (end_ms - start_ms).div_euclid(1000) * 1000;
        let index = |bound: Option<&i64>, default: usize, offset_ms: i64| {
            bound.map_or(default, |&bound| {
                let bound_ms =
                    resolve_wall_ms(bound, start_ms, rounded_end_ms).saturating_add(offset_ms);
                timestamps.partition_point(|&timestamp| timestamp < bound_ms)
            })
        };
        // FROM starts at the start of its second, and TO ends at the end of its second
        let start_idx = index(self.per_run_from_time.get(run_name), 0, 0);
        let end_idx = index(self.per_run_to_time.get(run_name), timestamps.len(), 1000);
        (start_idx, end_idx.max(start_idx))
    }

    /// Returns the iterator of all series values within a time-series metric. If the metric
    /// does not exist, returns an empty iterator.
    pub fn time_series_metric_values_iterator<'a>(
        &self,
        processed_data: &'a ProcessedData,
        run_name: &str,
        metric_name: &str,
    ) -> impl Iterator<Item = &'a f64> {
        let time_series_data = get_time_series_data(processed_data, run_name);
        let (start_idx, end_idx) = time_series_data.map_or((0, 0), |time_series_data| {
            self.time_range_index(
                &processed_data.data_name,
                run_name,
                &time_series_data.timestamps,
            )
        });
        let metric_name = metric_name.to_string();
        time_series_data
            .into_iter()
            .flat_map(move |time_series_data| {
                time_series_data
                    .metrics
                    .get(&metric_name)
                    .into_iter()
                    .flat_map(move |metric| {
                        metric.series.iter().flat_map(move |series| {
                            values_in_range(&series.values, start_idx, end_idx).iter()
                        })
                    })
            })
            // NaN means no value
            .filter(|value| !value.is_nan())
    }

    /// Returns the stat of a time-series metric within the time range. The computed stat
    /// will be cached.
    pub fn time_series_metric_stats(
        &mut self,
        processed_data: &ProcessedData,
        run_name: &str,
        metric_name: &str,
    ) -> Option<Statistics> {
        let time_series_data = get_time_series_data(processed_data, run_name)?;
        Some(self.get_or_compute_time_series_metric_stats(
            time_series_data.metrics.get(metric_name)?,
            &time_series_data.timestamps,
            None,
            &processed_data.data_name,
            run_name,
        ))
    }

    /// Returns the stat of a particular series in the time-series metric within the time range.
    /// The computed stat will be cached.
    pub fn time_series_series_stats(
        &mut self,
        processed_data: &ProcessedData,
        run_name: &str,
        metric_name: &str,
        series_name: &str,
    ) -> Option<Statistics> {
        let time_series_data = get_time_series_data(processed_data, run_name)?;
        Some(self.get_or_compute_time_series_metric_stats(
            time_series_data.metrics.get(metric_name)?,
            &time_series_data.timestamps,
            Some(series_name),
            &processed_data.data_name,
            run_name,
        ))
    }

    /// Returns the list of metric names in the run that matches the pattern.
    pub fn time_series_matched_metric_names<'a>(
        &self,
        processed_data: &'a ProcessedData,
        run_name: &str,
        pattern: &str,
    ) -> Vec<&'a str> {
        let re = match Regex::new(pattern) {
            Ok(re) => re,
            Err(_) => return Vec::new(),
        };

        if let Some(time_series_data) = get_time_series_data(processed_data, run_name) {
            time_series_data
                .metrics
                .keys()
                .filter(|&key| re.is_match(key))
                .map(|key| key.as_str())
                .collect()
        } else {
            Vec::new()
        }
    }

    /// Returns the value of the corresponding key in the key-value data.
    pub fn key_value_value_by_key<'a>(
        &self,
        processed_data: &'a ProcessedData,
        run_name: &str,
        key: &str,
    ) -> Option<&'a str> {
        let key_value_data = get_key_value_data(processed_data, run_name)?;
        lookup_key_value(key_value_data, key)
    }

    /// Serializes a processed data into JSON string.
    pub fn json_string(&mut self, processed_data: &ProcessedData) -> String {
        match processed_data.data_format {
            DataFormat::TimeSeries => self.time_series_data_json_string(processed_data),
            DataFormat::KeyValue => self.key_value_data_json_string(processed_data),
            DataFormat::Text => self.text_data_json_string(processed_data),
            DataFormat::Profile => self.profiler_data_json_string(processed_data),
            DataFormat::Graph => serde_json::to_string(processed_data).unwrap(),
            DataFormat::Unknown => serde_json::to_string(processed_data).unwrap(),
        }
    }

    /// Serializes the processed time-series data within the time range into JSON string. Every run
    /// has the times of all series, and every metric has the names of its series and their values
    /// at these times (see [`encode_series_values`]).
    pub fn time_series_data_json_string(&mut self, processed_data: &ProcessedData) -> String {
        let mut buf = String::new();
        buf.push_str("{\"data_name\":");
        write!(
            buf,
            "{}",
            serde_json::to_string(&processed_data.data_name).unwrap()
        )
        .unwrap();
        buf.push_str(",\"data_format\":");
        write!(
            buf,
            "{}",
            serde_json::to_string(&processed_data.data_format).unwrap()
        )
        .unwrap();
        buf.push_str(",\"runs\":{");
        let mut first_run = true;
        for run_name in processed_data.runs.keys() {
            if !first_run {
                buf.push(',');
            }
            first_run = false;

            write!(buf, "{}:", serde_json::to_string(run_name).unwrap()).unwrap();

            if let Some(time_series_data) = get_time_series_data(processed_data, run_name) {
                let (start_idx, end_idx) = self.time_range_index(
                    &processed_data.data_name,
                    run_name,
                    &time_series_data.timestamps,
                );

                buf.push_str("{\"timestamps\":");
                write!(
                    buf,
                    "{}",
                    serde_json::to_string(&time_series_data.timestamps[start_idx..end_idx])
                        .unwrap()
                )
                .unwrap();
                buf.push_str(",\"metrics\":{");

                let mut first_metric = true;
                for (metric_name, time_series_metric) in &time_series_data.metrics {
                    if !first_metric {
                        buf.push(',');
                    }
                    first_metric = false;
                    write!(buf, "{}:", serde_json::to_string(metric_name).unwrap()).unwrap();
                    let stats = self.get_or_compute_time_series_metric_stats(
                        time_series_metric,
                        &time_series_data.timestamps,
                        None,
                        &processed_data.data_name,
                        run_name,
                    );
                    write_time_series_metric_json_string(
                        &mut buf,
                        time_series_metric,
                        stats,
                        start_idx,
                        end_idx,
                    );
                }

                buf.push_str("},\"sorted_metric_names\":");
                write!(
                    buf,
                    "{}",
                    serde_json::to_string(&time_series_data.sorted_metric_names).unwrap()
                )
                .unwrap();
                buf.push('}');
            }
        }

        buf.push_str("},\"run_errors\":");
        write!(
            buf,
            "{}",
            serde_json::to_string(&processed_data.run_errors).unwrap()
        )
        .unwrap();
        buf.push('}');
        buf
    }

    /// Serializes the processed key-value data into JSON string.
    pub fn key_value_data_json_string(&mut self, processed_data: &ProcessedData) -> String {
        serde_json::to_string(processed_data).unwrap()
    }

    /// Serializes the processed text data into JSON string.
    pub fn text_data_json_string(&mut self, processed_data: &ProcessedData) -> String {
        serde_json::to_string(processed_data).unwrap()
    }

    /// Serializes the processed profiler data into JSON string.
    pub fn profiler_data_json_string(&mut self, processed_data: &ProcessedData) -> String {
        serde_json::to_string(processed_data).unwrap()
    }

    /// Returns the profiler keys for a run's profile data, or empty vec if not profile data.
    pub fn profiler_keys(
        &mut self,
        processed_data: &mut ProcessedData,
        run_name: &str,
    ) -> Vec<String> {
        match processed_data.runs.get_mut(run_name) {
            Some(AperfData::Profile(profiling_data)) => {
                profiling_data.profilers.keys().cloned().collect()
            }
            _ => Vec::new(),
        }
    }

    /// Returns total samples for a profiler's profile type within the time range.
    pub fn profiler_total_samples(
        &mut self,
        processed_data: &mut ProcessedData,
        run_name: &str,
        profiler_key: &str,
        profile_type: &str,
        thread_states: &[ThreadState],
    ) -> u64 {
        match processed_data.runs.get_mut(run_name) {
            Some(AperfData::Profile(profiling_data)) => {
                if let Some(profiler) = profiling_data.profilers.get_mut(profiler_key) {
                    self.apply_time_range_to_profiler(run_name, profiler_key, profiler);
                    profiler.get_total_samples(profile_type, thread_states)
                } else {
                    0
                }
            }
            _ => 0,
        }
    }

    /// Returns sample count matching a stack pattern within the time range.
    pub fn profiler_samples(
        &mut self,
        processed_data: &mut ProcessedData,
        run_name: &str,
        profiler_key: &str,
        profile_type: &str,
        pattern: &[&str],
        frame_type: Option<FrameType>,
        thread_states: &[ThreadState],
        total_samples: bool,
    ) -> u64 {
        match processed_data.runs.get_mut(run_name) {
            Some(AperfData::Profile(profiling_data)) => {
                if let Some(profiler) = profiling_data.profilers.get_mut(profiler_key) {
                    self.apply_time_range_to_profiler(run_name, profiler_key, profiler);
                    profiler.get_samples(
                        profile_type,
                        pattern,
                        frame_type,
                        thread_states,
                        total_samples,
                    )
                } else {
                    0
                }
            }
            _ => 0,
        }
    }

    /// Returns a metadata value from a profiler's KeyValueData, searching all groups.
    /// Reuses the same lookup logic as `key_value_value_by_key`.
    pub fn profiler_value_by_key(
        &self,
        processed_data: &mut ProcessedData,
        run_name: &str,
        profiler_key: &str,
        key: &str,
    ) -> Option<String> {
        match processed_data.runs.get_mut(run_name) {
            Some(AperfData::Profile(profiling_data)) => {
                lookup_key_value(&profiling_data.profilers.get(profiler_key)?.metadata, key)
                    .map(|s| s.to_string())
            }
            _ => None,
        }
    }

    /// Applies the run's time range to a specific profiler by calling
    /// [`Profiler::set_time_range`]. Negative user bounds anchor at `collection_end`
    /// (wall clock), positive at `collection_start`.
    /// No-op if either collection timestamp is missing for the run.
    pub fn apply_time_range_to_profiler(
        &mut self,
        run_name: &str,
        profiler_key: &str,
        profiler: &mut Profiler,
    ) {
        if self
            .profiler_time_range_cache
            .get(run_name)
            .and_then(|m| m.get(profiler_key))
            == Some(&true)
        {
            return;
        }

        let (Some(TimeEnum::DateTime(start_dt)), Some(TimeEnum::DateTime(end_dt))) = (
            self.per_run_start_time.get(run_name).copied(),
            self.per_run_end_time.get(run_name).copied(),
        ) else {
            return;
        };

        let start_ms = start_dt.timestamp_millis();
        let end_ms = end_dt.timestamp_millis();
        let wall_from_ms = self
            .per_run_from_time
            .get(run_name)
            .copied()
            .map(|s| resolve_wall_ms(s, start_ms, end_ms))
            .unwrap_or(start_ms);
        let wall_to_ms = self
            .per_run_to_time
            .get(run_name)
            .copied()
            .map(|s| resolve_wall_ms(s, start_ms, end_ms))
            .unwrap_or(end_ms);

        let rel_start_ms = (wall_from_ms - profiler.start_time_ms).max(0) as u64;
        let rel_end_ms = (wall_to_ms - profiler.start_time_ms).max(0) as u64;
        let _ = profiler.set_time_range(rel_start_ms, rel_end_ms);

        self.profiler_time_range_cache
            .entry(run_name.to_string())
            .or_default()
            .insert(profiler_key.to_string(), true);
    }

    /// Retrieves the stat of a time-series metric within the time range from the cache, or,
    /// if it does not exist in the cache, computes the stat and stores it in the cache.
    /// If the series name is specified, the stat of the particular series is computed.
    fn get_or_compute_time_series_metric_stats(
        &mut self,
        time_series_metric: &TimeSeriesMetric,
        timestamps: &[i64],
        series_name: Option<&str>,
        data_name: &str,
        run_name: &str,
    ) -> Statistics {
        let cache_key = (
            run_name.to_string(),
            time_series_metric.metric_name.clone(),
            series_name.map_or(String::new(), |s| s.to_string()),
        );
        if let Some(stats) = self.time_series_metric_stat_cache.get(&cache_key) {
            return stats.clone();
        }

        let series = if let Some(series_name) = series_name {
            time_series_metric
                .series
                .iter()
                .find(|&series| series.series_name == series_name)
        } else {
            time_series_metric
                .series
                .get(time_series_metric.stats_series_idx)
        };

        let stats = if let Some(stats_series) = series {
            let (start_idx, end_idx) = self.time_range_index(data_name, run_name, timestamps);
            Statistics::from_values(values_in_range(&stats_series.values, start_idx, end_idx))
        } else {
            Statistics::default()
        };
        self.time_series_metric_stat_cache
            .insert(cache_key, stats.clone());
        stats
    }
}

/// Writes a time-series metric into JSON string, with the series values within the time range.
fn write_time_series_metric_json_string(
    buf: &mut String,
    time_series_metric: &TimeSeriesMetric,
    stats: Statistics,
    start_idx: usize,
    end_idx: usize,
) {
    buf.push_str("{\"metric_name\":");
    write!(
        buf,
        "{}",
        serde_json::to_string(&time_series_metric.metric_name).unwrap()
    )
    .unwrap();

    let series_names: Vec<&str> = time_series_metric
        .series
        .iter()
        .map(|series| series.series_name.as_str())
        .collect();
    buf.push_str(",\"series\":");
    write!(buf, "{}", serde_json::to_string(&series_names).unwrap()).unwrap();

    // The series whose statistics are the metric's, which is its aggregate if it has one
    buf.push_str(",\"default_stats_series_idx\":");
    write!(
        buf,
        "{}",
        itoa::Buffer::new().format(time_series_metric.stats_series_idx)
    )
    .unwrap();

    let values = encode_series_values(&time_series_metric.series, start_idx, end_idx);
    buf.push_str(",\"values\":");
    write!(buf, "{}", serde_json::to_string(&values).unwrap()).unwrap();

    write!(
        buf,
        ",\"value_range\":[{},{}]",
        itoa::Buffer::new().format(time_series_metric.value_range.0),
        itoa::Buffer::new().format(time_series_metric.value_range.1)
    )
    .unwrap();

    buf.push_str(",\"stats\":");
    write!(buf, "{}", serde_json::to_string(&stats).unwrap()).unwrap();

    buf.push('}');
}

/// Encodes the values of all series within the index range of the times. every value is
/// rounded to 4 decimals if not NaN. They are then compressed into a zlib stream and
/// split into base64 chunks.
fn encode_series_values(all_series: &[Series], start_idx: usize, end_idx: usize) -> Vec<String> {
    let mut encoder = zlib_encoder();
    let mut row = Vec::with_capacity((end_idx - start_idx) * size_of::<f64>());
    for series in all_series {
        row.clear();
        for idx in start_idx..end_idx {
            let value = series
                .values
                .get(idx)
                .map_or(f64::NAN, |&value| round_to_decimals(value, 4));
            let value = if value.is_finite() { value } else { f64::NAN };
            row.extend_from_slice(&value.to_le_bytes());
        }
        encoder.write_all(&row).unwrap();
    }
    base64_chunks(&encoder.finish().unwrap())
}

/// Returns the values of a series within the index range of the times.
fn values_in_range(values: &[f64], start_idx: usize, end_idx: usize) -> &[f64] {
    &values[start_idx.min(values.len())..end_idx.min(values.len())]
}

/// Retrieves the time-series data of a run from the processed data.
fn get_time_series_data<'a>(
    processed_data: &'a ProcessedData,
    run_name: &str,
) -> Option<&'a TimeSeriesData> {
    match processed_data.runs.get(run_name) {
        Some(AperfData::TimeSeries(ts)) => Some(ts),
        _ => None,
    }
}

/// Retrieves the key-value data of a run from the processed data.
fn get_key_value_data<'a>(
    processed_data: &'a ProcessedData,
    run_name: &str,
) -> Option<&'a KeyValueData> {
    match processed_data.runs.get(run_name) {
        Some(AperfData::KeyValue(kv)) => Some(kv),
        _ => None,
    }
}

/// Looks up a key across all groups in a KeyValueData, returning the first match.
fn lookup_key_value<'a>(key_value_data: &'a KeyValueData, key: &str) -> Option<&'a str> {
    for group in key_value_data.key_value_groups.values() {
        if let Some(value) = group.key_values.get(key) {
            return Some(value);
        }
    }
    None
}

/// Resolves a user-supplied relative-seconds bound into an absolute wall-clock
/// ms timestamp. A non-negative value anchors at `start_ms`; a negative value
/// anchors at `end_ms` (so `-10` means "10 seconds before end of recording").
fn resolve_wall_ms(bound_sec: i64, start_ms: i64, end_ms: i64) -> i64 {
    if bound_sec >= 0 {
        start_ms.saturating_add(bound_sec.saturating_mul(1000))
    } else {
        end_ms.saturating_add(bound_sec.saturating_mul(1000))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_series(name: &str, values: Vec<f64>) -> Series {
        Series {
            series_name: name.to_string(),
            values,
            is_aggregate: false,
        }
    }

    /// A run with its timestamps given in seconds.
    fn make_series_with_stats_idx(
        seconds: Vec<i64>,
        metrics: Vec<(&str, Vec<Series>, usize)>,
    ) -> ProcessedData {
        let mut pd = ProcessedData::new("test".to_string());
        pd.data_format = DataFormat::TimeSeries;
        let mut ts = TimeSeriesData {
            timestamps: seconds.iter().map(|second| second * 1000).collect(),
            ..Default::default()
        };
        for (name, series_list, stats_idx) in metrics {
            let mut metric = TimeSeriesMetric::new(name.to_string());
            metric.stats_series_idx = stats_idx;
            metric.series = series_list;
            ts.metrics.insert(name.to_string(), metric);
            ts.sorted_metric_names.push(name.to_string());
        }
        pd.runs
            .insert("run1".to_string(), AperfData::TimeSeries(ts));
        pd
    }

    fn make_processed_data(seconds: Vec<i64>, metrics: Vec<(&str, Vec<Series>)>) -> ProcessedData {
        make_series_with_stats_idx(
            seconds,
            metrics
                .into_iter()
                .map(|(name, series)| (name, series, 0))
                .collect(),
        )
    }

    // ---- time_range_index tests ----

    /// time_range_index of a run with the given bounds, start and end (epoch ms).
    fn index(
        timestamps: &[i64],
        from: Option<i64>,
        to: Option<i64>,
        start_ms: Option<i64>,
        end_ms: Option<i64>,
    ) -> (usize, usize) {
        let bounds = |bound: Option<i64>| -> HashMap<String, i64> {
            bound
                .map(|bound| ("r".to_string(), bound))
                .into_iter()
                .collect()
        };
        let wall_times = |ms: Option<i64>| -> HashMap<String, TimeEnum> {
            ms.map(|ms| {
                let time = chrono::DateTime::from_timestamp_millis(ms).unwrap();
                ("r".to_string(), TimeEnum::DateTime(time))
            })
            .into_iter()
            .collect()
        };
        ProcessedDataAccessor::from_time_ranges(
            bounds(from),
            bounds(to),
            wall_times(start_ms),
            wall_times(end_ms),
        )
        .time_range_index("test", "r", timestamps)
    }

    /// One timestamp every 10 s, from 0 to 40 s
    const TIMESTAMPS: [i64; 5] = [0, 10_000, 20_000, 30_000, 40_000];

    #[test]
    fn test_index_no_bounds() {
        assert_eq!(index(&TIMESTAMPS, None, None, Some(0), None), (0, 5));
    }

    #[test]
    fn test_index_no_bounds_anchored() {
        assert_eq!(
            index(&TIMESTAMPS, None, None, Some(0), Some(45_000)),
            (0, 5)
        );
    }

    #[test]
    fn test_index_with_from() {
        assert_eq!(index(&TIMESTAMPS, Some(15), None, Some(0), None), (2, 5));
    }

    #[test]
    fn test_index_with_to() {
        assert_eq!(index(&TIMESTAMPS, None, Some(25), Some(0), None), (0, 3));
    }

    #[test]
    fn test_index_with_both() {
        assert_eq!(
            index(&TIMESTAMPS, Some(10), Some(30), Some(0), None),
            (1, 4)
        );
    }

    #[test]
    fn test_index_from_equals_to() {
        // The time range includes its end, so it keeps that second
        assert_eq!(
            index(&TIMESTAMPS, Some(20), Some(20), Some(0), None),
            (2, 3)
        );
    }

    #[test]
    fn test_index_empty() {
        assert_eq!(index(&[], Some(5), Some(10), Some(0), None), (0, 0));
    }

    #[test]
    fn test_index_from_beyond_end() {
        assert_eq!(
            index(&[0, 10_000, 20_000], Some(100), None, Some(0), None),
            (3, 3)
        );
    }

    #[test]
    fn test_index_to_before_start() {
        assert_eq!(
            index(&[10_000, 20_000, 30_000], None, Some(5), Some(0), None),
            (0, 0)
        );
    }

    #[test]
    fn test_index_from_equals_first_element() {
        // from == first element → should include it
        assert_eq!(
            index(&[10_000, 20_000, 30_000], Some(10), None, Some(0), None),
            (0, 3)
        );
    }

    #[test]
    fn test_index_to_equals_last_element() {
        // to == last element → includes it
        assert_eq!(
            index(&[10_000, 20_000, 30_000], None, Some(30), Some(0), None),
            (0, 3)
        );
    }

    #[test]
    fn test_index_single_element_in_range() {
        assert_eq!(index(&[42_000], Some(40), Some(50), Some(0), None), (0, 1));
    }

    #[test]
    fn test_index_single_element_out_of_range() {
        assert_eq!(index(&[42_000], Some(50), Some(60), Some(0), None), (1, 1));
    }

    #[test]
    fn test_index_duplicate_values() {
        // Timestamps with duplicates — all matching values from `from` through `to` are included
        assert_eq!(
            index(
                &[10_000, 10_000, 20_000, 20_000, 30_000],
                Some(10),
                Some(20),
                Some(0),
                None
            ),
            (0, 4)
        );
    }

    #[test]
    fn test_index_from_none_to_none() {
        // Both None → full range (same as test_index_no_bounds but explicit)
        assert_eq!(
            index(&[5000, 10_000, 15_000], None, None, Some(0), None),
            (0, 3)
        );
    }

    #[test]
    fn test_index_from_equals_to_not_in_array() {
        // from == to but value doesn't exist in array → empty range
        assert_eq!(
            index(&[10_000, 20_000, 30_000], Some(15), Some(15), Some(0), None),
            (1, 1)
        );
    }

    #[test]
    fn test_index_contiguous_range() {
        // Typical real-world case: one timestamp per second
        let td: Vec<i64> = (0..100).map(|second| second * 1000).collect();
        assert_eq!(index(&td, Some(25), Some(74), Some(0), None), (25, 75));
    }

    // ---- negative index tests ----

    #[test]
    fn test_index_negative_from() {
        // TIMESTAMPS, last=40 s
        // from=-15 → 40-15=25 → first index where t >= 25 is index 3 (value 30)
        assert_eq!(index(&TIMESTAMPS, Some(-15), None, Some(0), None), (3, 5));
    }

    #[test]
    fn test_index_negative_to() {
        // TIMESTAMPS, last=40 s
        // to=-15 → 40-15=25 → first index where t > 25 is index 3 (value 30), so end=3
        assert_eq!(index(&TIMESTAMPS, None, Some(-15), Some(0), None), (0, 3));
    }

    #[test]
    fn test_index_both_negative() {
        // TIMESTAMPS, last=40 s
        // from=-30 → 40-30=10, to=-10 → 40-10=30
        // range [10, 30] → indices 1..4
        assert_eq!(
            index(&TIMESTAMPS, Some(-30), Some(-10), Some(0), None),
            (1, 4)
        );
    }

    #[test]
    fn test_index_negative_from_positive_to() {
        // TIMESTAMPS, last=40 s
        // from=-25 → 40-25=15, to=30
        // range [15, 30] → indices 2..4
        assert_eq!(
            index(&TIMESTAMPS, Some(-25), Some(30), Some(0), None),
            (2, 4)
        );
    }

    #[test]
    fn test_index_negative_exceeds_range() {
        // timestamps: [0, 10, 20], last=20
        // from=-100 → 20-100 is before every timestamp → full range from start
        assert_eq!(
            index(&[0, 10_000, 20_000], Some(-100), None, Some(0), None),
            (0, 3)
        );
    }

    #[test]
    fn test_index_negative_on_empty() {
        assert_eq!(index(&[], Some(-5), Some(-1), Some(0), None), (0, 0));
    }

    #[test]
    fn test_index_negative_second_by_second() {
        // Typical: 100-second recording, -10:-1 selects seconds 89 to 98
        let td: Vec<i64> = (0..100).map(|second| second * 1000).collect();
        // from=-10 → 99-10=89, to=-1 → 99-1=98
        // range [89, 98] → indices 89..99
        assert_eq!(index(&td, Some(-10), Some(-1), Some(0), None), (89, 99));
    }

    #[test]
    fn test_index_inverted_range_returns_empty() {
        // from=35 (positive), to=-30 → resolves to 40-30=10
        // Resolved range [35, 10] is inverted → should return empty (start, start)
        assert_eq!(
            index(&TIMESTAMPS, Some(35), Some(-30), Some(0), None),
            (4, 4)
        );
    }

    #[test]
    fn test_index_inverted_positive_range_returns_empty() {
        // Pure positive inversion: from=30, to=10
        assert_eq!(
            index(&TIMESTAMPS, Some(30), Some(10), Some(0), None),
            (3, 3)
        );
    }

    // ---- run end anchor tests ----

    #[test]
    fn test_index_anchor_used_for_negative_bounds() {
        // The run end overrides the last timestamp when resolving negative bounds.
        // The last timestamp is 40 but the end is 100 → from=-10 resolves to 100-10=90,
        // which is past every element, so start_idx = len.
        assert_eq!(
            index(&TIMESTAMPS, Some(-10), None, Some(0), Some(100_000)),
            (5, 5)
        );
    }

    #[test]
    fn test_index_anchor_ignored_for_positive_bounds() {
        // Positive bounds are relative to the run start; the end has no effect.
        assert_eq!(
            index(&TIMESTAMPS, Some(20), Some(30), Some(0), Some(9_999_000)),
            (2, 4)
        );
    }

    #[test]
    fn test_index_to_none_ignores_anchor() {
        // to_time=None → end_idx = timestamps.len() regardless of the end.
        // Even if the end is before the last timestamp, samples past it are kept.
        assert_eq!(
            index(&TIMESTAMPS, None, None, Some(0), Some(20_000)),
            (0, 5)
        );
    }

    #[test]
    fn test_index_anchor_smaller_than_last_with_negative_from() {
        // Skew case: the last timestamp is 100 but the end is 60 (nominal collection ended
        // before the last recorded sample). from=-20 resolves to 60-20=40, yielding
        // a window larger than the user likely expects given that the timestamps extend
        // past the end. This test documents the current behavior.
        let td: Vec<i64> = (0..=100_000).step_by(10_000).collect(); // [0, 10, ..., 100] s
        assert_eq!(
            index(&td, Some(-20), None, Some(0), Some(60_000)),
            (4, 11) // from t=40 through t=100
        );
    }

    #[test]
    fn test_index_large_negative_bound_is_before_every_timestamp() {
        // Negative bound whose magnitude exceeds the run is before every timestamp.
        assert_eq!(
            index(&TIMESTAMPS, Some(-1000), None, Some(0), Some(5000)),
            (0, 5)
        );
    }

    #[test]
    fn test_index_keeps_timestamps_within_each_second() {
        // [1, 1] keeps 1000 and 1999 ms, which are within second 1, but not 999 and 2000 ms
        let timestamps = [999, 1000, 1999, 2000];
        assert_eq!(index(&timestamps, Some(1), Some(1), Some(0), None), (1, 3));
    }

    #[test]
    fn test_index_negative_bound_counts_back_from_rounded_end() {
        // The end 4.7 s rounds down to 4 s, so -1 keeps the timestamps within seconds 3 and 4,
        // whether they are 100 or 900 ms into each second
        let end_ms = Some(4_700);
        assert_eq!(
            index(&[2_100, 3_100, 4_100], Some(-1), None, Some(0), end_ms),
            (1, 3)
        );
        assert_eq!(
            index(&[2_900, 3_900, 4_900], Some(-1), None, Some(0), end_ms),
            (1, 3)
        );
    }

    #[test]
    fn test_index_falls_back_to_first_and_last_timestamps() {
        // Without the run start and end, bounds are relative to the first and last timestamps
        let timestamps = [5000, 6000, 7000, 8000];
        assert_eq!(index(&timestamps, Some(1), Some(-1), None, None), (1, 3));
    }

    // ---- resolve_wall_ms tests ----

    #[test]
    fn test_resolve_wall_ms_nonnegative_anchors_at_start() {
        // 10s offset from start
        assert_eq!(resolve_wall_ms(10, 1_000, 61_000), 11_000);
        // 0s resolves to start itself
        assert_eq!(resolve_wall_ms(0, 1_000, 61_000), 1_000);
    }

    #[test]
    fn test_resolve_wall_ms_negative_anchors_at_end() {
        // -5s from end
        assert_eq!(resolve_wall_ms(-5, 1_000, 61_000), 56_000);
    }

    #[test]
    fn test_resolve_wall_ms_saturates_on_overflow() {
        // Huge positive seconds value would overflow i64 ms; saturating_mul/add
        // keeps the result at i64::MAX instead of panicking.
        assert_eq!(resolve_wall_ms(i64::MAX, 1_000, 61_000), i64::MAX);
    }

    // ---- iterator tests ----

    #[test]
    fn test_metric_values_no_time_range() {
        let pd = make_processed_data(
            vec![0, 10, 20],
            vec![("cpu", vec![make_series("total", vec![10.0, 20.0, 30.0])])],
        );
        let accessor = ProcessedDataAccessor::new();
        let values: Vec<&f64> = accessor
            .time_series_metric_values_iterator(&pd, "run1", "cpu")
            .collect();
        assert_eq!(values, vec![&10.0, &20.0, &30.0]);
    }

    #[test]
    fn test_metric_values_with_from_time() {
        let pd = make_processed_data(
            vec![0, 10, 20],
            vec![("cpu", vec![make_series("total", vec![10.0, 20.0, 30.0])])],
        );
        let accessor = ProcessedDataAccessor::from_time_ranges(
            HashMap::from([("run1".to_string(), 10)]),
            HashMap::new(),
            HashMap::new(),
            HashMap::new(),
        );
        let values: Vec<&f64> = accessor
            .time_series_metric_values_iterator(&pd, "run1", "cpu")
            .collect();
        assert_eq!(values, vec![&20.0, &30.0]);
    }

    #[test]
    fn test_metric_values_multiple_series() {
        let pd = make_processed_data(
            vec![0, 10, 20],
            vec![(
                "cpu",
                vec![
                    make_series("core0", vec![1.0, 2.0, 3.0]),
                    make_series("core1", vec![4.0, 5.0, 6.0]),
                ],
            )],
        );
        let accessor = ProcessedDataAccessor::from_time_ranges(
            HashMap::new(),
            HashMap::from([("run1".to_string(), 10)]),
            HashMap::new(),
            HashMap::new(),
        );
        let values: Vec<&f64> = accessor
            .time_series_metric_values_iterator(&pd, "run1", "cpu")
            .collect();
        assert_eq!(values, vec![&1.0, &2.0, &4.0, &5.0]);
    }

    #[test]
    fn test_metric_values_missing() {
        let pd = make_processed_data(vec![], vec![]);
        let accessor = ProcessedDataAccessor::new();
        assert!(accessor
            .time_series_metric_values_iterator(&pd, "run1", "nonexistent")
            .collect::<Vec<_>>()
            .is_empty());
        assert!(accessor
            .time_series_metric_values_iterator(&pd, "run2", "cpu")
            .collect::<Vec<_>>()
            .is_empty());
    }

    #[test]
    fn test_metric_values_and_stats_skip_times_without_values() {
        // The series has no value at time 0 and its values end before time 20
        let pd = make_processed_data(
            vec![0, 10, 20],
            vec![("cpu", vec![make_series("total", vec![f64::NAN, 2.0])])],
        );
        let mut accessor = ProcessedDataAccessor::new();
        let values: Vec<&f64> = accessor
            .time_series_metric_values_iterator(&pd, "run1", "cpu")
            .collect();
        assert_eq!(values, vec![&2.0]);
        let stats = accessor
            .time_series_metric_stats(&pd, "run1", "cpu")
            .unwrap();
        assert_eq!((stats.min, stats.max), (2.0, 2.0));
    }

    #[test]
    fn test_aperf_stats_ignore_time_range() {
        let mut pd = make_processed_data(
            vec![0, 10, 20],
            vec![("cpu", vec![make_series("total", vec![10.0, 20.0, 30.0])])],
        );
        pd.data_name = get_data_name_from_type::<AperfStats>().to_string();
        let mut accessor = ProcessedDataAccessor::from_time_ranges(
            HashMap::from([("run1".to_string(), 10)]),
            HashMap::from([("run1".to_string(), 10)]),
            HashMap::new(),
            HashMap::new(),
        );
        let values: Vec<&f64> = accessor
            .time_series_metric_values_iterator(&pd, "run1", "cpu")
            .collect();
        assert_eq!(values, vec![&10.0, &20.0, &30.0]);
        let json = accessor.time_series_data_json_string(&pd);
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(
            v["runs"]["run1"]["timestamps"],
            serde_json::json!([0, 10000, 20000])
        );
        assert_eq!(v["runs"]["run1"]["metrics"]["cpu"]["stats"]["avg"], 20.0);
    }

    // ---- stats tests ----

    #[test]
    fn test_metric_stat_basic() {
        let pd = make_series_with_stats_idx(
            vec![0, 10, 20],
            vec![("cpu", vec![make_series("total", vec![10.0, 20.0, 30.0])], 0)],
        );
        let mut accessor = ProcessedDataAccessor::new();
        let stats = accessor
            .time_series_metric_stats(&pd, "run1", "cpu")
            .unwrap();
        assert_eq!(stats.avg, 20.0);
        assert_eq!(stats.min, 10.0);
        assert_eq!(stats.max, 30.0);
    }

    #[test]
    fn test_metric_stat_with_time_range() {
        let pd = make_series_with_stats_idx(
            vec![0, 10, 20, 30],
            vec![(
                "cpu",
                vec![make_series("total", vec![10.0, 20.0, 30.0, 40.0])],
                0,
            )],
        );
        let mut accessor = ProcessedDataAccessor::from_time_ranges(
            HashMap::from([("run1".to_string(), 10)]),
            HashMap::from([("run1".to_string(), 20)]),
            HashMap::new(),
            HashMap::new(),
        );
        let stats = accessor
            .time_series_metric_stats(&pd, "run1", "cpu")
            .unwrap();
        assert_eq!(stats.avg, 25.0);
    }

    #[test]
    fn test_metric_stat_uses_stats_series_idx() {
        let pd = make_series_with_stats_idx(
            vec![0, 10, 20],
            vec![(
                "cpu",
                vec![
                    make_series("core0", vec![1.0, 2.0, 3.0]),
                    make_series("aggregate", vec![100.0, 200.0, 300.0]),
                ],
                1,
            )],
        );
        let mut accessor = ProcessedDataAccessor::new();
        let stats = accessor
            .time_series_metric_stats(&pd, "run1", "cpu")
            .unwrap();
        assert_eq!(stats.avg, 200.0);
    }

    #[test]
    fn test_metric_stat_caching() {
        let pd = make_series_with_stats_idx(
            vec![0, 10, 20],
            vec![("cpu", vec![make_series("total", vec![10.0, 20.0, 30.0])], 0)],
        );
        let mut accessor = ProcessedDataAccessor::new();
        let _ = accessor.time_series_metric_stats(&pd, "run1", "cpu");
        assert!(accessor.time_series_metric_stat_cache.contains_key(&(
            "run1".to_string(),
            "cpu".to_string(),
            String::new()
        )));
    }

    #[test]
    fn test_metric_stat_missing() {
        let pd = make_processed_data(vec![], vec![]);
        let mut accessor = ProcessedDataAccessor::new();
        assert!(accessor
            .time_series_metric_stats(&pd, "run1", "cpu")
            .is_none());
    }

    // ---- time_series_data_json_string tests ----

    /// Decodes the values of all series of a metric in the report, with None for NaN.
    fn report_metric_values(metric: &serde_json::Value) -> Vec<Option<f64>> {
        use base64::engine::general_purpose::STANDARD as BASE64;
        use base64::Engine;
        use std::io::Read;

        let chunks: String = serde_json::from_value::<Vec<String>>(metric["values"].clone())
            .unwrap()
            .concat();
        let mut bytes = Vec::new();
        flate2::read::ZlibDecoder::new(BASE64.decode(chunks).unwrap().as_slice())
            .read_to_end(&mut bytes)
            .unwrap();
        bytes
            .chunks_exact(size_of::<f64>())
            .map(|value| f64::from_le_bytes(value.try_into().unwrap()))
            .map(|value| (!value.is_nan()).then_some(value))
            .collect()
    }

    #[test]
    fn test_ts_data_json_no_range() {
        let pd = make_processed_data(
            vec![0, 10, 20],
            vec![("cpu", vec![make_series("total", vec![10.0, 20.0, 30.0])])],
        );
        let mut accessor = ProcessedDataAccessor::new();
        let json = accessor.time_series_data_json_string(&pd);
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["data_name"], "test");
        assert_eq!(v["runs"]["run1"]["metrics"]["cpu"]["metric_name"], "cpu");
    }

    #[test]
    fn test_ts_data_json_with_range() {
        let pd = make_processed_data(
            vec![0, 10, 20, 30],
            vec![(
                "cpu",
                vec![make_series("total", vec![10.0, 20.0, 30.0, 40.0])],
            )],
        );
        let mut accessor = ProcessedDataAccessor::from_time_ranges(
            HashMap::from([("run1".to_string(), 10)]),
            HashMap::from([("run1".to_string(), 20)]),
            HashMap::new(),
            HashMap::new(),
        );
        let json = accessor.time_series_data_json_string(&pd);
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(
            v["runs"]["run1"]["timestamps"],
            serde_json::json!([10000, 20000])
        );
        assert_eq!(
            report_metric_values(&v["runs"]["run1"]["metrics"]["cpu"]),
            vec![Some(20.0), Some(30.0)]
        );
        assert_eq!(v["runs"]["run1"]["metrics"]["cpu"]["stats"]["avg"], 25.0);
    }

    #[test]
    fn test_ts_data_json_values() {
        // s2 has no value at time 0, a non-finite value, and ends before the last time
        let pd = make_series_with_stats_idx(
            vec![0, 1, 2],
            vec![(
                "cpu",
                vec![
                    make_series("s1", vec![1.0, 2.23456, 3.0]),
                    make_series("s2", vec![f64::NAN, f64::INFINITY]),
                ],
                1,
            )],
        );
        let mut accessor = ProcessedDataAccessor::new();
        let json = accessor.time_series_data_json_string(&pd);
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        let metric = &v["runs"]["run1"]["metrics"]["cpu"];
        assert_eq!(metric["series"], serde_json::json!(["s1", "s2"]));
        assert_eq!(metric["default_stats_series_idx"], serde_json::json!(1));
        assert_eq!(
            report_metric_values(metric),
            vec![Some(1.0), Some(2.2346), Some(3.0), None, None, None]
        );
    }

    // ---- json_string dispatch tests ----

    #[test]
    fn test_json_string_dispatches_time_series() {
        let mut pd = make_processed_data(
            vec![0, 10],
            vec![("cpu", vec![make_series("total", vec![1.0, 2.0])])],
        );
        let mut accessor = ProcessedDataAccessor::new();
        let json = accessor.json_string(&mut pd);
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert!(v["runs"]["run1"]["metrics"]["cpu"].is_object());
    }

    #[test]
    fn test_json_string_dispatches_key_value() {
        use crate::data::common::data_formats::KeyValueGroup;
        let mut pd = ProcessedData::new("sysctl".to_string());
        pd.data_format = DataFormat::KeyValue;
        let mut group = KeyValueGroup::default();
        group
            .key_values
            .insert("key1".to_string(), "val1".to_string());
        let mut kv = KeyValueData::default();
        kv.key_value_groups.insert("group1".to_string(), group);
        pd.runs.insert("run1".to_string(), AperfData::KeyValue(kv));

        let mut accessor = ProcessedDataAccessor::new();
        let json = accessor.json_string(&mut pd);
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["data_format"], "key_value");
        assert_eq!(
            v["runs"]["run1"]["key_value_groups"]["group1"]["key_values"]["key1"],
            "val1"
        );
    }

    #[test]
    fn test_from_time_ranges() {
        let accessor = ProcessedDataAccessor::from_time_ranges(
            HashMap::from([("run1".to_string(), 10)]),
            HashMap::from([("run1".to_string(), 30)]),
            HashMap::new(),
            HashMap::new(),
        );
        assert_eq!(accessor.per_run_from_time.get("run1"), Some(&10));
        assert_eq!(accessor.per_run_to_time.get("run1"), Some(&30));
    }

    // ---- metric/series stats (get_or_compute_time_series_metric_stats) tests ----

    #[test]
    fn test_metric_and_series_stats() {
        // A metric with two series where stats_series_idx points at the second one.
        let pd = make_series_with_stats_idx(
            vec![0, 1, 2],
            vec![(
                "m",
                vec![
                    make_series("low", vec![1.0, 2.0, 3.0]),
                    make_series("agg", vec![10.0, 20.0, 30.0]),
                ],
                1,
            )],
        );
        let mut accessor = ProcessedDataAccessor::new();

        // Metric-level stats come from the series at stats_series_idx, not series 0.
        let metric_stats = accessor
            .time_series_metric_stats(&pd, "run1", "m")
            .expect("metric stats should exist");
        assert_eq!(metric_stats.avg, 20.0);
        assert_eq!(metric_stats.max, 30.0);

        // Series-level stats come from the named series regardless of stats_series_idx.
        let series_stats = accessor
            .time_series_series_stats(&pd, "run1", "m", "low")
            .expect("series stats should exist");
        assert_eq!(series_stats.avg, 2.0);
        assert_eq!(series_stats.max, 3.0);

        // A nonexistent series yields default (all-zero) stats rather than a panic.
        let missing_stats = accessor
            .time_series_series_stats(&pd, "run1", "m", "nonexistent")
            .expect("metric exists, so stats are returned");
        assert_eq!(missing_stats.avg, 0.0);
        assert_eq!(missing_stats.max, 0.0);

        // Repeated queries hit the cache; the metric-level and series-level cache
        // entries for the same metric must not collide.
        assert_eq!(
            accessor
                .time_series_metric_stats(&pd, "run1", "m")
                .unwrap()
                .avg,
            metric_stats.avg
        );
        assert_eq!(
            accessor
                .time_series_series_stats(&pd, "run1", "m", "low")
                .unwrap()
                .avg,
            series_stats.avg
        );
    }

    #[test]
    fn test_metric_and_series_stats_respect_time_range() {
        // Stats honor the run's from/to time range for both query levels.
        let pd = make_processed_data(
            vec![0, 10, 20, 30],
            vec![("m", vec![make_series("s", vec![1.0, 2.0, 3.0, 4.0])])],
        );
        let mut accessor = ProcessedDataAccessor::from_time_ranges(
            HashMap::from([("run1".to_string(), 10)]),
            HashMap::from([("run1".to_string(), 20)]),
            HashMap::new(),
            HashMap::new(),
        );

        // Only the points at 10 s and 20 s are in range.
        let metric_stats = accessor.time_series_metric_stats(&pd, "run1", "m").unwrap();
        assert_eq!(metric_stats.min, 2.0);
        assert_eq!(metric_stats.max, 3.0);
        let series_stats = accessor
            .time_series_series_stats(&pd, "run1", "m", "s")
            .unwrap();
        assert_eq!(series_stats.min, 2.0);
        assert_eq!(series_stats.max, 3.0);
    }

    #[test]
    fn test_time_series_json_string_includes_run_errors() {
        let mut pd = make_processed_data(
            vec![0, 10],
            vec![("cpu", vec![make_series("total", vec![10.0, 20.0])])],
        );
        pd.run_errors
            .insert("run2".to_string(), "processing failed".to_string());
        let mut accessor = ProcessedDataAccessor::new();
        let json: serde_json::Value = serde_json::from_str(&accessor.json_string(&pd)).unwrap();
        assert_eq!(json["run_errors"]["run2"], "processing failed");
        assert!(json["runs"]["run1"]["metrics"]["cpu"].is_object());
    }
}
