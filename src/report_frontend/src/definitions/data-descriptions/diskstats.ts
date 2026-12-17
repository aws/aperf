import type { DataDescription } from "../data-descriptions";

export const DISKSTATS_DATA_DESCRIPTION: DataDescription = {
  readableName: "Disk Stats",
  summary:
    "Disk stats metrics measure the I/O stats for each disk device and partition of the system. Note that since the metric values were computed using the delta between two snapshots, the first value is always zero. The statistics of a metric graph accounts for the device series with the highest average.",
  defaultUnit: "Counts",
  defaultHelpfulLinks: ["https://docs.kernel.org/admin-guide/iostats.html"],
  fieldDescriptions: {
    discards: {
      readableName: "Discard Operations",
      description:
        "Discard operations count the total number of TRIM or discard commands issued to the storage device to mark unused blocks for reclamation.",
      desired: "lower",
    },
    discards_merged: {
      readableName: "Merged Discard Operations",
      description: "Number of discard operations merged before being sent to the device.",
      desired: "lower",
    },
    flushes: {
      readableName: "Flush Operations",
      description: "Number of flush operations to ensure data is written to storage.",
      desired: "lower",
    },
    in_progress: {
      readableName: "I/O Operations In Progress",
      description: "Number of I/O operations currently in progress.",
      desired: "lower",
    },
    reads: {
      readableName: "Read Operations",
      description: "Total number of read operations completed.",
      desired: "depends",
    },
    merged: {
      readableName: "Merged Read Operations",
      description: "Number of read operations merged before being sent to the device.",
      desired: "lower",
    },
    sectors_discarded: {
      readableName: "Sectors Discarded",
      description: "Number of 512-byte sectors discarded.",
      desired: "lower",
    },
    sectors_read: {
      readableName: "Sectors Read",
      description: "Number of 512-byte sectors read from storage.",
      desired: "depends",
    },
    sectors_written: {
      readableName: "Sectors Written",
      description: "Number of 512-byte sectors written to storage.",
      desired: "depends",
    },
    time_discarding: {
      readableName: "Time Spent Discarding",
      description: "Total time spent on discard operations in milliseconds.",
      unit: "milliseconds",
      desired: "lower",
    },
    time_flushing: {
      readableName: "Time Spent Flushing",
      description: "Total time spent on flush operations in milliseconds.",
      unit: "milliseconds",
      desired: "lower",
    },
    time_in_progress: {
      readableName: "Time with I/O In Progress",
      description:
        "Total time, in milliseconds, during which the device had at least one I/O operation in progress (iostat's %util). Overlapping requests count once, so on devices that serve requests in parallel, such as SSDs, NVMe and EBS volumes, this value does not show how fast requests complete or whether the device is saturated. To compare disk performance, use the time per operation (Time Spent Reading divided by Read Operations, and the same for writes).",
      unit: "milliseconds",
      desired: "depends",
      helpfulLinks: ["https://man7.org/linux/man-pages/man1/iostat.1.html"],
    },
    time_reading: {
      readableName: "Time Spent Reading",
      description:
        "Total time spent on read operations in milliseconds (as measured from blk_mq_alloc_request() to __blk_mq_end_request()).",
      unit: "milliseconds",
      desired: "lower",
    },
    time_writing: {
      readableName: "Time Spent Writing",
      description:
        "Total time spent on write operations in milliseconds (as measured from blk_mq_alloc_request() to __blk_mq_end_request()).",
      unit: "milliseconds",
      desired: "lower",
    },
    weighted_time_in_progress: {
      readableName: "Weighted Time In Progress",
      description: "Weighted time with I/O operations in progress accounting for queue depth.",
      unit: "milliseconds",
      desired: "lower",
    },
    writes: {
      readableName: "Write Operations",
      description: "Total number of write operations completed.",
      desired: "depends",
    },
    writes_merged: {
      readableName: "Merged Write Operations",
      description: "Number of write operations merged before being sent to the device.",
      desired: "lower",
    },
  },
};
