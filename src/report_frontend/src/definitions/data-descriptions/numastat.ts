import type { DataDescription } from "../data-descriptions";

export const NUMASTAT_DATA_DESCRIPTION: DataDescription = {
  readableName: "NUMA Stats",
  summary:
    "NUMA Stats displays per-node NUMA hit and miss system statistics from the kernel memory allocator. Optimal performance is indicated by high numa_hit values and low numa_miss values. To debug, cross-reference per-node values with each CPU to verify process threads are running on the same node where their memory is allocated.",
  defaultUnit: "Count",
  defaultHelpfulLinks: ["https://docs.kernel.org/admin-guide/numastat.html"],
  fieldDescriptions: {
    numa_hit: {
      readableName: "NUMA Hit",
      description: "Number of pages successfully allocated on this node as intended.",
      desired: "depends",
    },
    numa_miss: {
      readableName: "NUMA Miss",
      description:
        "Number of pages allocated on this node despite the process preferring some different node. Each numa_miss has a numa_foreign on another node.",
      desired: "lower",
    },
    numa_foreign: {
      readableName: "NUMA Foreign",
      description:
        "Number of pages intended for this node, but actually allocated on some different node. Each numa_foreign has a numa_miss on another node.",
      desired: "lower",
    },
    local_node: {
      readableName: "Local Node",
      description: "Number of pages allocated on this node while a process was running on it.",
      desired: "depends",
    },
    other_node: {
      readableName: "Other Node",
      description: "Number of pages allocated on this node while a process was running on some other node.",
      desired: "depends",
    },
    interleave_hit: {
      readableName: "Interleave Hit",
      description: "Interleaved memory successfully allocated on this node as intended.",
      desired: "depends",
    },
  },
};
