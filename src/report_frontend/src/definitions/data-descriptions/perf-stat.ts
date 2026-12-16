import type { DataDescription } from "../data-descriptions";
import {
  CPU_BACKEND_STALLS_INVESTIGATION,
  CPU_FRONTEND_STALLS_INVESTIGATION,
  DATA_FOOTPRINT_OPTIMIZATION,
  INSTRUCTION_FOOTPRINT_OPTIMIZATION,
  LOW_IPC_INVESTIGATION,
  LSE_OPTIMIZATION,
  PERF_MULTIPLEXING_OVERHEAD_RECOMMENDATIONS,
  TLB_MISS_OPTIMIZATION,
} from "./optimization-guides";

export const PERF_STAT_DATA_DESCRIPTION: DataDescription = {
  readableName: "PMU Events",
  summary:
    "PMU metrics collect and compute the PMU (Performance Monitoring Unit) counters, which track hardware-level events, across all CPUs. Every graph corresponds to a metric computed using one or more PMU counters for every CPU, as well as the aggregate (average) of all CPUs. The statistics of a metric graph accounts for its aggregate series.",
  defaultUnit: "Counts",
  defaultHelpfulLinks: ["https://aws.github.io/graviton/perfrunbook/debug_hw_perf.html"],
  fieldDescriptions: {
    "data-tlb-mpki": {
      readableName: "Data TLB Misses per Thousand Instructions",
      description:
        "Translation Lookaside Buffer (TLB) misses for data accesses per thousand instructions, indicating how often the CPU has to perform extra stalls to translate a virtual address into physical address before issuing a load/store to the memory system.",
      desired: "lower",
      optimization: [TLB_MISS_OPTIMIZATION],
      helpfulLinks: [
        "https://developer.arm.com/documentation/109530/0100/Metrics-by-metric-group-in-Neoverse-N3/DTLB-Effectiveness-metrics-for-Neoverse-N3?lang=en#md544-dtlb_effectiveness_mg__l1d_tlb_mpki_m_DTLB_Effectiveness",
        "https://aws.github.io/graviton/perfrunbook/debug_hw_perf.html#drill-down-back-end-stalls",
      ],
    },
    "data-tlb-tw-pki": {
      readableName: "Data TLB Table Walk per Thousand Instructions",
      description:
        "Translation Lookaside Buffer (TLB) table walks for data accesses per thousand instructions. It is triggered upon a cache miss in the data TLB to translate virtual addresses in a load/store instruction into physical ones, and multiple traversals in the OS-build page table were required to find the correct physical address. It can lead to much higher latency for some memory accesses.",
      desired: "lower",
      optimization: [TLB_MISS_OPTIMIZATION],
      helpfulLinks: [
        "https://developer.arm.com/documentation/109530/0100/Metrics-by-metric-group-in-Neoverse-N3/MPKI-metrics-for-Neoverse-N3?lang=en#md407-mpki_mg__dtlb_mpki_m_MPKI",
        "https://aws.github.io/graviton/perfrunbook/debug_hw_perf.html#drill-down-back-end-stalls",
      ],
    },
    "l3-mpki": {
      readableName: "L3 Cache Misses per Thousand Instructions",
      description:
        "Level 3 cache misses per thousand instructions executed, indicating how often the CPU has to access DRAM. A higher number means more DRAM bandwidth will be consumed.",
      desired: "lower",
      optimization: [DATA_FOOTPRINT_OPTIMIZATION],
      helpfulLinks: [
        "https://developer.arm.com/documentation/109530/0100/Metrics-by-metric-group-in-Neoverse-N3/MPKI-metrics-for-Neoverse-N3?lang=en#md407-mpki_mg__ll_cache_read_mpki_m_MPKI",
        "https://aws.github.io/graviton/perfrunbook/debug_hw_perf.html?highlight=l3-mpki#drill-down-back-end-stalls",
      ],
    },
    "branch-mpki": {
      readableName: "Branch Misses per Thousand Instructions",
      description:
        "Number of branch prediction misses per thousand instructions indicating CPU pipeline efficiency and code predictability.",
      desired: "lower",
      optimization: [INSTRUCTION_FOOTPRINT_OPTIMIZATION],
      helpfulLinks: [
        "https://developer.arm.com/documentation/109530/0100/Metrics-by-metric-group-in-Neoverse-N3/MPKI-metrics-for-Neoverse-N3?lang=en#md407-mpki_mg__branch_mpki_m_MPKI",
        "https://aws.github.io/graviton/perfrunbook/debug_hw_perf.html#drill-down-front-end-stalls",
      ],
    },
    "inst-tlb-tw-pki": {
      readableName: "Instruction TLB Table Walk per Thousand Instructions",
      description:
        "Translation Lookaside Buffer (TLB) table walks for instruction fetches per thousand instructions. It is triggered upon a cache miss in the instruction TLB to translate virtual instruction addresses into physical ones, and multiple traversals in the OS-built page table were required to find the correct physical address. It indicates code size issues and poor code locality.",
      desired: "lower",
      optimization: [INSTRUCTION_FOOTPRINT_OPTIMIZATION],
      helpfulLinks: [
        "https://developer.arm.com/documentation/109530/0100/Metrics-by-metric-group-in-Neoverse-N3/MPKI-metrics-for-Neoverse-N3?lang=en#md407-mpki_mg__itlb_mpki_m_MPKI",
        "https://aws.github.io/graviton/perfrunbook/debug_hw_perf.html#drill-down-front-end-stalls",
      ],
    },
    "inst-tlb-mpki": {
      readableName: "Instruction TLB Misses per Thousand Instructions",
      description:
        "Translation Lookaside Buffer (TLB) misses for code instructions per thousand instructions. When the instruction footprint is too large, the TLB is filled, and the CPU needs to query the OS-built page table in memory to translate the virtual instruction addresses to physical ones.",
      desired: "lower",
      optimization: [INSTRUCTION_FOOTPRINT_OPTIMIZATION],
      helpfulLinks: [
        "https://developer.arm.com/documentation/109530/0100/Metrics-by-metric-group-in-Neoverse-N3/ITLB-Effectiveness-metrics-for-Neoverse-N3?lang=en#md549-itlb_effectiveness_mg__l1i_tlb_mpki_m_ITLB_Effectiveness",
        "https://aws.github.io/graviton/perfrunbook/debug_hw_perf.html#drill-down-front-end-stalls",
      ],
    },
    "stall-frontend-pkc": {
      readableName: "Frontend Stall per Thousand Cycles",
      description:
        "Cycle count that were stalled due to resource constraints in the frontend unit of the processor per thousand cycles. CPU frontend is responsible for fetching, predicting, and decoding instructions into micro-operations, before they are sent to the backend for execution.",
      desired: "lower",
      optimization: [CPU_FRONTEND_STALLS_INVESTIGATION],
      helpfulLinks: [
        "https://developer.arm.com/documentation/109530/0100/Metrics-by-metric-group-in-Neoverse-N3/Cycle-Accounting-metrics-for-Neoverse-N3?lang=en#md523-cycle_accounting_mg__frontend_stalled_cycles_m_Cycle_Accounting",
        "https://aws.github.io/graviton/perfrunbook/debug_hw_perf.html#top-down-method-to-debug-hardware-performance",
      ],
    },
    "data-l1-mpki": {
      readableName: "Data L1 Cache Misses per Thousand Instructions",
      description:
        "Level 1 data cache misses per thousand instructions, indicating data access patterns and cache efficiency for frequently accessed data.",
      desired: "lower",
      optimization: [DATA_FOOTPRINT_OPTIMIZATION],
      helpfulLinks: [
        "https://developer.arm.com/documentation/109530/0100/Metrics-by-metric-group-in-Neoverse-N3/L1D-Cache-Effectiveness-metrics-for-Neoverse-N3?lang=en#md553-l1d_cache_effectiveness_mg__l1d_cache_mpki_m_L1D_Cache_Effectiveness",
        "https://aws.github.io/graviton/perfrunbook/debug_hw_perf.html#drill-down-back-end-stalls",
      ],
    },
    "data-rd-tlb-tw-pki": {
      readableName: "Data Read TLB Table Walk per Thousand Instructions",
      description:
        "Translation Lookaside Buffer table walks for data read operations per thousand instructions. It is triggered upon a cache miss in the data TLB to translate virtual addresses in a load instruction into physical ones, and multiple traversals in the OS-build page table were required to find the correct physical address. Higher values indicate memory management overhead for read accesses.",
      desired: "lower",
      optimization: [TLB_MISS_OPTIMIZATION],
    },
    "data-st-tlb-tw-pki": {
      readableName: "Data Store TLB Table Walk per Thousand Instructions",
      description:
        "Translation Lookaside Buffer table walks for data store operations per thousand instructions. It is triggered upon a cache miss in the data TLB to translate virtual addresses in a store instruction into physical ones, and multiple traversals in the OS-build page table were required to find the correct physical address. Higher values indicate memory management overhead for write accesses.",
      desired: "lower",
      optimization: [TLB_MISS_OPTIMIZATION],
    },
    "inst-l1-mpki": {
      readableName: "Instruction L1 Cache Misses per Thousand Instructions",
      description:
        "Level 1 instruction cache misses per thousand instructions indicating instruction fetch efficiency and code locality patterns.",
      desired: "lower",
      optimization: [INSTRUCTION_FOOTPRINT_OPTIMIZATION],
      helpfulLinks: [
        "https://developer.arm.com/documentation/109530/0100/Metrics-by-metric-group-in-Neoverse-N3/L1I-Cache-Effectiveness-metrics-for-Neoverse-N3?lang=en#md558-l1i_cache_effectiveness_mg__l1i_cache_mpki_m_L1I_Cache_Effectiveness",
        "https://aws.github.io/graviton/perfrunbook/debug_hw_perf.html#drill-down-front-end-stalls",
      ],
    },
    ipc: {
      readableName: "Instructions Per Cycle",
      description:
        "Average number of instructions executed per CPU clock cycle indicating overall CPU utilization efficiency and performance.",
      desired: "higher",
      optimization: [LOW_IPC_INVESTIGATION],
      helpfulLinks: [
        "https://developer.arm.com/documentation/109530/0100/Metrics-by-metric-group-in-Neoverse-N3/General-metrics-for-Neoverse-N3?lang=en#md420-general_mg__ipc_m_General",
        "https://aws.github.io/graviton/perfrunbook/debug_hw_perf.html#top-down-method-to-debug-hardware-performance",
      ],
    },
    "turbo-ratio": {
      readableName: "Turbo Ratio",
      description:
        "Ratio of the core clock cycles actually elapsed to the cycles that would have elapsed at the processor's nominal (base) frequency, for the time the core was not halted. A value of 1.0 means the core ran at its nominal frequency, and x86 cores commonly boost up to about 1.5. Multiply by the nominal frequency of the instance type to obtain the absolute frequency in GHz. This matters when comparing metrics such as IPC across instance types, since a core that boosts higher completes more work per unit of time even at the same IPC.",
      desired: "depends",
      unit: "Ratio",
      helpfulLinks: ["https://aws.amazon.com/ec2/instance-types/"],
    },
    "data-rd-tlb-mpki": {
      readableName: "Data Read TLB Misses per Thousand Instructions",
      description:
        "Translation Lookaside Buffer misses for data read operations per thousand instructions indicating memory access patterns for read operations.",
      desired: "lower",
      optimization: [TLB_MISS_OPTIMIZATION],
    },
    "l2-mpki": {
      readableName: "L2 Cache Misses per Thousand Instructions",
      description: "Number of level 2 cache accesses missed per thousand instructions executed.",
      desired: "lower",
      optimization: [DATA_FOOTPRINT_OPTIMIZATION],
      helpfulLinks: [
        "https://developer.arm.com/documentation/109530/0100/Metrics-by-metric-group-in-Neoverse-N3/L2-Cache-Effectiveness-metrics-for-Neoverse-N3?lang=en#md550-l2_cache_effectiveness_mg__l2_cache_mpki_m_L2_Cache_Effectiveness",
        "https://aws.github.io/graviton/perfrunbook/debug_hw_perf.html#drill-down-back-end-stalls",
      ],
    },
    "data-st-tlb-mpki": {
      readableName: "Data Store TLB Misses per Thousand Instructions",
      description: "Number of Translation Lookaside Buffer misses for data store operations per thousand instructions.",
      desired: "lower",
      optimization: [TLB_MISS_OPTIMIZATION],
    },
    "stall-backend-pkc": {
      readableName: "Backend Stall per Thousand Cycles",
      description:
        "Cycle count that were stalled due to resource constraints in the backend unit of the processor per thousand cycles. CPU backend is responsible for executing the micro-operations decoded from instructions by the frontend, and producing memory side effects.",
      desired: "lower",
      optimization: [CPU_BACKEND_STALLS_INVESTIGATION],
      helpfulLinks: [
        "https://developer.arm.com/documentation/109530/0100/Metrics-by-metric-group-in-Neoverse-N3/Cycle-Accounting-metrics-for-Neoverse-N3?lang=en#md523-cycle_accounting_mg__backend_stalled_cycles_m_Cycle_Accounting",
        "https://aws.github.io/graviton/perfrunbook/debug_hw_perf.html#top-down-method-to-debug-hardware-performance",
      ],
    },
    "code-sparsity": {
      readableName: "Code Sparsity",
      description:
        "Code sparsity is a measure of how compact the instruction code is packed and how closely related code is placed. Lower sparsity helps branch prediction and the cache subsystem.",
      desired: "lower",
      optimization: [INSTRUCTION_FOOTPRINT_OPTIMIZATION],
      helpfulLinks: [
        "https://aws.github.io/graviton/perfrunbook/debug_hw_perf.html#drill-down-front-end-stalls",
        "https://aws.github.io/graviton/perfrunbook/optimization_recommendation.html#optimizing-for-large-instruction-footprint",
      ],
    },
    "strex-spec-pki": {
      readableName: "Store Exclusive per Thousand Instructions",
      description:
        "The number of store exclusive operations that have been speculatively executed per thousand instructions. STREX is an old-style atomic instruction and part of the load-store pair. It is less efficient than the newer LSE instructions, which perform atomic operations with a single instruction and hardware managed atomicity. For workloads that involve heavy lock contentions, switching to LSE instructions could lead to significant performance improvement.",
      desired: "lower",
      optimization: [LSE_OPTIMIZATION],
      helpfulLinks: [
        "https://developer.arm.com/documentation/109528/0200/PMU-events-by-functional-group-in-Neoverse-V2/Spec-Operation--SPEC-OPERATION--events-for-Neoverse-V2?lang=en#md761-spec_operation_fg__STREX_SPEC_e",
        "https://aws.github.io/graviton/c-c++.html#large-system-extensions-lse",
      ],
    },
    "div-busy-pkc": {
      readableName: "Divider Busy per Thousand Cycles",
      description:
        "Cycles in which the integer divider was busy per thousand cycles. Integer division and modulo take much longer than other integer operations. The divider is not fully pipelined, so it works on only one or a few divisions at a time. A high value means the workload is limited by the divider, often from division or modulo inside a hot loop.",
      desired: "lower",
      helpfulLinks: ["https://www.agner.org/optimize/optimizing_cpp.pdf#page=153"],
    },
    mux_counter_schedule_rate: {
      readableName: "Average Counter Collection Schedule Rate",
      description:
        "The percentage of collection time when a counter was actually scheduled on a core. The value shows the level of multiplexing during collection, which impacts the accuracy of the PMU data and consumes additional CPU time. 100% means there were no multiplexing and all PMU counters to be collected fitted in the available PMU registers.",
      unit: "Average Counter Schedule Rate (%)",
      desired: "higher",
      optimization: [PERF_MULTIPLEXING_OVERHEAD_RECOMMENDATIONS],
      helpfulLinks: [
        "https://developer.arm.com/community/arm-community-blogs/b/architectures-and-processors-blog/posts/p2-perf-pmu-feature-armv8-cpus",
      ],
    },
  },
};
