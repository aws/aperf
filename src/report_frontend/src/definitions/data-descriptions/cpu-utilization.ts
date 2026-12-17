import type { DataDescription } from "../data-descriptions";
import { CPU_UTILIZATION_OPTIMIZATION, IOWAIT_TIME_OPTIMIZATION } from "./optimization-guides";

export const CPU_UTILIZATION_DATA_DESCRIPTION: DataDescription = {
  readableName: "CPU Utilization",
  summary:
    "CPU utilization metrics measure the percentage of CPU time spent in various CPU state. The data were collected and computed from the system pseudo-file /proc/stat. Every metric graph shows the percentage of time spent in the corresponding state for each CPU, as well as the aggregate of all CPUs. Note that since the metric values were computed using the delta between two snapshots, the first value is always zero. The statistics of a metric graph accounts for its aggregate series.",
  defaultUnit: "Utilization (%)",
  defaultHelpfulLinks: [
    "https://aws.github.io/graviton/perfrunbook/system-load-and-compute-headroom.html",
    "https://aws.github.io/graviton/perfrunbook/debug_system_perf.html#check-cpu-usage",
    "https://man7.org/linux/man-pages/man5/proc_stat.5.html",
  ],
  fieldDescriptions: {
    aggregate: {
      readableName: "Total CPU Utilization",
      description:
        "Percentage of CPU time spent on all activities (across all CPUs for each type). The aggregate series represents the total CPU utilization. Note that the performance of Graviton instances increases near-linearly with CPU utilization.",
      desired: "higher",
      optimization: [CPU_UTILIZATION_OPTIMIZATION],
    },
    idle: {
      readableName: "CPU Idle Time",
      description: "Percentage of CPU time spent idle.",
      desired: "lower",
      optimization: [CPU_UTILIZATION_OPTIMIZATION],
    },
    iowait: {
      readableName: "CPU I/O Wait Time",
      description:
        "Percentage of CPU time spent idle while a task waits for I/O operations to complete. Check Disk Stats to confirm an I/O bottleneck.",
      desired: "lower",
      optimization: [IOWAIT_TIME_OPTIMIZATION],
    },
    irq: {
      readableName: "Hardware Interrupt Time",
      description:
        "Percentage of CPU time spent servicing hardware interrupts. It is only measured if the kernel is built with CONFIG_IRQ_TIME_ACCOUNTING (see Kernel Config), otherwise it is always zero.",
      desired: "lower",
    },
    nice: {
      readableName: "Nice Process Time",
      description: "Percentage of CPU time spent on low-priority (nice) user processes.",
      desired: "lower",
    },
    softirq: {
      readableName: "Software Interrupt Time",
      description:
        "Percentage of CPU time spent servicing software interrupts. It is only measured exactly if the kernel is built with CONFIG_IRQ_TIME_ACCOUNTING (see Kernel Config). Otherwise it is estimated from the timer ticks that land while a software interrupt runs.",
      desired: "lower",
    },
    steal: {
      readableName: "CPU Steal Time",
      description:
        "Percentage of time the vCPU was ready to run but the hypervisor ran something else. It is zero if the hypervisor or kernel does not report steal time.",
      desired: "lower",
    },
    system: {
      readableName: "System CPU Time",
      description: "Percentage of CPU time spent in kernel mode.",
      desired: "lower",
    },
    user: {
      readableName: "User CPU Time",
      description: "Percentage of CPU time spent in user mode.",
      desired: "higher",
      optimization: [CPU_UTILIZATION_OPTIMIZATION],
    },
  },
};
