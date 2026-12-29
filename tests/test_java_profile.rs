use aperf::data::common::data_formats::AperfData;
use aperf::data::java_profile::JavaProfile;
use aperf::data::ProcessData;
use aperf::data_processing::ReportParams;
use aperf::profiling::{Profiler, ThreadState};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

fn setup_test_env() -> (TempDir, PathBuf, PathBuf, ReportParams) {
    let temp_dir = TempDir::new().unwrap();
    let data_dir = temp_dir.path().to_path_buf();
    let report_dir = temp_dir.path().join("report");
    fs::create_dir_all(&report_dir).unwrap();
    fs::create_dir_all(report_dir.join("data/js")).unwrap();

    let params = ReportParams {
        run_data_dir: data_dir.clone(),
        tmp_dir: temp_dir.path().to_path_buf(),
        report_dir: report_dir.clone(),
        run_name: "test_run".to_string(),
        collection_start: None,
        collection_end: None,
        interval: 1,
        pmu_counter_mode: String::new(),
        aperf_process_pids: Vec::new(),
        page_size: 0,
        perf_event_mux_interval_ms: 0,
    };

    (temp_dir, data_dir, report_dir, params)
}

fn create_jps_map(data_dir: &Path, run_name: &str, process_map: HashMap<String, Vec<String>>) {
    let jps_map_content = serde_json::to_string(&process_map).unwrap();
    fs::write(
        data_dir.join(format!("{}-jps-map.json", run_name)),
        jps_map_content,
    )
    .unwrap();
}

/// Writes the profiler data of a JVM as a recording does, with a cpu profile only.
fn create_profiler_data(data_dir: &Path, pid: &str) {
    let mut profiler = Profiler::new_with_block_width(0, 20);
    let frames = ["main".to_string()];
    profiler.insert_stack("cpu", ThreadState::AsyncDefault, &frames, &[(0, 1)]);
    profiler.finish_build();
    fs::write(
        data_dir.join(format!("java_profiler_data_{}.json", pid)),
        serde_json::to_string(&profiler).unwrap(),
    )
    .unwrap();
}

/// Writes a jfrconv HTML graph, as old versions of APerf did.
fn create_html_file(data_dir: &Path, run_name: &str, pid: &str, metric: &str) {
    let filename = if metric == "legacy" {
        format!("{}-java-flamegraph-{}.html", run_name, pid)
    } else {
        format!("{}-java-profile-{}-{}.html", run_name, pid, metric)
    };
    fs::write(
        data_dir.join(&filename),
        format!("<html>Test {} profile for PID {}</html>", metric, pid),
    )
    .unwrap();
}

fn sorted_keys<V>(map: &HashMap<String, V>) -> Vec<&str> {
    let mut keys: Vec<&str> = map.keys().map(String::as_str).collect();
    keys.sort();
    keys
}

#[test]
fn test_process_raw_data_with_valid_files() {
    let (_temp_dir, data_dir, _report_dir, params) = setup_test_env();

    let mut process_map = HashMap::new();
    process_map.insert("12345".to_string(), vec!["TestApp".to_string()]);
    process_map.insert("67890".to_string(), vec!["AnotherApp".to_string()]);

    create_jps_map(&data_dir, &params.run_name, process_map.clone());
    for pid in process_map.keys() {
        create_profiler_data(&data_dir, pid);
    }

    let mut java_profile = JavaProfile::new();
    let result = java_profile.process_raw_data(&params, vec![]);

    let Ok(AperfData::Profile(mut profiling_data)) = result else {
        panic!("expected profiling data");
    };
    assert_eq!(
        sorted_keys(&profiling_data.profilers),
        ["AnotherApp", "TestApp"]
    );
    // The recorded cpu profile is kept, and the other metrics get an empty profile so the
    // frontend renders a tab for each of them.
    for profiler in profiling_data.profilers.values_mut() {
        assert_eq!(
            sorted_keys(&profiler.packed_profiles),
            ["alloc", "cpu", "wall"]
        );
        for (metric, samples) in [("cpu", 1), ("alloc", 0), ("wall", 0)] {
            assert_eq!(profiler.get_total_samples(metric, &[]), samples, "{metric}");
        }
    }
}

#[test]
fn test_process_raw_data_with_missing_jps_map() {
    let (_temp_dir, data_dir, _report_dir, params) = setup_test_env();
    // Without the jps map no JVM is known, so its profiler data isn't read
    create_profiler_data(&data_dir, "12345");

    let mut java_profile = JavaProfile::new();
    let result = java_profile.process_raw_data(&params, vec![]);

    let Ok(AperfData::Graph(graph_data)) = result else {
        panic!("expected the fallback graph data");
    };
    assert!(graph_data
        .graph_groups
        .iter()
        .all(|graph_group| graph_group.graphs.is_empty()));
}

#[test]
fn test_process_raw_data_with_duplicate_jvm_names() {
    let (_temp_dir, data_dir, _report_dir, params) = setup_test_env();

    let mut process_map = HashMap::new();
    process_map.insert("12345".to_string(), vec!["TestApp".to_string()]);
    process_map.insert("67890".to_string(), vec!["TestApp".to_string()]);
    process_map.insert("11111".to_string(), vec!["TestApp".to_string()]);

    create_jps_map(&data_dir, &params.run_name, process_map.clone());
    for pid in process_map.keys() {
        create_profiler_data(&data_dir, pid);
    }

    let mut java_profile = JavaProfile::new();
    let result = java_profile.process_raw_data(&params, vec![]);

    let Ok(AperfData::Profile(profiling_data)) = result else {
        panic!("expected profiling data");
    };
    assert_eq!(
        sorted_keys(&profiling_data.profilers),
        ["TestApp", "TestApp (1)", "TestApp (2)"]
    );
}

#[test]
fn test_process_raw_data_with_missing_profiler_data() {
    let (_temp_dir, data_dir, _report_dir, params) = setup_test_env();

    let mut process_map = HashMap::new();
    process_map.insert("12345".to_string(), vec!["TestApp".to_string()]);
    process_map.insert("67890".to_string(), vec!["AnotherApp".to_string()]);

    create_jps_map(&data_dir, &params.run_name, process_map);
    // Only one JVM has profiler data
    create_profiler_data(&data_dir, "12345");

    let mut java_profile = JavaProfile::new();
    let result = java_profile.process_raw_data(&params, vec![]);

    let Ok(AperfData::Profile(profiling_data)) = result else {
        panic!("expected profiling data");
    };
    assert_eq!(sorted_keys(&profiling_data.profilers), ["TestApp"]);
}

#[test]
fn test_process_raw_data_falls_back_to_graph_data() {
    let (_temp_dir, data_dir, report_dir, params) = setup_test_env();

    // An old run: jfrconv HTML graphs of JVMs with the same names, some missing, and no
    // profiler data
    let mut process_map = HashMap::new();
    process_map.insert("1001".to_string(), vec!["App".to_string()]);
    process_map.insert("1002".to_string(), vec!["App".to_string()]);
    process_map.insert("1003".to_string(), vec!["App".to_string()]);
    process_map.insert("1004".to_string(), vec!["App".to_string()]);
    process_map.insert("1005".to_string(), vec!["App".to_string()]);
    process_map.insert("1006".to_string(), vec!["App".to_string()]);
    process_map.insert("2001".to_string(), vec!["Service".to_string()]);
    process_map.insert("2002".to_string(), vec!["Service".to_string()]);

    create_jps_map(&data_dir, &params.run_name, process_map);

    // Create files selectively - some metrics missing for some processes
    create_html_file(&data_dir, &params.run_name, "1001", "cpu");
    create_html_file(&data_dir, &params.run_name, "1002", "cpu");
    create_html_file(&data_dir, &params.run_name, "1003", "cpu");
    create_html_file(&data_dir, &params.run_name, "1004", "cpu");
    create_html_file(&data_dir, &params.run_name, "1005", "cpu");
    create_html_file(&data_dir, &params.run_name, "1006", "cpu");
    create_html_file(&data_dir, &params.run_name, "2002", "cpu");
    create_html_file(&data_dir, &params.run_name, "1001", "alloc");
    create_html_file(&data_dir, &params.run_name, "1004", "alloc");
    create_html_file(&data_dir, &params.run_name, "1005", "alloc");
    create_html_file(&data_dir, &params.run_name, "2001", "alloc");
    create_html_file(&data_dir, &params.run_name, "2002", "alloc");
    create_html_file(&data_dir, &params.run_name, "1003", "wall");
    create_html_file(&data_dir, &params.run_name, "1004", "wall");
    create_html_file(&data_dir, &params.run_name, "1006", "wall");
    create_html_file(&data_dir, &params.run_name, "2002", "wall");
    create_html_file(&data_dir, &params.run_name, "2001", "legacy");
    create_html_file(&data_dir, &params.run_name, "2002", "legacy");

    let mut java_profile = JavaProfile::new();
    let result = java_profile.process_raw_data(&params, vec![]);

    let Ok(AperfData::Graph(graph_data)) = result else {
        panic!("expected the graph data of an old run");
    };
    // Each metric has the graphs created above, and every JVM has a graph under its deduped name
    let num_graphs = |group_name: &str| {
        graph_data
            .graph_groups
            .iter()
            .find(|graph_group| graph_group.group_name == group_name)
            .map_or(0, |graph_group| graph_group.graphs.len())
    };
    assert_eq!(
        ["cpu", "alloc", "wall", "legacy"].map(num_graphs),
        [7, 5, 4, 2]
    );
    let mut names: Vec<&str> = graph_data
        .graph_groups
        .iter()
        .flat_map(|graph_group| graph_group.graphs.keys().map(String::as_str))
        .collect();
    names.sort();
    names.dedup();
    assert_eq!(
        names,
        [
            "App",
            "App (1)",
            "App (2)",
            "App (3)",
            "App (4)",
            "App (5)",
            "Service",
            "Service (1)"
        ]
    );

    // Verify the jfrconv-generated HTML files were copied to the report data dir.
    // Counts mirror the per-metric file creations above.
    let js_dir = report_dir.join("data/js");
    let cpu_files: Vec<_> = ["1001", "1002", "1003", "1004", "1005", "1006", "2002"]
        .iter()
        .filter(|pid| {
            js_dir
                .join(format!("test_run-java-profile-{}-cpu.html", pid))
                .exists()
        })
        .collect();
    assert_eq!(cpu_files.len(), 7);

    let alloc_files: Vec<_> = ["1001", "1004", "1005", "2001", "2002"]
        .iter()
        .filter(|pid| {
            js_dir
                .join(format!("test_run-java-profile-{}-alloc.html", pid))
                .exists()
        })
        .collect();
    assert_eq!(alloc_files.len(), 5);

    let wall_files: Vec<_> = ["1003", "1004", "1006", "2002"]
        .iter()
        .filter(|pid| {
            js_dir
                .join(format!("test_run-java-profile-{}-wall.html", pid))
                .exists()
        })
        .collect();
    assert_eq!(wall_files.len(), 4);

    let legacy_files: Vec<_> = ["2001", "2002"]
        .iter()
        .filter(|pid| {
            js_dir
                .join(format!("test_run-java-flamegraph-{}.html", pid))
                .exists()
        })
        .collect();
    assert_eq!(legacy_files.len(), 2);
}
