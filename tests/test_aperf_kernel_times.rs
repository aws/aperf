use aperf::data::aperf_kernel_times::{
    AperfKernelTimes, AperfKernelTimesRaw, BPF_PROGRAM_SERIES_PREFIX, KERNEL_OVERHEAD_METRIC,
};
use aperf::data::common::common_raw_data::TimeSeriesDataBuilder;
use aperf::data::common::data_formats::{AperfData, TimeSeriesData};
use aperf::data::{Data, ProcessData, TimeEnum};
use aperf::data_processing::ReportParams;
use chrono::{DateTime, Duration, Utc};

const MS: u64 = 1_000_000;

/// The kernel overhead series of the eBPF program `program_name`.
fn bpf_series(program_name: &str) -> String {
    format!("{BPF_PROGRAM_SERIES_PREFIX}{program_name}")
}

fn sample(time: DateTime<Utc>, function_ns: Vec<(&str, u64)>, bpf_program_ns: Option<u64>) -> Data {
    let mut raw = AperfKernelTimesRaw::new();
    raw.time = TimeEnum::DateTime(time);
    let mut builder = TimeSeriesDataBuilder::new();
    builder.add_component_line("fn");
    for (name, ns) in function_ns {
        builder.add_metric_line(name, &ns.to_string());
    }
    if let Some(ns) = bpf_program_ns {
        builder.add_component_line("bpf");
        builder.add_metric_line("off_cpu", &ns.to_string());
    }
    raw.data = builder.get_data();
    Data::AperfKernelTimesRaw(raw)
}

/// Samples one second apart. Every second, perf_mux_hrtimer_handler runs 750 ms over all CPUs,
/// and APerf's BPF programs run 100 ms.
fn raw_data(samples: u64) -> Vec<Data> {
    let start = Utc::now();
    (0..samples)
        .map(|i| {
            sample(
                start + Duration::seconds(i as i64),
                vec![("perf_mux_hrtimer_handler", 750 * MS * i)],
                Some(100 * MS * i),
            )
        })
        .collect()
}

fn kernel_overhead(raw_data: Vec<Data>) -> TimeSeriesData {
    match AperfKernelTimes::new()
        .process_raw_data(&ReportParams::new(), raw_data)
        .unwrap()
    {
        AperfData::TimeSeries(data) => data,
        _ => panic!("Expected TimeSeries data"),
    }
}

fn series_values(data: &TimeSeriesData, metric: &str, series: &str) -> Vec<f64> {
    data.metrics[metric]
        .series
        .iter()
        .find(|s| s.series_name == series)
        .unwrap_or_else(|| panic!("{metric} has no {series} series"))
        .values
        .clone()
}

fn assert_all_close(values: &[f64], expected: f64) {
    assert!(!values.is_empty());
    for value in values {
        assert!((value - expected).abs() < 1e-9, "{value} != {expected}");
    }
}

/// A series has no value (NaN) before its first reading, is 0 at it, which has no previous one to
/// take a delta from, and is `expected` wherever it has a value after it.
fn assert_zero_then_close(values: &[f64], expected: f64) {
    let read: Vec<f64> = values.iter().copied().skip_while(|v| v.is_nan()).collect();
    assert_eq!(read.first(), Some(&0.0), "{values:?} does not start at 0");
    let after_first: Vec<f64> = read[1..].iter().copied().filter(|v| !v.is_nan()).collect();
    assert_all_close(&after_first, expected);
}

#[test]
fn test_kernel_overhead_is_in_cores() {
    let data = kernel_overhead(raw_data(3));
    let values = |series| series_values(&data, KERNEL_OVERHEAD_METRIC, series);
    assert_zero_then_close(&values("perf_mux_hrtimer_handler"), 0.75);
    let off_cpu = bpf_series("off_cpu");
    assert_zero_then_close(&values(&off_cpu), 0.1);
    assert_zero_then_close(&values("total"), 0.85);
}

#[test]
fn test_bpf_programs_are_left_out_if_none_was_loaded() {
    let start = Utc::now();
    let at = |s| start + Duration::seconds(s);
    let data = kernel_overhead(vec![
        sample(
            at(0),
            vec![("perf_mux_hrtimer_handler", 0), ("__perf_event_read", 0)],
            None,
        ),
        sample(
            at(1),
            vec![
                ("perf_mux_hrtimer_handler", 100 * MS),
                ("__perf_event_read", 10 * MS),
            ],
            None,
        ),
    ]);
    let metric = &data.metrics[KERNEL_OVERHEAD_METRIC];
    let series_names: Vec<&str> = metric
        .series
        .iter()
        .map(|series| series.series_name.as_str())
        .collect();
    assert!(
        !series_names
            .iter()
            .any(|name| name.starts_with(BPF_PROGRAM_SERIES_PREFIX)),
        "{series_names:?} has a {BPF_PROGRAM_SERIES_PREFIX} series"
    );
    assert_eq!(
        series_names.get(metric.stats_series_idx),
        Some(&"total"),
        "stats_series_idx {} in {series_names:?}",
        metric.stats_series_idx
    );
}

#[test]
fn test_each_bpf_program_has_a_series_and_malformed_lines_are_skipped() {
    let start = Utc::now();
    let at = |s| start + Duration::seconds(s);
    let data = |time, data: &str| {
        let mut raw = AperfKernelTimesRaw::new();
        raw.time = TimeEnum::DateTime(time);
        raw.data = data.to_string();
        Data::AperfKernelTimesRaw(raw)
    };
    let data = kernel_overhead(vec![
        data(
            at(0),
            "fn:\nperf_mux_hrtimer_handler 0\nbpf:\noff_cpu 0\nperf_mux_hrtimer_handler 0\n",
        ),
        data(
            at(1),
            "fn:\nperf_mux_hrtimer_handler 500000000\nmalformed\nbpf:\noff_cpu 30000000\n\
             perf_mux_hrtimer_handler 20000000\nx y\nother:\nz 1000000000\n",
        ),
    ]);
    let values = |series| series_values(&data, KERNEL_OVERHEAD_METRIC, series);
    assert_zero_then_close(&values("perf_mux_hrtimer_handler"), 0.5);
    let (off_cpu, mux) = (
        bpf_series("off_cpu"),
        bpf_series("perf_mux_hrtimer_handler"),
    );
    assert_zero_then_close(&values(&off_cpu), 0.03);
    assert_zero_then_close(&values(&mux), 0.02);
    assert_zero_then_close(&values("total"), 0.55);
}

#[test]
fn test_bpf_programs_are_reported_without_kernel_functions() {
    let start = Utc::now();
    let at = |s| start + Duration::seconds(s);
    let data = kernel_overhead(vec![
        sample(at(0), vec![], Some(0)),
        sample(at(1), vec![], Some(40 * MS)),
    ]);
    assert_zero_then_close(
        &series_values(&data, KERNEL_OVERHEAD_METRIC, &bpf_series("off_cpu")),
        0.04,
    );
}

#[test]
fn test_aperf_kernel_times_has_no_report_page() {
    assert!(!AperfKernelTimes::new().has_report_entry());
}

#[test]
fn test_a_read_that_was_skipped_spreads_the_next_one_over_both_intervals() {
    let start = Utc::now();
    let at = |s| start + Duration::seconds(s);
    let data = kernel_overhead(vec![
        sample(at(0), vec![("perf_mux_hrtimer_handler", 0)], Some(0)),
        sample(at(1), vec![], None),
        sample(
            at(2),
            vec![("perf_mux_hrtimer_handler", 200 * MS)],
            Some(120 * MS),
        ),
    ]);
    let mux = series_values(&data, KERNEL_OVERHEAD_METRIC, "perf_mux_hrtimer_handler");
    assert!(mux[1].is_nan(), "{mux:?} has a value at the skipped read");
    assert_zero_then_close(&mux, 0.1);
    assert_zero_then_close(
        &series_values(&data, KERNEL_OVERHEAD_METRIC, &bpf_series("off_cpu")),
        0.06,
    );
}

#[test]
fn test_a_single_sample_is_all_zero() {
    let data = kernel_overhead(raw_data(1));
    assert_all_close(
        &series_values(&data, KERNEL_OVERHEAD_METRIC, "perf_mux_hrtimer_handler"),
        0.0,
    );
}
