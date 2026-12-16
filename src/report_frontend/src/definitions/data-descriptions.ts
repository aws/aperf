import { DataType } from "./types";
import { SYSTEMINFO_DATA_DESCRIPTION } from "./data-descriptions/systeminfo";
import { CPU_UTILIZATION_DATA_DESCRIPTION } from "./data-descriptions/cpu-utilization";
import { PROCESSES_DATA_DESCRIPTION } from "./data-descriptions/processes";
import { PERF_STAT_DATA_DESCRIPTION } from "./data-descriptions/perf-stat";
import { MEMALLOC_DATA_DESCRIPTION } from "./data-descriptions/memalloc";
import { MEMINFO_DATA_DESCRIPTION } from "./data-descriptions/meminfo";
import { VMSTAT_DATA_DESCRIPTION } from "./data-descriptions/vmstat";
import { INTERRUPTS_DATA_DESCRIPTION } from "./data-descriptions/interrupts";
import { DISKSTATS_DATA_DESCRIPTION } from "./data-descriptions/diskstats";
import { NETSTAT_DATA_DESCRIPTION } from "./data-descriptions/netstat";
import { ENA_STAT_DATA_DESCRIPTION } from "./data-descriptions/ena-stat";
import { EFA_STAT_DATA_DESCRIPTION } from "./data-descriptions/efa-stat";
import { NUMASTAT_DATA_DESCRIPTION } from "./data-descriptions/numastat";
import { KERNEL_CONFIG_DATA_DESCRIPTION } from "./data-descriptions/kernel-config";
import { SYSCTL_DATA_DESCRIPTION } from "./data-descriptions/sysctl";
import { MEM_SETTINGS_DATA_DESCRIPTION } from "./data-descriptions/mem-settings";
import { PERF_PROFILE_DATA_DESCRIPTION } from "./data-descriptions/perf-profile";
import { JAVA_PROFILE_DATA_DESCRIPTION } from "./data-descriptions/java-profile";
import { HOTLINE_DATA_DESCRIPTION } from "./data-descriptions/hotline";
import { APERF_RUNLOG_DATA_DESCRIPTION } from "./data-descriptions/aperf-runlog";
import { APERF_STATS_DATA_DESCRIPTION } from "./data-descriptions/aperf-stats";

export type DesiredValue = "higher" | "lower" | "moderate" | "fixed" | "depends";

export interface DataDescription {
  /**
   * Human-readable name of the data type - used as the data page's title
   */
  readonly readableName: string;
  /**
   * Short description of the data type
   */
  readonly summary: string;
  /**
   * (For time-series data only) the default unit to be used in all metric graphs
   */
  readonly defaultUnit?: string;
  /**
   * The default helpful links to be shown in all help panels
   */
  readonly defaultHelpfulLinks?: string[];
  /**
   * Configuration of every included data
   */
  readonly fieldDescriptions: {
    [key in string]: {
      /**
       * Human-readable name of the data - used as the help panel's title
       */
      readonly readableName: string;
      /**
       * The content of the help panel
       */
      readonly description: string;
      /**
       * (For time-series data only) The unit to be used in the metric graph (overrides the data type's default unit)
       */
      readonly unit?: string;
      /**
       * (For time-series data only) Whether the metric should be higher or lower for better performance
       */
      readonly desired?: DesiredValue;
      /**
       * Optimization guides in markdown source - all guides will be concatenated with an empty line. Look for
       * the appropriate optimization guides in data-descriptions/optimization-guides.ts
       */
      readonly optimization?: string[];
      /**
       * The list of helpful links to be shown in the help panel (extends the data type's default helpful links)
       */
      readonly helpfulLinks?: string[];
    };
  };
}

export const DATA_DESCRIPTIONS: { [key in DataType]: DataDescription } = {
  systeminfo: SYSTEMINFO_DATA_DESCRIPTION,
  cpu_utilization: CPU_UTILIZATION_DATA_DESCRIPTION,
  processes: PROCESSES_DATA_DESCRIPTION,
  perf_stat: PERF_STAT_DATA_DESCRIPTION,
  memalloc: MEMALLOC_DATA_DESCRIPTION,
  meminfo: MEMINFO_DATA_DESCRIPTION,
  vmstat: VMSTAT_DATA_DESCRIPTION,
  interrupts: INTERRUPTS_DATA_DESCRIPTION,
  diskstats: DISKSTATS_DATA_DESCRIPTION,
  netstat: NETSTAT_DATA_DESCRIPTION,
  ena_stat: ENA_STAT_DATA_DESCRIPTION,
  efa_stat: EFA_STAT_DATA_DESCRIPTION,
  numastat: NUMASTAT_DATA_DESCRIPTION,
  kernel_config: KERNEL_CONFIG_DATA_DESCRIPTION,
  sysctl: SYSCTL_DATA_DESCRIPTION,
  mem_settings: MEM_SETTINGS_DATA_DESCRIPTION,
  perf_profile: PERF_PROFILE_DATA_DESCRIPTION,
  java_profile: JAVA_PROFILE_DATA_DESCRIPTION,
  hotline: HOTLINE_DATA_DESCRIPTION,
  aperf_runlog: APERF_RUNLOG_DATA_DESCRIPTION,
  aperf_stats: APERF_STATS_DATA_DESCRIPTION,
};
