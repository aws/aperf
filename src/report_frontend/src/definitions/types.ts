export const ALL_DATA_TYPES = [
  "systeminfo",
  "cpu_utilization",
  "processes",
  "perf_stat",
  "meminfo",
  "memalloc",
  "vmstat",
  "interrupts",
  "diskstats",
  "netstat",
  "ena_stat",
  "efa_stat",
  "numastat",
  "kernel_config",
  "sysctl",
  "mem_settings",
  "perf_profile",
  "java_profile",
  "hotline",
  "aperf_runlog",
  "aperf_stats",
] as const;
export type DataType = (typeof ALL_DATA_TYPES)[number];

export type DataFormat = "time_series" | "key_value" | "text" | "profile" | "graph" | "unknown";

// See src/data/data_formats.rs
export type AperfData = TimeSeriesData | KeyValueData | TextData | ProfilingData | GraphData;

export interface ReportData {
  readonly data_name: DataType;
  readonly data_format: DataFormat;
  readonly runs: { [key in string]: AperfData };
  readonly run_errors?: { [key in string]: string };
}

// TimeSeriesData and TimeSeriesMetric below are in their storage format.
// Refer to how they are written into JSONs in src/data/common/processed_data_accessor.rs
export interface TimeSeriesData {
  readonly timestamps: number[];
  readonly metrics: { [key in string]: TimeSeriesMetric };
  readonly sorted_metric_names: string[];
}

export interface TimeSeriesMetric {
  readonly metric_name: string;
  /** The names of all series */
  readonly series: string[];
  /** The series whose statistics are the metric's, which is its aggregate if it has one */
  readonly default_stats_series_idx: number;
  /** The values of all series at the times of the run, see decodeSeriesValues */
  readonly values: string[];
  readonly value_range: number[];
  readonly stats: Statistics;
}

export interface KeyValueData {
  readonly key_value_groups: { [key in string]: KeyValueGroup };
}

export interface KeyValueGroup {
  readonly key_values: { [key in string]: string };
}

export interface TextData {
  readonly lines: string[];
}

export interface ProfilingData {
  readonly profilers: { [key in string]: Profiler };
}

export interface Profiler {
  readonly start_time_ms: number;
  readonly block_width_ms: number;
  readonly metadata: KeyValueData;
  readonly packed_profiles: { [key in string]: PackedProfile };
}

/**
 * A profile in the packed format of the run data and the report. The call tree nodes are in depth-first order (node 0
 * is the root), and the parent of a node is the closest preceding node that is one level shallower.
 *
 * `data` holds the base64 chunks of a zlib stream: the UTF-8 length of every frame name (`num_frames`) and then the
 * names, the frame id and the depth of every node (`num_nodes` each), and then for every thread state, in the order
 * of `thread_states`: its block offset deltas
 * (`num_blocks`), and its leaf nodes and their counts (its blocks size each). The leaf nodes are in block order,
 * and in every block sorted by node id, with every node id after the first of a block stored as the delta from the
 * previous one.
 */
export interface PackedProfile {
  readonly num_frames: number;
  readonly num_nodes: number;
  readonly num_blocks: number;
  readonly thread_states: number[];
  readonly blocks_sizes: number[];
  readonly data: string[];
}

// TODO: GraphData is a temporary format used only by hotline. It will be
//       replaced by new data format.
export interface GraphData {
  readonly graph_groups: GraphGroup[];
}

export interface GraphGroup {
  readonly group_name: string;
  readonly graphs: { [key in string]: GraphInfo };
}

export interface GraphInfo {
  readonly graph_name: string;
  readonly graph_path: string;
  readonly graph_size?: number;
}

export const ALL_STATS = ["avg", "std", "min", "max", "p50", "p90", "p99", "p99_9"] as const;
export type Stat = (typeof ALL_STATS)[number];
export type Statistics = { [key in Stat]: number };

// See src/analytics/mod.rs
export interface DataFindings {
  readonly per_run_findings: { [key in string]: RunFindings };
}

export interface RunFindings {
  readonly findings: { [key in string]: AnalyticalFinding[] };
}

export interface AnalyticalFinding {
  readonly rule_name: string;
  readonly score: number;
  readonly description: string;
  readonly message: string;
}

export interface DataPageProps {
  readonly dataType: DataType;
}

export interface TimeSeriesMetricProps {
  readonly dataType: DataType;
  readonly runName: string;
  readonly metricName: string;
}

/// The CPU IDs a run collected data for. The IDs are sorted but not necessarily
/// contiguous: an offline CPU leaves a gap, so they cannot be treated as 0..N-1.
export type CpuIdsPerRun = { [key in string]: number[] };
/// The CPUs currently selected for display, held as a set of CPU IDs rather than
/// a positional array so that a gap in the IDs cannot shift the selection.
export type SelectedCpusPerRun = { [key in string]: { aggregate: boolean; cpus: Set<number> } };

export const ALL_FINDING_TYPES = ["negative", "zero", "positive"] as const;
export type FindingType = (typeof ALL_FINDING_TYPES)[number];

export type SplitPanelType = "analytical" | "statistical";
