import type { DataDescription } from "../data-descriptions";
import { PAGE_SIZE_INVESTIGATION } from "./optimization-guides";

export const SYSTEMINFO_DATA_DESCRIPTION: DataDescription = {
  readableName: "Report Home",
  summary:
    "The APerf report homepage provides overviews of each recording run. In this page, you can view every run's system information, analytical findings, and statistical findings. For more details, use the side navigation panel to open a specific data's page.",
  fieldDescriptions: {
    systemInfo: {
      readableName: "System Info",
      description:
        "The system info describes the system a run was recorded on: its operating system, kernel, CPUs, and EC2 instance, along with settings that affect how APerf collects data. Check it first when comparing runs, since a different instance type, kernel, or distribution can change performance without any change to the application.",
    },
    statisticalFinding: {
      readableName: "Statistical Findings",
      description:
        "A statistical finding represents the delta of comparing a time-series metric's stat against the same metric in the base run. The deltas are color-coded based on the desired value of the metric - green means as desired (good) and red means otherwise (bad). Use the filters to select data types, stats, and finding types to be included in the table.",
    },
    "Page Size": {
      readableName: "Page Size",
      description:
        "The size of a memory page used by the kernel, the unit in which memory is allocated and mapped. It is fixed when the kernel is built: x86 always uses 4KB pages, while Arm64 kernels can use 4KB, 16KB or 64KB pages. A larger page size can increase memory usage but lets each TLB entry cover more memory. Runs with different page sizes are not directly comparable.",
      optimization: [PAGE_SIZE_INVESTIGATION],
      helpfulLinks: ["https://docs.kernel.org/arch/arm64/memory.html"],
    },
    analyticalFinding: {
      readableName: "Analytical Findings",
      description:
        "An analytical finding is produced when matching a predefined analytical rule against the data during report generation. They describe how the data in-scope is potentially impacting performance.",
    },
  },
};
