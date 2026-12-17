use crate::analytics::rule_templates::time_series_data_point_threshold_rule::time_series_data_point_threshold;
use crate::analytics::rule_templates::time_series_stat_intra_run_comparison_rule::time_series_stat_intra_run_comparison;
use crate::analytics::rule_templates::time_series_stat_threshold_rule::time_series_stat_threshold;
use crate::analytics::{
    AnalyticalRule, Score, TimeSeriesDataPointThresholdRule, TimeSeriesStatIntraRunComparisonRule,
    TimeSeriesStatThresholdRule,
};
use crate::computations::{Comparator, Stat};
use crate::data::ena_stat::EnaStat;
use crate::data::AnalyzeData;

impl AnalyzeData for EnaStat {
    fn get_analytical_rules(&self) -> Vec<AnalyticalRule> {
        vec![
            time_series_data_point_threshold!(
                name: "Inbound Bandwidth Exceeded Instance Allowance",
                metric: "bw_in_allowance_exceeded",
                comparator: Comparator::Greater,
                threshold: 0.0,
                score: Score::Critical,
                message: "ENA queued or dropped packets because the instance's aggregate inbound bandwidth exceeded its allowance. Consider a larger instance size within the instance family, which raises this allowance, or scaling horizontally behind a load balancer to distribute the network load.",
            ),
            time_series_data_point_threshold!(
                name: "Outbound Bandwidth Exceeded Instance Allowance",
                metric: "bw_out_allowance_exceeded",
                comparator: Comparator::Greater,
                threshold: 0.0,
                score: Score::Critical,
                message: "ENA queued or dropped packets because the instance's aggregate outbound bandwidth exceeded its allowance. Consider a larger instance size within the instance family, which raises this allowance, or scaling horizontally behind a load balancer to distribute the network load.",
            ),
            time_series_data_point_threshold!(
                name: "PPS Exceeded Instance Allowance",
                metric: "pps_allowance_exceeded",
                comparator: Comparator::Greater,
                threshold: 0.0,
                score: Score::Critical,
                message: "ENA queued or dropped packets because the packets per second (PPS) exceeded the instance's allowance. The PPS allowance is enforced separately from the bandwidth allowance and can be exceeded while bandwidth is still under its allowance if the mean packet size is small. Consider a larger instance size within the instance family, which raises this allowance, or scaling horizontally behind a load balancer to distribute the network load.",
            ),
            time_series_data_point_threshold!(
                name: "Connection Tracking Exceeded Instance Allowance",
                metric: "conntrack_allowance_exceeded",
                comparator: Comparator::Greater,
                threshold: 0.0,
                score: Score::Critical,
                message: "ENA dropped packets because the instance exhausted its tracked session allowance. New sessions fail to establish until the session count drops below the allowance. Consider a larger instance size within the instance family, which raises this allowance, or scaling horizontally behind a load balancer to distribute the network load.",
            ),
            time_series_data_point_threshold!(
                name: "Link-Local Service Exceeded Instance Allowance",
                metric: "linklocal_allowance_exceeded",
                comparator: Comparator::Greater,
                threshold: 0.0,
                score: Score::Critical,
                message: "ENA dropped packets because the PPS to local services, such as the Route 53 DNS Resolver, the Instance Metadata Service and the Amazon Time Sync Service, exceeded its allowance. This allowance is the same on every instance size, and exceeding it often points to a design choice or misconfiguration. Consider caching DNS responses locally, reducing the rate of metadata queries, or using Route 53 Resolver endpoints for hybrid DNS.",
            ),
            time_series_data_point_threshold!(
                name: "Disabled ENA Express",
                metric: "ena_srd_mode",
                comparator: Comparator::Equal,
                threshold: 0.0,
                score: Score::Concerning,
                message: "ENA Express is disabled. Verify if this is expected.",
            ),
            time_series_data_point_threshold!(
                name: "Enabled ENA Express without UDP",
                metric: "ena_srd_mode",
                comparator: Comparator::Equal,
                threshold: 1.0,
                score: Score::Concerning,
                message: "ENA Express is enabled but only for TCP traffics. Verify if ENA Express with UDP needs to be enabled too.",
            ),
            time_series_data_point_threshold!(
                name: "Disabled ENA Express with Previously Enabled UDP",
                metric: "ena_srd_mode",
                comparator: Comparator::Equal,
                threshold: 2.0,
                score: Score::Bad,
                message: "ENA Express is disabled, but it was previously enabled with UDP support. Verify if this is expected.",
            ),
            time_series_data_point_threshold!(
                name: "ENA Express Enabled with UDP",
                metric: "ena_srd_mode",
                comparator: Comparator::Equal,
                threshold: 3.0,
                score: Score::Good,
                message: "ENA Express is enabled for both TCP and UDP.",
            ),
            time_series_stat_intra_run_comparison!(
                name: "Low SRD Usage Rate",
                baseline_metric: "ena_srd_tx_pkts",
                comparison_metric: "ena_srd_eligible_tx_pkts",
                stat: Stat::Average,
                comparator: Comparator::GreaterEqual,
                abs: false,
                delta_ratio: 0.3,
                score: Score::Poor,
                message: "A large number of SRD-eligible packets are not transmitted using SRD, potentially caused by resource utilization issues.",
            ),
            time_series_stat_threshold!(
                name: "High SRD Resource Utilization",
                metric: "ena_srd_resource_utilization",
                stat: Stat::P99,
                comparator: Comparator::Greater,
                threshold: 95.0,
                score: Score::Poor,
                message: "Concurrent SRD connections are having a high resource utilization, which can lead to fallback from SRD to standard ENA transmission and packet drops.",
            ),
        ]
    }
}
