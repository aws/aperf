use crate::analytics::rule_templates::time_series_data_point_threshold_rule::time_series_data_point_threshold;
use crate::analytics::rule_templates::time_series_stat_run_comparison_rule::time_series_stat_run_comparison;
use crate::analytics::rule_templates::time_series_stat_threshold_rule::time_series_stat_threshold;
use crate::analytics::{
    AnalyticalRule, Score, TimeSeriesDataPointThresholdRule, TimeSeriesStatRunComparisonRule,
    TimeSeriesStatThresholdRule,
};
use crate::computations::{Comparator, Stat};
use crate::data::vmstat::Vmstat;
use crate::data::AnalyzeData;

impl AnalyzeData for Vmstat {
    fn get_analytical_rules(&self) -> Vec<AnalyticalRule> {
        vec![
            time_series_data_point_threshold!(
                name: "Out of Memory Kill Detected",
                metric: "oom_kill",
                comparator: Comparator::Greater,
                threshold: 0.0,
                score: Score::Critical,
                message: "One or more processes were killed by the kernel's Out-of-Memory killer. Check the kernel log to see what was killed and how much memory it held at the time.",
            ),
            time_series_data_point_threshold!(
                name: "Major Page Faults Detected",
                metric: "pgmajfault",
                comparator: Comparator::Greater,
                threshold: 0.0,
                score: Score::Poor,
                message: "Major page faults require disk I/O to resolve and can severely impact latency. Investigate memory pressure or insufficient page cache.",
            ),
            time_series_stat_run_comparison!(
                name: "Increased Minor Page Faults",
                metric: "pgminorfault",
                stat: Stat::Average,
                comparator: Comparator::GreaterEqual,
                abs: false,
                delta_ratio: 0.2,
                score: Score::Concerning,
                message: "A significant increase in minor page faults may indicate changes in memory access patterns or working set size.",
            ),
            time_series_stat_run_comparison!(
                name: "Increased Major Page Faults",
                metric: "pgmajfault",
                stat: Stat::Average,
                comparator: Comparator::GreaterEqual,
                abs: false,
                delta_ratio: 0.2,
                score: Score::Poor,
                message: "A significant increase in major page faults indicates growing disk-backed paging activity, which degrades performance.",
            ),
            time_series_stat_run_comparison!(
                name: "Inconsistent Dirty Page Cache Utilization",
                metric: "dirty_utilization",
                stat: Stat::Average,
                comparator: Comparator::GreaterEqual,
                abs: true,
                delta_absolute: 10.0,
                score: Score::Poor,
                message: "The runs used different proportions of the kernel's dirty page buffer, which can affect throughput on write-heavy workloads.",
            ),
            time_series_stat_threshold!(
                name: "Frequent Direct Memory Compaction",
                metric: "compact_stall",
                stat: Stat::Average,
                comparator: Comparator::GreaterEqual,
                threshold: 20.0,
                score: Score::Concerning,
                message: "Processes often stopped to compact memory themselves to get a physically contiguous block, and each stall pauses the process for the whole attempt. Check Memory Compaction Failures here and the free blocks by size in the Memory Allocation data.",
            ),
            time_series_stat_threshold!(
                name: "Failing Memory Compaction",
                metric: "compact_fail",
                stat: Stat::Average,
                comparator: Comparator::GreaterEqual,
                threshold: 10.0,
                score: Score::Poor,
                message: "The workload repeatedly stopped to compact memory in order to get a physically contiguous block, and the compaction did not produce one, so the time spent waiting achieved nothing.",
            ),
            time_series_stat_threshold!(
                name: "Excessive Page Fault Rate",
                metric: "pgfault",
                stat: Stat::P99,
                comparator: Comparator::Greater,
                threshold: 100000.0,
                score: Score::Concerning,
                message: "Very high page fault rate (>100k/s at P99) may indicate memory thrashing or an application allocating memory excessively.",
            ),
            time_series_data_point_threshold!(
                name: "Memory Swapped Out",
                metric: "pswpout",
                comparator: Comparator::Greater,
                threshold: 0.0,
                score: Score::Concerning,
                message: "The kernel ran out of memory to reclaim and started writing application memory to swap. This normally means the workload needs more memory than the system has, unless the system is configured to use compressed swap such as zram or zswap.",
            ),
            time_series_data_point_threshold!(
                name: "Memory Swapped In",
                metric: "pswpin",
                comparator: Comparator::Greater,
                threshold: 0.0,
                score: Score::Poor,
                message: "The workload accessed memory that had been swapped to disk, and had to wait for the disk to read it back. This is as slow as a major page fault.",
            ),
            time_series_stat_threshold!(
                name: "Application Stalled Reclaiming Memory",
                metric: "pgsteal_direct",
                stat: Stat::Average,
                comparator: Comparator::GreaterEqual,
                threshold: 1000.0,
                score: Score::Concerning,
                message: "The workload had to free memory itself before its allocations could proceed, which stops it from running until enough memory is freed.",
            ),
        ]
    }
}

#[cfg(test)]
mod tests {
    use crate::analytics::DataFindings;
    use crate::data::common::data_formats::{
        AperfData, DataFormat, ProcessedData, Series, TimeSeriesData, TimeSeriesMetric,
    };
    use crate::data::common::processed_data_accessor::ProcessedDataAccessor;
    use crate::data::vmstat::Vmstat;
    use crate::data::AnalyzeData;

    fn fired_rules(metric_name: &str, values: Vec<f64>) -> Vec<String> {
        let mut pd = ProcessedData::new("vmstat".to_string());
        pd.data_format = DataFormat::TimeSeries;
        let mut metric = TimeSeriesMetric::new(metric_name.to_string());
        let mut ts = TimeSeriesData {
            timestamps: (0..values.len() as i64).map(|i| i * 1000).collect(),
            ..Default::default()
        };
        metric.series.push(Series {
            series_name: "values".to_string(),
            values,
            is_aggregate: false,
        });
        ts.metrics.insert(metric_name.to_string(), metric);
        pd.runs.insert("r1".to_string(), AperfData::TimeSeries(ts));

        let mut findings = DataFindings::default();
        let mut acc = ProcessedDataAccessor::new();
        for rule in Vmstat::new().get_analytical_rules() {
            rule.analyze(&mut findings, &mut pd, &mut acc);
        }
        findings
            .per_run_findings
            .values()
            .flat_map(|run| run.findings.values().flatten())
            .map(|finding| finding.rule_name.clone())
            .collect()
    }

    #[test]
    fn frequent_direct_compaction_threshold() {
        let name = "Frequent Direct Memory Compaction".to_string();
        assert!(fired_rules("compact_stall", vec![20.0, 20.0]).contains(&name));
        assert!(!fired_rules("compact_stall", vec![19.9, 19.9]).contains(&name));
    }

    #[test]
    fn failing_compaction_threshold() {
        let name = "Failing Memory Compaction".to_string();
        assert!(fired_rules("compact_fail", vec![10.0, 10.0]).contains(&name));
        assert!(!fired_rules("compact_fail", vec![9.9, 9.9]).contains(&name));
    }
}
