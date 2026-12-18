use crate::analytics::{
    AnalyticalFinding, DataFindings, MultiDataAnalyticalRule, MultiDataAnalyze, Score,
};
use crate::data::common::data_formats::ProcessedData;
use crate::data::common::processed_data_accessor::ProcessedDataAccessor;
use crate::data::common::utils::is_metal_instance_type;
use crate::data::kernel_config::KernelConfig;
use crate::data::meminfo::MeminfoData;
use crate::data::perf_stat::PerfStat;
use crate::data::systeminfo::SystemInfo;
use crate::data::vmstat::Vmstat;
use crate::get_data_name_from_type;
use std::collections::HashMap;
use versions::Versioning;

// TODO: implement key-value data
const PREEMPT_LAZY_MESSAGE: &str = "Linux 7.0 changed the default preemption model to PREEMPT_LAZY. If you observe unexpected performance differences, consider setting the preemption model to PREEMPT_NONE via kernel boot parameter (preempt=none) or kernel config (CONFIG_PREEMPT_NONE=y), or implementing rseq (restartable sequences) in the application's hot functions. See: https://lore.kernel.org/all/20260403191942.21410-1-dipiets@amazon.it/T/#t";

/// Fires when kernel >= 7 and CONFIG_PREEMPT_LAZY=y.
/// Based on: https://lore.kernel.org/all/20260403191942.21410-1-dipiets@amazon.it/T/#t
pub struct PreemptLazyDetectedRule;

impl MultiDataAnalyze for PreemptLazyDetectedRule {
    fn analyze(
        &self,
        findings: &mut HashMap<String, DataFindings>,
        all_processed_data: &HashMap<String, &ProcessedData>,
        processed_data_accessor: &mut ProcessedDataAccessor,
    ) {
        let systeminfo = match all_processed_data.get(get_data_name_from_type::<SystemInfo>()) {
            Some(d) => *d,
            None => return,
        };
        let kconfig = match all_processed_data.get(get_data_name_from_type::<KernelConfig>()) {
            Some(d) => *d,
            None => return,
        };

        for run_name in systeminfo.runs.keys() {
            let version = match processed_data_accessor.key_value_value_by_key(
                systeminfo,
                run_name,
                "Kernel Version",
            ) {
                Some(v) => v,
                None => continue,
            };

            if Versioning::new(version).is_none_or(|v| v < Versioning::new("7").unwrap()) {
                continue;
            }

            let is_lazy = processed_data_accessor
                .key_value_value_by_key(kconfig, run_name, "CONFIG_PREEMPT_LAZY")
                .map(|v| v == "y")
                .unwrap_or(false);
            if !is_lazy {
                continue;
            }

            let desc = format!(
                "Kernel {} in {} is running with PREEMPT_LAZY preemption model.",
                version, run_name
            );
            findings
                .entry(get_data_name_from_type::<KernelConfig>().to_string())
                .or_insert(DataFindings::default())
                .insert_finding(
                    run_name,
                    "CONFIG_PREEMPT_LAZY",
                    AnalyticalFinding::new(
                        "PREEMPT_LAZY Detected".to_string(),
                        Score::Neutral.as_f64(),
                        desc,
                        PREEMPT_LAZY_MESSAGE.to_string(),
                    ),
                );
        }
    }
}

const LOW_PERF_EVENT_MUX_INTERVAL_MESSAGE: &str = "Frequent context rotation can cause increased CPU overhead per core. Consider setting it to 100ms before recording: echo 100 | sudo tee /sys/bus/event_source/devices/*/perf_event_mux_interval_ms";

/// Fires when the PMU counters were multiplexed (a counter schedule rate below 100%) while
/// perf_event_mux_interval_ms was below the recommended 100ms, except on metal instances
/// running kernel v6.2 or newer, where the context rotation overhead is very low.
pub struct LowPerfEventMuxIntervalRule;

impl MultiDataAnalyze for LowPerfEventMuxIntervalRule {
    fn analyze(
        &self,
        findings: &mut HashMap<String, DataFindings>,
        all_processed_data: &HashMap<String, &ProcessedData>,
        processed_data_accessor: &mut ProcessedDataAccessor,
    ) {
        let systeminfo = match all_processed_data.get(get_data_name_from_type::<SystemInfo>()) {
            Some(d) => *d,
            None => return,
        };
        let perf_stat = match all_processed_data.get(get_data_name_from_type::<PerfStat>()) {
            Some(d) => *d,
            None => return,
        };

        for run_name in systeminfo.runs.keys() {
            let mux_interval_ms = match processed_data_accessor
                .key_value_value_by_key(systeminfo, run_name, "Perf Event Mux Interval")
                .and_then(|v| v.split_whitespace().next())
                .and_then(|v| v.parse::<f64>().ok())
            {
                Some(v) => v,
                None => continue,
            };
            if mux_interval_ms >= 100.0 {
                continue;
            }

            let is_metal = processed_data_accessor
                .key_value_value_by_key(systeminfo, run_name, "Instance Type")
                .is_some_and(is_metal_instance_type);
            let is_kernel_6_2_or_newer = processed_data_accessor
                .key_value_value_by_key(systeminfo, run_name, "Kernel Version")
                .and_then(Versioning::new)
                .is_some_and(|v| v >= Versioning::new("6.2").unwrap());
            if is_metal && is_kernel_6_2_or_newer {
                continue;
            }

            let Some(schedule_rate_stats) = processed_data_accessor.time_series_metric_stats(
                perf_stat,
                run_name,
                "mux_counter_schedule_rate",
            ) else {
                continue;
            };
            if schedule_rate_stats.min >= 100.0 {
                continue;
            }

            let desc = format!(
                "The PMU counters in {} were multiplexed with a perf_event_mux_interval_ms of {}ms.",
                run_name,
                mux_interval_ms
            );
            findings
                .entry(get_data_name_from_type::<PerfStat>().to_string())
                .or_insert(DataFindings::default())
                .insert_finding(
                    run_name,
                    "mux_counter_schedule_rate",
                    AnalyticalFinding::new(
                        "Low Perf Event Mux Interval".to_string(),
                        Score::Concerning.as_f64(),
                        desc,
                        LOW_PERF_EVENT_MUX_INTERVAL_MESSAGE.to_string(),
                    ),
                );
        }
    }
}

const LARGE_FOLIO_COMPACTION_MESSAGE: &str = "Since Linux 6.6, buffered writes to file systems with large folio support ask for large blocks of memory. When memory is fragmented, for example by unmovable page tables, the writer stalls in direct compaction. Commit 0e05a469c294 fixes this in Linux 7.4-rc2, 7.3.5, 6.18.66 and 6.12.120; distribution kernels may include it under an older version. See: https://git.kernel.org/pub/scm/linux/kernel/git/torvalds/linux.git/commit/?id=0e05a469c294";

/// First release of each stable branch with commit 0e05a469c294.
const LARGE_FOLIO_FIX_STABLE_RELEASES: [((u64, u64), u64); 3] =
    [((6, 12), 120), ((6, 18), 66), ((7, 3), 5)];

const LARGE_FOLIO_MIN_COMPACT_STALL_AVG: f64 = 2.0;
const LARGE_FOLIO_MIN_PAGE_TABLE_PERCENT: f64 = 20.0;

/// 6.6 or later and, by version number, older than the fixed release on its branch.
fn lacks_large_folio_compaction_fix(version: &str) -> bool {
    let numeric_end = version
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(version.len());
    let mut numbers = version[..numeric_end]
        .split('.')
        .map(|n| n.parse::<u64>().ok());
    let (Some(Some(major)), Some(Some(minor))) = (numbers.next(), numbers.next()) else {
        return false;
    };
    let sublevel = numbers.next().flatten().unwrap_or(0);
    let release_candidate = version[numeric_end..]
        .strip_prefix("-rc")
        .and_then(|rc| rc.split(|c: char| !c.is_ascii_digit()).next())
        .and_then(|n| n.parse::<u64>().ok());

    match (major, minor) {
        branch if branch < (6, 6) => false,
        (7, 4) => release_candidate == Some(1),
        branch if branch > (7, 4) => false,
        branch => LARGE_FOLIO_FIX_STABLE_RELEASES
            .iter()
            .find(|(fixed_branch, _)| *fixed_branch == branch)
            .is_none_or(|(_, fixed_sublevel)| sublevel < *fixed_sublevel),
    }
}

/// Fires when the kernel predates commit 0e05a469c294, processes keep stalling in direct
/// compaction, and page tables hold a large share of memory.
/// Based on: https://lore.kernel.org/all/20261001082152.2879289-1-dipiets@amazon.it/T/#u
pub struct LargeFolioCompactionStallRule;

impl MultiDataAnalyze for LargeFolioCompactionStallRule {
    fn analyze(
        &self,
        findings: &mut HashMap<String, DataFindings>,
        all_processed_data: &HashMap<String, &ProcessedData>,
        processed_data_accessor: &mut ProcessedDataAccessor,
    ) {
        let (Some(systeminfo), Some(vmstat), Some(meminfo)) = (
            all_processed_data.get(get_data_name_from_type::<SystemInfo>()),
            all_processed_data.get(get_data_name_from_type::<Vmstat>()),
            all_processed_data.get(get_data_name_from_type::<MeminfoData>()),
        ) else {
            return;
        };

        for run_name in systeminfo.runs.keys() {
            let Some(version) = processed_data_accessor.key_value_value_by_key(
                systeminfo,
                run_name,
                "Kernel Version",
            ) else {
                continue;
            };
            if !lacks_large_folio_compaction_fix(version) {
                continue;
            }

            let Some(stall_stats) =
                processed_data_accessor.time_series_metric_stats(vmstat, run_name, "compact_stall")
            else {
                continue;
            };
            if stall_stats.avg < LARGE_FOLIO_MIN_COMPACT_STALL_AVG {
                continue;
            }

            let Some(page_table_stats) = processed_data_accessor.time_series_metric_stats(
                meminfo,
                run_name,
                "PageTables_Memory_Percent",
            ) else {
                continue;
            };
            if page_table_stats.avg < LARGE_FOLIO_MIN_PAGE_TABLE_PERCENT {
                continue;
            }

            let desc = format!(
                "Kernel {} in {} predates commit 0e05a469c294 by version number. Direct compaction stalls averaged {:.1} per second and page tables used {:.0}% of memory.",
                version, run_name, stall_stats.avg, page_table_stats.avg
            );
            findings
                .entry(get_data_name_from_type::<Vmstat>().to_string())
                .or_default()
                .insert_finding(
                    run_name,
                    "compact_stall",
                    AnalyticalFinding::new(
                        "Large Folio Write Compaction Stalls".to_string(),
                        Score::Poor.as_f64(),
                        desc,
                        LARGE_FOLIO_COMPACTION_MESSAGE.to_string(),
                    ),
                );
        }
    }
}

const LARGE_PAGE_LOW_MEMORY_MESSAGE: &str = "With 64 KiB pages, memory mappings, thread stacks and page cache are allocated in larger units, so a workload can use much more memory than with 4 KiB pages. If memory use is higher than expected, test the workload on a kernel that uses 4 KiB pages; most Arm64 distributions provide one.";

const LARGE_PAGE_SIZE: &str = "65536 bytes";
/// The limit of the "Low Memory Availability" rule: MemAvailable at or below 10% of MemTotal.
const LARGE_PAGE_MAX_AVAILABLE_PERCENT: f64 = 10.0;

/// Fires when a run uses 64 KiB pages and its available memory fell to the limit of the
/// "Low Memory Availability" rule, since the larger pages may be what used the memory.
pub struct LargePageLowMemoryRule;

impl MultiDataAnalyze for LargePageLowMemoryRule {
    fn analyze(
        &self,
        findings: &mut HashMap<String, DataFindings>,
        all_processed_data: &HashMap<String, &ProcessedData>,
        processed_data_accessor: &mut ProcessedDataAccessor,
    ) {
        let (Some(systeminfo), Some(meminfo)) = (
            all_processed_data.get(get_data_name_from_type::<SystemInfo>()),
            all_processed_data.get(get_data_name_from_type::<MeminfoData>()),
        ) else {
            return;
        };

        for run_name in systeminfo.runs.keys() {
            if processed_data_accessor.key_value_value_by_key(systeminfo, run_name, "Page Size")
                != Some(LARGE_PAGE_SIZE)
            {
                continue;
            }

            let (Some(total_stats), Some(available_stats)) = (
                processed_data_accessor.time_series_metric_stats(meminfo, run_name, "MemTotal"),
                processed_data_accessor.time_series_metric_stats(meminfo, run_name, "MemAvailable"),
            ) else {
                continue;
            };
            if total_stats.min <= 0.0 {
                continue;
            }
            let available_percent = available_stats.min / total_stats.min * 100.0;
            if available_percent > LARGE_PAGE_MAX_AVAILABLE_PERCENT {
                continue;
            }

            let desc = format!(
                "{} uses 64 KiB pages, and its available memory fell to {:.0}% of total memory.",
                run_name, available_percent
            );
            findings
                .entry(get_data_name_from_type::<MeminfoData>().to_string())
                .or_default()
                .insert_finding(
                    run_name,
                    "MemAvailable",
                    AnalyticalFinding::new(
                        "64 KiB Pages With Low Available Memory".to_string(),
                        Score::Concerning.as_f64(),
                        desc,
                        LARGE_PAGE_LOW_MEMORY_MESSAGE.to_string(),
                    ),
                );
        }
    }
}

pub fn get_multi_data_rules() -> Vec<MultiDataAnalyticalRule> {
    vec![
        MultiDataAnalyticalRule::PreemptLazyDetectedRule(PreemptLazyDetectedRule),
        MultiDataAnalyticalRule::LowPerfEventMuxIntervalRule(LowPerfEventMuxIntervalRule),
        MultiDataAnalyticalRule::LargeFolioCompactionStallRule(LargeFolioCompactionStallRule),
        MultiDataAnalyticalRule::LargePageLowMemoryRule(LargePageLowMemoryRule),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::common::data_formats::{
        AperfData, DataFormat, KeyValueData, KeyValueGroup, Series, TimeSeriesData,
        TimeSeriesMetric,
    };
    use crate::data::kernel_config::KernelConfig;
    use crate::data::perf_stat::PerfStat;
    use crate::data::systeminfo::SystemInfo;

    fn kv_data(runs: Vec<(&str, Vec<(&str, &str)>)>) -> ProcessedData {
        let mut pd = ProcessedData::new("test".to_string());
        pd.data_format = DataFormat::KeyValue;
        for (run, pairs) in runs {
            let mut kv = KeyValueData::default();
            let mut group = KeyValueGroup::default();
            for (k, v) in pairs {
                group.key_values.insert(k.to_string(), v.to_string());
            }
            kv.key_value_groups.insert(String::new(), group);
            pd.runs.insert(run.to_string(), AperfData::KeyValue(kv));
        }
        pd
    }

    fn run_rule(sysinfo: &ProcessedData, kconfig: &ProcessedData) -> HashMap<String, DataFindings> {
        let mut all: HashMap<String, &ProcessedData> = HashMap::new();
        all.insert(get_data_name_from_type::<SystemInfo>().to_string(), sysinfo);
        all.insert(
            get_data_name_from_type::<KernelConfig>().to_string(),
            kconfig,
        );
        let mut findings = HashMap::new();
        let mut acc = ProcessedDataAccessor::new();
        PreemptLazyDetectedRule.analyze(&mut findings, &all, &mut acc);
        findings
    }

    #[test]
    fn triggers_k7_preempt_lazy() {
        let si = kv_data(vec![("r1", vec![("Kernel Version", "7.0.1")])]);
        let kc = kv_data(vec![("r1", vec![("CONFIG_PREEMPT_LAZY", "y")])]);
        assert!(run_rule(&si, &kc).contains_key(get_data_name_from_type::<KernelConfig>()));
    }

    #[test]
    fn skips_k6() {
        let si = kv_data(vec![("r1", vec![("Kernel Version", "6.12.0")])]);
        let kc = kv_data(vec![("r1", vec![("CONFIG_PREEMPT_LAZY", "y")])]);
        assert!(!run_rule(&si, &kc).contains_key(get_data_name_from_type::<KernelConfig>()));
    }

    #[test]
    fn skips_no_preempt_lazy() {
        let si = kv_data(vec![("r1", vec![("Kernel Version", "7.0.1")])]);
        let kc = kv_data(vec![("r1", vec![])]);
        assert!(!run_rule(&si, &kc).contains_key(get_data_name_from_type::<KernelConfig>()));
    }

    fn schedule_rate_data(runs: Vec<(&str, Vec<f64>)>) -> ProcessedData {
        let mut pd = ProcessedData::new(get_data_name_from_type::<PerfStat>().to_string());
        pd.data_format = DataFormat::TimeSeries;
        for (run, values) in runs {
            let mut metric = TimeSeriesMetric::new("mux_counter_schedule_rate".to_string());
            let mut ts = TimeSeriesData {
                timestamps: (0..values.len() as i64).map(|i| i * 1000).collect(),
                ..Default::default()
            };
            metric.series.push(Series {
                series_name: "Aggregate".to_string(),
                values,
                is_aggregate: true,
            });
            ts.metrics
                .insert("mux_counter_schedule_rate".to_string(), metric);
            pd.runs.insert(run.to_string(), AperfData::TimeSeries(ts));
        }
        pd
    }

    fn run_mux_interval_rule(
        sysinfo: &ProcessedData,
        perf_stat: &ProcessedData,
    ) -> HashMap<String, DataFindings> {
        let mut all: HashMap<String, &ProcessedData> = HashMap::new();
        all.insert(get_data_name_from_type::<SystemInfo>().to_string(), sysinfo);
        all.insert(get_data_name_from_type::<PerfStat>().to_string(), perf_stat);
        let mut findings = HashMap::new();
        let mut acc = ProcessedDataAccessor::new();
        LowPerfEventMuxIntervalRule.analyze(&mut findings, &all, &mut acc);
        findings
    }

    #[test]
    fn triggers_low_mux_interval_with_multiplexing() {
        let si = kv_data(vec![("r1", vec![("Perf Event Mux Interval", "10 ms")])]);
        let ps = schedule_rate_data(vec![("r1", vec![100.0, 62.5, 100.0])]);
        assert!(run_mux_interval_rule(&si, &ps).contains_key(get_data_name_from_type::<PerfStat>()));
    }

    #[test]
    fn skips_recommended_mux_interval_with_multiplexing() {
        let si = kv_data(vec![("r1", vec![("Perf Event Mux Interval", "100 ms")])]);
        let ps = schedule_rate_data(vec![("r1", vec![50.0])]);
        assert!(
            !run_mux_interval_rule(&si, &ps).contains_key(get_data_name_from_type::<PerfStat>())
        );
    }

    #[test]
    fn skips_metal_on_new_kernel() {
        let ps = schedule_rate_data(vec![("r1", vec![50.0])]);
        for (instance_type, kernel_version) in [
            ("c7g.metal", "6.12.103-127.188.amzn2023.aarch64"),
            ("m7i.metal-24xl", "6.2.0"),
        ] {
            let si = kv_data(vec![(
                "r1",
                vec![
                    ("Perf Event Mux Interval", "10 ms"),
                    ("Instance Type", instance_type),
                    ("Kernel Version", kernel_version),
                ],
            )]);
            assert!(!run_mux_interval_rule(&si, &ps)
                .contains_key(get_data_name_from_type::<PerfStat>()));
        }
    }

    #[test]
    fn large_folio_fix_by_kernel_version() {
        for (version, lacks_fix) in [
            ("6.1.190-237.442.amzn2023.aarch64", false),
            ("6.5.13", false),
            ("6.6", true),
            ("6.6.163", true),
            ("6.12.115-140.210.amzn2023.aarch64", true),
            ("6.12.119", true),
            ("6.12.120", false),
            ("6.12.121-150.212.amzn2023.x86_64", false),
            ("6.15.11", true),
            ("6.18.62-127.179.amzn2023.aarch64", true),
            ("6.18.66", false),
            ("7.2.3", true),
            ("7.3.4", true),
            ("7.3.5", false),
            ("7.4.0-rc1", true),
            ("7.4.0-rc1-00012-gabcdef012345", true),
            ("7.4.0-rc2", false),
            ("7.4.0", false),
            ("7.5.1", false),
            ("unknown", false),
        ] {
            assert_eq!(
                lacks_large_folio_compaction_fix(version),
                lacks_fix,
                "{version}"
            );
        }
    }

    fn time_series_data(
        data_name: &str,
        metric_name: &str,
        runs: Vec<(&str, Vec<f64>)>,
    ) -> ProcessedData {
        let mut pd = ProcessedData::new(data_name.to_string());
        pd.data_format = DataFormat::TimeSeries;
        for (run, values) in runs {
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
            pd.runs.insert(run.to_string(), AperfData::TimeSeries(ts));
        }
        pd
    }

    struct LargeFolioRun<'a> {
        name: &'a str,
        kernel_version: Option<&'a str>,
        compact_stall: Vec<f64>,
        page_table_percent: Vec<f64>,
    }

    fn large_folio_findings(
        runs: Vec<LargeFolioRun>,
        with_meminfo: bool,
    ) -> HashMap<String, DataFindings> {
        let si = kv_data(
            runs.iter()
                .map(|r| {
                    let pairs = r.kernel_version.map(|v| ("Kernel Version", v));
                    (r.name, pairs.into_iter().collect())
                })
                .collect(),
        );
        let vmstat = time_series_data(
            get_data_name_from_type::<Vmstat>(),
            "compact_stall",
            runs.iter()
                .map(|r| (r.name, r.compact_stall.clone()))
                .collect(),
        );
        let meminfo = time_series_data(
            get_data_name_from_type::<MeminfoData>(),
            "PageTables_Memory_Percent",
            runs.iter()
                .map(|r| (r.name, r.page_table_percent.clone()))
                .collect(),
        );
        let mut all: HashMap<String, &ProcessedData> = HashMap::new();
        all.insert(get_data_name_from_type::<SystemInfo>().to_string(), &si);
        all.insert(get_data_name_from_type::<Vmstat>().to_string(), &vmstat);
        if with_meminfo {
            all.insert(
                get_data_name_from_type::<MeminfoData>().to_string(),
                &meminfo,
            );
        }
        let mut findings = HashMap::new();
        let mut acc = ProcessedDataAccessor::new();
        LargeFolioCompactionStallRule.analyze(&mut findings, &all, &mut acc);
        findings
    }

    fn large_folio_finding_runs(runs: Vec<LargeFolioRun>, with_meminfo: bool) -> Vec<String> {
        let mut fired: Vec<String> = large_folio_findings(runs, with_meminfo)
            .get(get_data_name_from_type::<Vmstat>())
            .map(|f| f.per_run_findings.keys().cloned().collect())
            .unwrap_or_default();
        fired.sort();
        fired
    }

    fn run_large_folio_rule(
        kernel_version: &str,
        compact_stall: Vec<f64>,
        page_table_percent: Vec<f64>,
    ) -> bool {
        let run = LargeFolioRun {
            name: "r1",
            kernel_version: Some(kernel_version),
            compact_stall,
            page_table_percent,
        };
        !large_folio_finding_runs(vec![run], true).is_empty()
    }

    #[test]
    fn triggers_large_folio_compaction_stalls() {
        let run = LargeFolioRun {
            name: "r1",
            kernel_version: Some("6.12.115-140.210.amzn2023.aarch64"),
            compact_stall: vec![0.0, 4.0, 3.0],
            page_table_percent: vec![40.0, 45.0, 50.0],
        };
        let findings = large_folio_findings(vec![run], true);
        let found = &findings[get_data_name_from_type::<Vmstat>()].per_run_findings["r1"].findings
            ["compact_stall"];
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].rule_name, "Large Folio Write Compaction Stalls");
        assert_eq!(found[0].score, Score::Poor.as_f64());
        for part in [
            "Kernel 6.12.115-140.210.amzn2023.aarch64 in r1",
            "averaged 2.3 per second",
            "45% of memory",
        ] {
            assert!(found[0].description.contains(part), "{part}");
        }
    }

    #[test]
    fn skips_large_folio_fixed_kernel() {
        assert!(!run_large_folio_rule(
            "6.12.120",
            vec![0.0, 4.0, 3.0],
            vec![40.0, 45.0, 50.0],
        ));
    }

    #[test]
    fn skips_large_folio_few_stalls() {
        assert!(!run_large_folio_rule(
            "6.12.115-140.210.amzn2023.aarch64",
            vec![0.0, 1.0, 2.0],
            vec![40.0, 45.0, 50.0],
        ));
    }

    #[test]
    fn skips_large_folio_small_page_tables() {
        assert!(!run_large_folio_rule(
            "6.12.115-140.210.amzn2023.aarch64",
            vec![10.0, 12.0, 14.0],
            vec![0.0, 0.0, 0.0],
        ));
    }

    #[test]
    fn large_folio_thresholds_are_inclusive() {
        let kernel = "6.12.115-140.210.amzn2023.aarch64";
        assert!(run_large_folio_rule(
            kernel,
            vec![LARGE_FOLIO_MIN_COMPACT_STALL_AVG; 3],
            vec![LARGE_FOLIO_MIN_PAGE_TABLE_PERCENT; 3],
        ));
        assert!(!run_large_folio_rule(
            kernel,
            vec![LARGE_FOLIO_MIN_COMPACT_STALL_AVG - 0.1; 3],
            vec![LARGE_FOLIO_MIN_PAGE_TABLE_PERCENT; 3],
        ));
        assert!(!run_large_folio_rule(
            kernel,
            vec![LARGE_FOLIO_MIN_COMPACT_STALL_AVG; 3],
            vec![LARGE_FOLIO_MIN_PAGE_TABLE_PERCENT - 0.1; 3],
        ));
    }

    #[test]
    fn large_folio_finding_goes_to_affected_run_only() {
        let run = |name, kernel_version| LargeFolioRun {
            name,
            kernel_version,
            compact_stall: vec![0.0, 4.0, 3.0],
            page_table_percent: vec![40.0, 45.0, 50.0],
        };
        let runs = vec![
            run("fixed", Some("6.12.120")),
            run("affected", Some("6.12.115-140.210.amzn2023.aarch64")),
            run("no_version", None),
        ];
        assert_eq!(large_folio_finding_runs(runs, true), vec!["affected"]);
    }

    #[test]
    fn skips_large_folio_without_meminfo() {
        let run = LargeFolioRun {
            name: "r1",
            kernel_version: Some("6.12.115-140.210.amzn2023.aarch64"),
            compact_stall: vec![0.0, 4.0, 3.0],
            page_table_percent: vec![40.0, 45.0, 50.0],
        };
        assert!(large_folio_finding_runs(vec![run], false).is_empty());
    }

    #[test]
    fn skips_large_folio_without_metric() {
        let si = kv_data(vec![(
            "r1",
            vec![("Kernel Version", "6.12.115-140.210.amzn2023.aarch64")],
        )]);
        for (vmstat_metric, meminfo_metric) in [
            ("compact_fail", "PageTables_Memory_Percent"),
            ("compact_stall", "MemTotal"),
        ] {
            let vmstat = time_series_data(
                get_data_name_from_type::<Vmstat>(),
                vmstat_metric,
                vec![("r1", vec![50.0; 3])],
            );
            let meminfo = time_series_data(
                get_data_name_from_type::<MeminfoData>(),
                meminfo_metric,
                vec![("r1", vec![50.0; 3])],
            );
            let mut all: HashMap<String, &ProcessedData> = HashMap::new();
            all.insert(get_data_name_from_type::<SystemInfo>().to_string(), &si);
            all.insert(get_data_name_from_type::<Vmstat>().to_string(), &vmstat);
            all.insert(
                get_data_name_from_type::<MeminfoData>().to_string(),
                &meminfo,
            );
            let mut findings = HashMap::new();
            let mut acc = ProcessedDataAccessor::new();
            LargeFolioCompactionStallRule.analyze(&mut findings, &all, &mut acc);
            assert!(findings.is_empty(), "{vmstat_metric}, {meminfo_metric}");
        }
    }

    #[test]
    fn large_folio_message_lists_every_fixed_release() {
        for ((major, minor), sublevel) in LARGE_FOLIO_FIX_STABLE_RELEASES {
            let release = format!("{major}.{minor}.{sublevel}");
            assert!(
                LARGE_FOLIO_COMPACTION_MESSAGE.contains(&release),
                "{release}"
            );
        }
        assert!(LARGE_FOLIO_COMPACTION_MESSAGE.contains("7.4-rc2"));
    }

    struct LargePageRun<'a> {
        name: &'a str,
        page_size: Option<&'a str>,
        mem_total: Vec<f64>,
        mem_available: Vec<f64>,
    }

    fn large_page_findings(runs: Vec<LargePageRun>) -> HashMap<String, DataFindings> {
        let si = kv_data(
            runs.iter()
                .map(|r| {
                    (
                        r.name,
                        r.page_size.map(|v| ("Page Size", v)).into_iter().collect(),
                    )
                })
                .collect(),
        );
        let mut meminfo = ProcessedData::new(get_data_name_from_type::<MeminfoData>().to_string());
        meminfo.data_format = DataFormat::TimeSeries;
        for r in &runs {
            let mut ts = TimeSeriesData {
                timestamps: (0..r.mem_total.len() as i64).map(|i| i * 1000).collect(),
                ..Default::default()
            };
            for (metric_name, values) in [
                ("MemTotal", &r.mem_total),
                ("MemAvailable", &r.mem_available),
            ] {
                let mut metric = TimeSeriesMetric::new(metric_name.to_string());
                metric.series.push(Series {
                    series_name: "values".to_string(),
                    values: values.clone(),
                    is_aggregate: false,
                });
                ts.metrics.insert(metric_name.to_string(), metric);
            }
            meminfo
                .runs
                .insert(r.name.to_string(), AperfData::TimeSeries(ts));
        }
        let mut all: HashMap<String, &ProcessedData> = HashMap::new();
        all.insert(get_data_name_from_type::<SystemInfo>().to_string(), &si);
        all.insert(
            get_data_name_from_type::<MeminfoData>().to_string(),
            &meminfo,
        );
        let mut findings = HashMap::new();
        let mut acc = ProcessedDataAccessor::new();
        LargePageLowMemoryRule.analyze(&mut findings, &all, &mut acc);
        findings
    }

    fn large_page_finding_runs(runs: Vec<LargePageRun>) -> Vec<String> {
        let mut fired: Vec<String> = large_page_findings(runs)
            .get(get_data_name_from_type::<MeminfoData>())
            .map(|f| f.per_run_findings.keys().cloned().collect())
            .unwrap_or_default();
        fired.sort();
        fired
    }

    fn large_page_run<'a>(
        name: &'a str,
        page_size: Option<&'a str>,
        mem_available: Vec<f64>,
    ) -> LargePageRun<'a> {
        LargePageRun {
            name,
            page_size,
            mem_total: vec![100.0; mem_available.len()],
            mem_available,
        }
    }

    #[test]
    fn triggers_large_page_low_memory() {
        let run = large_page_run("r1", Some("65536 bytes"), vec![50.0, 8.0, 30.0]);
        let findings = large_page_findings(vec![run]);
        let found = &findings[get_data_name_from_type::<MeminfoData>()].per_run_findings["r1"]
            .findings["MemAvailable"];
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].rule_name, "64 KiB Pages With Low Available Memory");
        assert_eq!(found[0].score, Score::Concerning.as_f64());
        assert!(found[0].description.contains("fell to 8% of total memory"));
    }

    #[test]
    fn large_page_threshold_is_inclusive() {
        let at_limit = large_page_run(
            "r1",
            Some("65536 bytes"),
            vec![LARGE_PAGE_MAX_AVAILABLE_PERCENT],
        );
        assert_eq!(large_page_finding_runs(vec![at_limit]), vec!["r1"]);
        let above_limit = large_page_run(
            "r1",
            Some("65536 bytes"),
            vec![LARGE_PAGE_MAX_AVAILABLE_PERCENT + 0.1],
        );
        assert!(large_page_finding_runs(vec![above_limit]).is_empty());
    }

    #[test]
    fn large_page_finding_goes_to_affected_run_only() {
        let runs = vec![
            large_page_run("small_pages", Some("4096 bytes"), vec![5.0]),
            large_page_run("enough_memory", Some("65536 bytes"), vec![40.0]),
            large_page_run("no_page_size", None, vec![5.0]),
            large_page_run("affected", Some("65536 bytes"), vec![5.0]),
        ];
        assert_eq!(large_page_finding_runs(runs), vec!["affected"]);
    }

    #[test]
    fn skips_large_page_without_meminfo() {
        let si = kv_data(vec![("r1", vec![("Page Size", "65536 bytes")])]);
        let mut all: HashMap<String, &ProcessedData> = HashMap::new();
        all.insert(get_data_name_from_type::<SystemInfo>().to_string(), &si);
        let mut findings = HashMap::new();
        let mut acc = ProcessedDataAccessor::new();
        LargePageLowMemoryRule.analyze(&mut findings, &all, &mut acc);
        assert!(findings.is_empty());
    }
}
