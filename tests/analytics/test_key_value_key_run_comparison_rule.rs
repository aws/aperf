use aperf::analytics::key_value_key_run_comparison_rule::KeyValueKeyRunComparisonRule;
use aperf::analytics::{Analyze, DataFindings, Score, BASE_RUN_NAME};
use aperf::data::common::data_formats::AperfData;
use aperf::data::common::processed_data_accessor::ProcessedDataAccessor;
use aperf::data::systeminfo::SystemInfo;
use aperf::data::AnalyzeData;

use super::test_helpers::{create_key_value_data, create_processed_data, DataFindingsExt};

fn set_base_run(name: &str) {
    *BASE_RUN_NAME.lock().unwrap() = name.to_string();
}

#[test]
fn test_values_match_across_runs() {
    set_base_run("run1");

    let kv_data1 = create_key_value_data(vec![("test_key", "same_value")]);
    let kv_data2 = create_key_value_data(vec![("test_key", "same_value")]);
    let mut processed_data = create_processed_data(
        "test_data",
        vec![
            ("run1", AperfData::KeyValue(kv_data1)),
            ("run2", AperfData::KeyValue(kv_data2)),
        ],
    );

    let rule = KeyValueKeyRunComparisonRule {
        rule_name: "test_rule",
        key: "test_key",
        same_value: |value, base_value| value == base_value,
        score: Score::Bad.as_f64(),
        message: "Test message",
    };

    let mut findings = DataFindings::default();
    rule.analyze(
        &mut findings,
        &mut processed_data,
        &mut ProcessedDataAccessor::new(),
    );

    assert_eq!(findings.num_runs_with_findings(), 0);
}

#[test]
fn test_values_differ_across_runs() {
    set_base_run("run1");

    let kv_data1 = create_key_value_data(vec![("test_key", "value1")]);
    let kv_data2 = create_key_value_data(vec![("test_key", "value2")]);
    let mut processed_data = create_processed_data(
        "test_data",
        vec![
            ("run1", AperfData::KeyValue(kv_data1)),
            ("run2", AperfData::KeyValue(kv_data2)),
        ],
    );

    let rule = KeyValueKeyRunComparisonRule {
        rule_name: "test_rule",
        key: "test_key",
        same_value: |value, base_value| value == base_value,
        score: Score::Bad.as_f64(),
        message: "Test message",
    };

    let mut findings = DataFindings::default();
    rule.analyze(
        &mut findings,
        &mut processed_data,
        &mut ProcessedDataAccessor::new(),
    );

    assert_eq!(findings.num_runs_with_findings(), 1);
    assert!(findings.has_findings_for_run("run2"));
}

#[test]
fn test_key_missing_in_non_base_run() {
    set_base_run("run1");

    let kv_data1 = create_key_value_data(vec![("test_key", "value1")]);
    let kv_data2 = create_key_value_data(vec![("other_key", "value2")]);
    let mut processed_data = create_processed_data(
        "test_data",
        vec![
            ("run1", AperfData::KeyValue(kv_data1)),
            ("run2", AperfData::KeyValue(kv_data2)),
        ],
    );

    let rule = KeyValueKeyRunComparisonRule {
        rule_name: "test_rule",
        key: "test_key",
        same_value: |value, base_value| value == base_value,
        score: Score::Bad.as_f64(),
        message: "Test message",
    };

    let mut findings = DataFindings::default();
    rule.analyze(
        &mut findings,
        &mut processed_data,
        &mut ProcessedDataAccessor::new(),
    );

    assert_eq!(findings.num_runs_with_findings(), 1);
    assert!(findings.has_findings_for_run("run2"));
}

#[test]
fn test_key_missing_in_base_run() {
    set_base_run("run1");

    let kv_data1 = create_key_value_data(vec![("other_key", "value1")]);
    let kv_data2 = create_key_value_data(vec![("test_key", "value2")]);
    let mut processed_data = create_processed_data(
        "test_data",
        vec![
            ("run1", AperfData::KeyValue(kv_data1)),
            ("run2", AperfData::KeyValue(kv_data2)),
        ],
    );

    let rule = KeyValueKeyRunComparisonRule {
        rule_name: "test_rule",
        key: "test_key",
        same_value: |value, base_value| value == base_value,
        score: Score::Bad.as_f64(),
        message: "Test message",
    };

    let mut findings = DataFindings::default();
    rule.analyze(
        &mut findings,
        &mut processed_data,
        &mut ProcessedDataAccessor::new(),
    );

    assert_eq!(findings.num_runs_with_findings(), 0);
}

#[test]
fn test_multiple_non_base_runs() {
    set_base_run("run1");

    let kv_data1 = create_key_value_data(vec![("test_key", "base_value")]);
    let kv_data2 = create_key_value_data(vec![("test_key", "base_value")]);
    let kv_data3 = create_key_value_data(vec![("test_key", "different_value")]);
    let mut processed_data = create_processed_data(
        "test_data",
        vec![
            ("run1", AperfData::KeyValue(kv_data1)),
            ("run2", AperfData::KeyValue(kv_data2)),
            ("run3", AperfData::KeyValue(kv_data3)),
        ],
    );

    let rule = KeyValueKeyRunComparisonRule {
        rule_name: "test_rule",
        key: "test_key",
        same_value: |value, base_value| value == base_value,
        score: Score::Bad.as_f64(),
        message: "Test message",
    };

    let mut findings = DataFindings::default();
    rule.analyze(
        &mut findings,
        &mut processed_data,
        &mut ProcessedDataAccessor::new(),
    );

    assert_eq!(findings.num_runs_with_findings(), 1);
    assert!(!findings.has_findings_for_run("run1"));
    assert!(!findings.has_findings_for_run("run2"));
    assert!(findings.has_findings_for_run("run3"));
}

#[test]
fn test_kernel_versions_differing_only_in_cpu_architecture_match() {
    set_base_run("run1");

    let kernel_version = |version| create_key_value_data(vec![("Kernel Version", version)]);
    let mut processed_data = create_processed_data(
        "systeminfo",
        vec![
            (
                "run1",
                AperfData::KeyValue(kernel_version("6.12.120-145.219.amzn2023.aarch64")),
            ),
            (
                "run2",
                AperfData::KeyValue(kernel_version("6.12.120-145.219.amzn2023.x86_64")),
            ),
            (
                "run3",
                AperfData::KeyValue(kernel_version("6.12.121-146.220.amzn2023.x86_64")),
            ),
        ],
    );

    // The real Kernel Version Mismatch rule; the other systeminfo rules have no data here
    let mut findings = DataFindings::default();
    let mut processed_data_accessor = ProcessedDataAccessor::new();
    for rule in SystemInfo::new().get_analytical_rules() {
        rule.analyze(
            &mut findings,
            &mut processed_data,
            &mut processed_data_accessor,
        );
    }

    assert_eq!(findings.num_runs_with_findings(), 1);
    assert!(!findings.has_findings_for_run("run2"));
    assert!(findings.has_findings_for_run("run3"));
}
