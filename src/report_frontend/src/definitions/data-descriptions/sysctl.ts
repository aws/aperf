import type { DataDescription } from "../data-descriptions";
import { DIRTY_WRITEBACK_INVESTIGATION } from "./optimization-guides";

export const SYSCTL_DATA_DESCRIPTION: DataDescription = {
  readableName: "Sysctl Config",
  summary: "Sysctl contains runtime kernel parameters.",
  defaultHelpfulLinks: ["https://docs.kernel.org/admin-guide/sysctl/kernel.html"],
  fieldDescriptions: {
    "vm.dirty_ratio": {
      readableName: "Dirty Page Limit (Ratio)",
      description:
        "The amount of dirty pages, as a percentage of the memory available for holding dirty data, at which a process that writes is made to stop and flush data to disk itself. This is 0 when vm.dirty_bytes is used instead.",
      optimization: [DIRTY_WRITEBACK_INVESTIGATION],
    },
    "vm.dirty_bytes": {
      readableName: "Dirty Page Limit (Bytes)",
      description:
        "The same limit as vm.dirty_ratio, expressed as a number of bytes rather than a percentage. Setting this to a non-zero value sets vm.dirty_ratio to 0, and setting vm.dirty_ratio sets this to 0.",
      optimization: [DIRTY_WRITEBACK_INVESTIGATION],
    },
    "vm.dirty_background_ratio": {
      readableName: "Background Writeback Threshold (Ratio)",
      description:
        "The amount of dirty pages, as a percentage of the memory available for holding dirty data, at which the kernel starts writing them back in the background. Unlike vm.dirty_ratio, reaching this point does not stop the application from writing. This is 0 when vm.dirty_background_bytes is used instead.",
      optimization: [DIRTY_WRITEBACK_INVESTIGATION],
    },
    "vm.dirty_background_bytes": {
      readableName: "Background Writeback Threshold (Bytes)",
      description:
        "The same threshold as vm.dirty_background_ratio, expressed as a number of bytes rather than a percentage. Setting this to a non-zero value sets vm.dirty_background_ratio to 0, and setting vm.dirty_background_ratio sets this to 0.",
      optimization: [DIRTY_WRITEBACK_INVESTIGATION],
    },
    "vm.dirty_writeback_centisecs": {
      readableName: "Writeback Interval",
      description:
        "How often the kernel flusher threads wake up to write dirty data back to disk, in hundredths of a second. Setting it to 0 disables periodic writeback.",
      optimization: [DIRTY_WRITEBACK_INVESTIGATION],
    },
    "vm.dirty_expire_centisecs": {
      readableName: "Dirty Data Expiry",
      description:
        "How long dirty data can stay in memory, in hundredths of a second, before the kernel flusher threads write it out.",
      optimization: [DIRTY_WRITEBACK_INVESTIGATION],
    },
    "vm.swappiness": {
      readableName: "Swappiness",
      description:
        "How aggressively the kernel swaps out anonymous memory, as opposed to reclaiming page cache. A lower value makes the kernel prefer reclaiming page cache, which keeps anonymous memory such as a JVM heap resident. A higher value makes it prefer swapping. At 0 the kernel does not start swapping until the free and file-backed pages in a zone fall below its high watermark. The default is 60. The best value depends on the workload and the swap device. Anonymous memory cannot be reclaimed through swap when no swap is configured.",
      helpfulLinks: ["https://docs.kernel.org/admin-guide/sysctl/vm.html#swappiness"],
    },
    "vm.max_map_count": {
      readableName: "Maximum Memory Map Areas",
      description:
        "The maximum number of memory map areas a single process may have. Areas are used by malloc, by mmap, mprotect and madvise calls, and when loading shared libraries. Most applications need fewer than a thousand, but programs that create many separate mappings, such as malloc debuggers, can need far more. A call that needs a new area fails with ENOMEM once the process is at the limit, even when free memory remains. The default is 65530.",
      helpfulLinks: ["https://docs.kernel.org/admin-guide/sysctl/vm.html#max-map-count"],
    },
    "vm.zone_reclaim_mode": {
      readableName: "Zone Reclaim Mode",
      description:
        "How aggressively the kernel reclaims memory from a zone that has run out of memory, instead of satisfying the allocation from other zones or NUMA nodes. It is a bitwise OR of 1 (zone reclaim on), 2 (zone reclaim writes dirty pages out) and 4 (zone reclaim swaps pages). At 0, which is the default, no zone reclaim occurs. A non-zero value can help a workload that is partitioned so that each partition fits within a NUMA node and that loses measurable performance to remote memory access. For workloads that benefit from cached data, such as file servers, the kernel documentation advises leaving it at 0, because the caching effect is likely to matter more than locality.",
      helpfulLinks: ["https://docs.kernel.org/admin-guide/sysctl/vm.html#zone-reclaim-mode"],
    },
    "kernel.numa_balancing": {
      readableName: "Automatic NUMA Balancing",
      description:
        "Whether the kernel automatically balances memory across NUMA nodes based on page faults. The kernel periodically unmaps a task's pages, traps the resulting page faults to see which node accesses the data, and migrates the data to the node that uses it. A value of 0 disables it, and a non-zero value enables it to reduce remote memory access. The unmapping and page faults add overhead that is ideally offset by better locality, but there is no universal guarantee. The kernel documentation advises disabling it if the workload is already bound to NUMA nodes.",
      helpfulLinks: ["https://docs.kernel.org/admin-guide/sysctl/kernel.html#numa-balancing"],
    },
    "vm.overcommit_memory": {
      readableName: "Memory Overcommit Policy",
      description:
        "Whether the kernel allows memory to be overcommitted. At 0, the default, the kernel compares each userspace memory request with total memory plus swap and rejects obvious overcommits. At 1 it behaves as if there is always enough memory until it actually runs out. At 2 it uses a never-overcommit policy: the committed address space cannot exceed swap plus vm.overcommit_ratio percent of physical memory (or the absolute vm.overcommit_kbytes), and vm.user_reserve_kbytes also affects the policy. In mode 2 a process gets an error on allocation instead of being killed later while touching pages, and MAP_NORESERVE is ignored. CommitLimit and Committed_AS in /proc/meminfo show the limit and the amount committed.",
      helpfulLinks: [
        "https://docs.kernel.org/admin-guide/sysctl/vm.html#overcommit-memory",
        "https://docs.kernel.org/mm/overcommit-accounting.html",
      ],
    },
    "vm.min_free_kbytes": {
      readableName: "Minimum Free Memory",
      description:
        "The minimum amount of memory, in kB, the kernel keeps free. The kernel uses it to compute the min watermark of each lowmem zone in proportion to the zone's size. The low and high watermarks that control when kswapd runs sit above it, spaced by vm.watermark_scale_factor. Setting it below 1024 kB makes the system subtly broken and prone to deadlock under high load. Unless it has been set by the user, the kernel picks a default at boot that grows with system memory, and it can raise that default when transparent huge pages are enabled.",
      helpfulLinks: ["https://docs.kernel.org/admin-guide/sysctl/vm.html#min-free-kbytes"],
    },
  },
};
