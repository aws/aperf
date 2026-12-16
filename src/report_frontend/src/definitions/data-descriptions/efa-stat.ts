import type { DataDescription } from "../data-descriptions";

export const EFA_STAT_DATA_DESCRIPTION: DataDescription = {
  readableName: "EFA Stats",
  summary:
    "EFA (Elastic Fabric Adapter) stats metrics measure network performance for high-performance computing workloads using RDMA. The data is collected from EFA driver hardware counters and provides cumulative counts of packets, bytes, and operations since instance launch or driver reset. Metrics are collected per EFA device.",
  defaultUnit: "Count",
  defaultHelpfulLinks: ["https://docs.aws.amazon.com/AWSEC2/latest/UserGuide/efa-working-monitor.html"],
  fieldDescriptions: {
    tx_bytes: {
      readableName: "Transmitted Bytes",
      description: "The number of bytes transmitted from the EFA driver.",
      desired: "depends",
      unit: "Bytes",
    },
    rx_bytes: {
      readableName: "Received Bytes",
      description: "The number of bytes received by the EFA driver.",
      desired: "depends",
      unit: "Bytes",
    },
    tx_pkts: {
      readableName: "Transmitted Packets",
      description: "The number of packets transmitted from the EFA driver.",
      desired: "depends",
    },
    rx_pkts: {
      readableName: "Received Packets",
      description: "The number of packets received by the EFA driver.",
      desired: "depends",
    },
    rx_drops: {
      readableName: "Received Packets Dropped",
      description: "The number of packets that were received by the EFA driver and then dropped.",
      desired: "lower",
    },
    send_bytes: {
      readableName: "Send Operation Bytes",
      description: "The number of bytes sent using send operations from the EFA driver.",
      desired: "depends",
      unit: "Bytes",
    },
    recv_bytes: {
      readableName: "Receive Operation Bytes",
      description: "The number of bytes received by send operations by the EFA driver.",
      desired: "depends",
      unit: "Bytes",
    },
    send_wrs: {
      readableName: "Send Working Requests",
      description: "The number of packets sent using send working requests from the EFA driver.",
      desired: "depends",
    },
    recv_wrs: {
      readableName: "Receive Working Requests",
      description: "The number of packets received by send working requests by the EFA driver.",
      desired: "depends",
    },
    avg_bytes_per_send_wr: {
      readableName: "Average Bytes Sent per Send Working Requests",
      description: "The average number of bytes sent from the EFA driver per send working request.",
      unit: "Bytes",
      desired: "depends",
    },
    avg_bytes_per_recv_wr: {
      readableName: "Average Bytes Received per Send Working Requests",
      description: "The average number of bytes received by the EFA driver per send working request.",
      unit: "Bytes",
      desired: "depends",
    },
    rdma_write_wrs: {
      readableName: "RDMA Write Working Requests",
      description: "The number of completed RDMA write working requests.",
      desired: "depends",
    },
    rdma_read_wrs: {
      readableName: "RDMA Read Working Requests",
      description: "The number of completed RDMA read working requests.",
      desired: "depends",
    },
    rdma_write_bytes: {
      readableName: "RDMA Write Bytes",
      description: "The number of bytes written to it by other instances using RDMA write working requests.",
      desired: "depends",
      unit: "Bytes",
    },
    rdma_read_bytes: {
      readableName: "RDMA Read Bytes",
      description: "The number of bytes received using RDMA read working requests.",
      desired: "depends",
      unit: "Bytes",
    },
    avg_bytes_per_rdma_write_wr: {
      readableName: "Average Bytes per RDMA Write Working Requests",
      description: "The average number of bytes per RDMA write working request.",
      unit: "Bytes",
      desired: "depends",
    },
    avg_bytes_per_rdma_read_wr: {
      readableName: "Average Bytes per RDMA Read Working Requests",
      description: "The average number of bytes per RDMA read working request.",
      unit: "Bytes",
      desired: "depends",
    },
    rdma_write_wr_err: {
      readableName: "RDMA Write Errors",
      description: "The number of RDMA write operations that had local or remote errors.",
      desired: "lower",
    },
    rdma_read_wr_err: {
      readableName: "RDMA Read Errors",
      description: "The number of RDMA read operations that had local or remote errors.",
      desired: "lower",
    },
    rdma_read_resp_bytes: {
      readableName: "RDMA Read Response Bytes",
      description: "The number of bytes sent in response to RDMA read operations.",
      desired: "depends",
      unit: "Bytes",
    },
    rdma_write_recv_bytes: {
      readableName: "RDMA Write Received Bytes",
      description: "The number of bytes received by RDMA write operations.",
      desired: "depends",
      unit: "Bytes",
    },
    retrans_bytes: {
      readableName: "Retransmitted Bytes",
      description: "The number of EFA SRD bytes retransmitted. Available on Nitro v4 and later instances.",
      desired: "lower",
      unit: "Bytes",
    },
    retrans_pkts: {
      readableName: "Retransmitted Packets",
      description: "The number of EFA SRD packets retransmitted. Available on Nitro v4 and later instances.",
      desired: "lower",
    },
    retrans_timeout_events: {
      readableName: "Retransmission Timeout Events",
      description:
        "The number of times EFA SRD traffic timed out and resulted in a network path change. Available on Nitro v4 and later instances.",
      desired: "lower",
    },
    impaired_remote_conn_events: {
      readableName: "Impaired Remote Connection Events",
      description:
        "The number of times EFA SRD connections entered an impaired state, resulting in a reduced throughput rate limit. Available on Nitro v4 and later instances.",
      desired: "lower",
    },
    unresponsive_remote_events: {
      readableName: "Unresponsive Remote Events",
      description:
        "The number of times an EFA SRD remote connection was unresponsive. Available on Nitro v4 and later instances.",
      desired: "lower",
    },
    lifespan: {
      readableName: "Device Lifespan",
      description: "The time in seconds since the EFA device was initialized or last reset.",
      desired: "depends",
      unit: "Seconds",
    },
    submitted_cmds: {
      readableName: "Submitted Commands",
      description:
        "Total number of admin commands submitted to the EFA device. Admin commands handle control-plane operations such as queue pair creation, memory registration, and device configuration.",
      desired: "depends",
    },
    completed_cmds: {
      readableName: "Completed Commands",
      description:
        "Total number of admin commands that completed successfully on the EFA device. Comparing this with submitted_cmds reveals how many commands were lost or timed out.",
      desired: "depends",
    },
    no_completion_cmds: {
      readableName: "No Completion Commands",
      description:
        "Number of admin commands that were submitted but never received a completion from the EFA device. This typically indicates a device hang or communication failure on the control plane.",
      desired: "lower",
    },
    cmds_err: {
      readableName: "Command Errors",
      description:
        "Number of admin commands that completed with an error status. Command errors indicate the EFA device rejected or failed to execute a control-plane operation such as resource allocation or configuration.",
      desired: "lower",
    },
    keep_alive_rcvd: {
      readableName: "Keep Alive Received",
      description:
        "Number of keep-alive messages received from the EFA device. The driver uses keep-alive messages to monitor device health; a gap in these messages triggers a device reset.",
      desired: "depends",
    },
    alloc_pd_err: {
      readableName: "Allocate Protection Domain Errors",
      description:
        "Number of failed protection domain (PD) allocation attempts. A PD groups related RDMA resources for access control; allocation failures prevent creation of new queue pairs and memory regions.",
      desired: "lower",
    },
    alloc_mr_err: {
      readableName: "Allocate Memory Region Errors",
      description:
        "Number of failed memory region (MR) allocation attempts. Memory regions must be registered with the EFA device before they can be used for RDMA operations; failures here block data transfer setup.",
      desired: "lower",
    },
    reg_mr_err: {
      readableName: "Register Memory Region Errors",
      description:
        "Number of failed memory region registration attempts. Registration maps user-space memory for direct device access; failures prevent the application from using that memory buffer for RDMA.",
      desired: "lower",
    },
    get_dma_mr_err: {
      readableName: "Get DMA Memory Region Errors",
      description:
        "Number of failed DMA memory region acquisition attempts. DMA memory regions are used for kernel-level RDMA operations; failures indicate the device could not set up the required DMA mappings.",
      desired: "lower",
    },
    alloc_ucontext_err: {
      readableName: "Allocate User Context Errors",
      description:
        "Number of failed user context allocation attempts. A user context is created when an application opens the EFA device; failures prevent the application from accessing EFA resources.",
      desired: "lower",
    },
    create_qp_err: {
      readableName: "Create Queue Pair Errors",
      description:
        "Number of failed queue pair (QP) creation attempts. Queue pairs are the fundamental communication endpoints for RDMA; creation failures prevent establishing new RDMA connections.",
      desired: "lower",
    },
    create_cq_err: {
      readableName: "Create Completion Queue Errors",
      description:
        "Number of failed completion queue (CQ) creation attempts. Completion queues receive notifications when RDMA operations finish; creation failures prevent setting up the completion notification path.",
      desired: "lower",
    },
    create_ah_err: {
      readableName: "Create Address Handle Errors",
      description:
        "Number of failed address handle (AH) creation attempts. Address handles store the routing information needed to reach a remote EFA endpoint; failures prevent establishing communication with that peer.",
      desired: "lower",
    },
    mmap_err: {
      readableName: "Memory Map Errors",
      description:
        "Number of failed mmap operations on the EFA device. The driver uses mmap to map device registers and queues into user-space; failures prevent the application from directly accessing EFA hardware resources.",
      desired: "lower",
    },
  },
};
