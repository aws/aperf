import type { DataDescription } from "../data-descriptions";
import { APERF_KERNEL_TIME_INVESTIGATION, PERF_MULTIPLEXING_OVERHEAD_RECOMMENDATIONS } from "./optimization-guides";

export const APERF_STATS_DATA_DESCRIPTION: DataDescription = {
  readableName: "APerf Stats",
  summary:
    "APerf stats metrics measure the amount of time APerf spent on recording each data. Every graph contains the time of collecting the data from the system, the time of writing the data to the archive file, and the sum of both as the aggregate. The statistics of a metric graph accounts for the aggregate series.",
  defaultUnit: "Time (us)",
  fieldDescriptions: {
    processes_user_space_time: {
      readableName: "APerf Process User Space Time (utime)",
      description:
        "The aggregate CPU time consumed by the APerf process executing application code. The values are represented as the equivalent number of cores consumed by the process.",
      desired: "lower",
      unit: "Number of Cores",
    },
    processes_kernel_space_time: {
      readableName: "APerf Kernel Space Time",
      description:
        "The aggregate CPU time in kernel mode incurred by APerf's data collection (system calls, irqs, aperf bpf programs). The values are represented as the equivalent number of cores consumed.",
      desired: "lower",
      unit: "Number of Cores",
      optimization: [APERF_KERNEL_TIME_INVESTIGATION, PERF_MULTIPLEXING_OVERHEAD_RECOMMENDATIONS],
    },
    processes_number_threads: {
      readableName: "APerf Process Number of Threads (num_threads)",
      description: "The number of threads spwaned by the APerf process.",
      desired: "fixed",
    },
    processes_virtual_memory_size: {
      readableName: "APerf Process Virtual Memory Size (vsize)",
      description: "Total virtual memory used by the APerf process.",
      desired: "lower",
      unit: "Bytes",
    },
    processes_resident_set_size_bytes: {
      readableName: "APerf Process Resident Set Size Bytes (rss)",
      description:
        "Physical memory in bytes used by the APerf process. Converted from pages using sysconf(_SC_PAGESIZE).",
      desired: "lower",
      unit: "Bytes",
    },
    processes_resident_set_size: {
      readableName: "APerf Process Resident Set Size (rss)",
      description:
        "Physical memory in number of pages used by the APerf process. Multiply by page size to convert to bytes.",
      desired: "lower",
      unit: "Pages",
    },
    aperf: {
      readableName: "Total collection time",
      description: "The total time in us for APerf to collect all data during one interval.",
      desired: "lower",
    },
    prepare: {
      readableName: "Data preparation time",
      description: "The total time in us spent in each data's pre-collection preparation stage.",
      desired: "lower",
    },
    finish: {
      readableName: "Data finish time",
      description: "The total time in us spent in each data's post-collection finish stage.",
      desired: "lower",
    },
    systeminfo: {
      readableName: "System Info collection time",
      description: "The total time in us for APerf to collect the System Info data.",
      desired: "lower",
    },
    kernel_config: {
      readableName: "Kernel Config collection time",
      description: "The total time in us for APerf to collect the Kernel Config data.",
      desired: "lower",
    },
    sysctl: {
      readableName: "Sysctl Config collection time",
      description: "The total time in us for APerf to collect the Sysctl Config data.",
      desired: "lower",
    },
    mem_settings: {
      readableName: "Memory Settings collection time",
      description: "The total time in us for APerf to collect the Memory Settings data.",
      desired: "lower",
    },
    cpu_utilization: {
      readableName: "CPU utilization collection time",
      description: "The total time in us for APerf to collect the CPU utilization data during one interval.",
      desired: "lower",
    },
    aperf_kernel_times: {
      readableName: "APerf kernel times collection time",
      description: "The total time in us for APerf to collect the APerf kernel times data during one interval.",
      desired: "lower",
    },
    perf_stat: {
      readableName: "PMU events collection time",
      description: "The total time in us for APerf to collect the PMU events data during one interval.",
      desired: "lower",
    },
    meminfo: {
      readableName: "Memory usage collection time",
      description: "The total time in us for APerf to collect the memory usage data during one interval.",
      desired: "lower",
    },
    vmstat: {
      readableName: "Virtual memory stats collection time",
      description: "The total time in us for APerf to collect the virtual memory stats data during one interval.",
      desired: "lower",
    },
    memalloc: {
      readableName: "Memory allocation stats collection time",
      description: "The total time in us for APerf to collect the memory allocation stats data during one interval.",
      desired: "lower",
    },
    interrupts: {
      readableName: "Interrupts collection time",
      description: "The total time in us for APerf to collect the interrupts data during one interval.",
      desired: "lower",
    },
    diskstats: {
      readableName: "Disk stats collection time",
      description: "The total time in us for APerf to collect the disk stats data during one interval.",
      desired: "lower",
    },
    netstat: {
      readableName: "Network stats collection time",
      description: "The total time in us for APerf to collect the network stats data during one interval.",
      desired: "lower",
    },
    ena_stat: {
      readableName: "ENA stats collection time",
      description: "The total time in us for APerf to collect the ENA stats during one interval.",
      desired: "lower",
    },
    efa_stat: {
      readableName: "EFA stats collection time",
      description: "The total time in us for APerf to collect the EFA stats data during one interval.",
      desired: "lower",
    },
    numastat: {
      readableName: "NUMA stats collection time",
      description: "The total time in us for APerf to collect the NUMA stats data during one interval.",
      desired: "lower",
    },
    processes: {
      readableName: "Processes collection time",
      description: "The total time in us for APerf to collect the processes data during one interval.",
      desired: "lower",
    },
    perf_profile: {
      readableName: "Top functions collection time",
      description: "The total time in us for APerf to collect the kernel profiling top functions during one interval.",
      desired: "lower",
    },
  },
};
