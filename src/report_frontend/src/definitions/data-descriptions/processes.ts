import type { DataDescription } from "../data-descriptions";

export const PROCESSES_DATA_DESCRIPTION: DataDescription = {
  readableName: "Processes",
  summary:
    "Processes metrics monitor usage of various resources for processes running on the system during APerf collection. The data were collected and computed from the system pseudo-files /proc/<pid>/stat. Every metric graph contains the top 16 processes in the highest average usage of the corresponding resource. The stats of a metric graph accounts for the process with the highest average.",
  defaultUnit: "Count",
  defaultHelpfulLinks: ["https://man7.org/linux/man-pages/man5/proc_pid_stat.5.html"],
  fieldDescriptions: {
    user_space_time: {
      readableName: "User Space Time (utime)",
      description:
        "The aggregate CPU time spent executing application code for each process. The values are represented as the equivalent number of cores consumed by the process.",
      desired: "higher",
      unit: "Number of cores",
    },
    kernel_space_time: {
      readableName: "Kernel Space Time (stime)",
      description:
        "The aggregate CPU time spent executing in kernel mode (system calls). The values are represented as the equivalent number of cores consumed by the process.",
      desired: "lower",
      unit: "Number of cores",
    },
    number_threads: {
      readableName: "Number of Threads (num_threads)",
      description: "The number of threads spawned by a process.",
      desired: "depends",
    },
    virtual_memory_size: {
      readableName: "Virtual Memory Size (vsize)",
      description: "Total virtual memory used by a process.",
      desired: "lower",
      unit: "Bytes",
    },
    resident_set_size_bytes: {
      readableName: "Resident Set Size Bytes (rss)",
      description: "Physical memory in bytes used by a process. Converted from pages using sysconf(_SC_PAGESIZE).",
      desired: "lower",
      unit: "Bytes",
    },
    resident_set_size: {
      readableName: "Resident Set Size (rss)",
      description: "Physical memory in number of pages used by a process. Multiply by page size to convert to bytes.",
      desired: "lower",
      unit: "Pages",
    },
    number_processes: {
      readableName: "Number of Processes",
      description: "System-wide count of processes with a readable /proc/<pid>/stat entry at each collection sample.",
      desired: "depends",
      unit: "Count",
    },
  },
};
