import type { DataDescription } from "../data-descriptions";

// TODO: Move content of profiling analytical findings to help panel
export const JAVA_PROFILE_DATA_DESCRIPTION: DataDescription = {
  readableName: "Java Profiling",
  summary:
    "Java profiling shows profiled CPU utilization, memory allocations, and wall clocks for JVMs running on the system visualized as heatmaps. JVM and async-profiler metadata are also displayed. For the legacy APerf version, only the flamegraph of CPU utilization across the whole recording period is available.",
  fieldDescriptions: {
    wall: {
      readableName: "Wall Clock Profiling",
      description: "",
    },
    alloc: {
      readableName: "Memory Allocation Profiling",
      description: "",
    },
    cpu: {
      readableName: "CPU Utilization Profiling",
      description: "",
    },
    legacy: {
      readableName: "Flamegraphs (legacy)",
      description: "",
    },
  },
};
