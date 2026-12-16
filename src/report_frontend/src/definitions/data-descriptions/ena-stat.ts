import type { DataDescription } from "../data-descriptions";
import {
  EC2_NETWORK_BANDWIDTH_ALLOWANCE_RECOMMENDATIONS,
  EC2_NETWORK_LINK_LOCAL_ALLOWANCE_RECOMMENDATIONS,
  EC2_NETWORK_PPS_ALLOWANCE_RECOMMENDATIONS,
  EC2_NETWORK_TRACKED_CONNECTIONS_ALLOWANCE_RECOMMENDATIONS,
} from "./optimization-guides";

export const ENA_STAT_DATA_DESCRIPTION: DataDescription = {
  readableName: "ENA Stats",
  summary:
    "ENA (Elastic Network Adapter) stats metrics measure network performance and health for AWS EC2 instances using ENA drivers. The data is collected from ethtool statistics and provides insights into packet processing, errors, and resource utilization. Per-queue metrics (queue_N_tx_* and queue_N_rx_*) are aggregated into their base metric name with per-queue series.",
  defaultUnit: "Count",
  defaultHelpfulLinks: [
    "https://docs.aws.amazon.com/AWSEC2/latest/UserGuide/monitoring-network-performance-ena.html",
    "https://docs.aws.amazon.com/AWSEC2/latest/UserGuide/ena-nitro-perf.html",
  ],
  fieldDescriptions: {
    bw_in_allowance_exceeded: {
      readableName: "Inbound Bandwidth Allowance Exceeded",
      description:
        "Number of packets queued or dropped because the inbound aggregate bandwidth exceeded the maximum for the instance.",
      desired: "lower",
      optimization: [EC2_NETWORK_BANDWIDTH_ALLOWANCE_RECOMMENDATIONS],
    },
    bw_out_allowance_exceeded: {
      readableName: "Outbound Bandwidth Allowance Exceeded",
      description:
        "Number of packets queued or dropped because the outbound aggregate bandwidth exceeded the maximum for the instance.",
      desired: "lower",
      optimization: [EC2_NETWORK_BANDWIDTH_ALLOWANCE_RECOMMENDATIONS],
    },
    conntrack_allowance_exceeded: {
      readableName: "Connection Tracking Allowance Exceeded",
      description:
        "Number of packets dropped because the number of tracked connection exceeded the maximum for the instance and new connections could not be established. This can result in packet loss for traffic to or from the instance. The security group tracks each connection established to ensure that return packets are delivered as expected. There is a maximum number of connections that can be tracked per instance.",
      desired: "lower",
      optimization: [EC2_NETWORK_TRACKED_CONNECTIONS_ALLOWANCE_RECOMMENDATIONS],
    },
    linklocal_allowance_exceeded: {
      readableName: "Link Local Service Allowance Exceeded",
      description:
        "Number of packets dropped because the PPS of the traffic to local proxy services exceeded the maximum for the network interface. This impacts traffic to the DNS service, the Instance Metadata Service, and the Amazon Time Sync Service, but does not impact traffic to custom DNS resolvers.",
      desired: "lower",
      optimization: [EC2_NETWORK_LINK_LOCAL_ALLOWANCE_RECOMMENDATIONS],
    },
    pps_allowance_exceeded: {
      readableName: "Packet-per-second Allowance Exceeded",
      description:
        "Number of packets queued or dropped because the bidirectional Packet-per-second (PPS) exceeded the maximum for the instance. PPS allowance is enforced separately to the overall bandwidth allowance and, while the instance may still be under overall bandwidth allowance, the PPS allowance may exceed if the mean packet size is small",
      desired: "lower",
      optimization: [EC2_NETWORK_PPS_ALLOWANCE_RECOMMENDATIONS],
    },
    conntrack_allowance_available: {
      readableName: "Connection Tracking Allowance Available",
      description:
        "The number of tracked connections that can be established by the instance before hitting the Connections Tracked allowance of that instance type. The security group tracks certain connections established to ensure that return packets are delivered as expected. There is a maximum number of connections that can be tracked per instance.",
      desired: "higher",
      optimization: [EC2_NETWORK_TRACKED_CONNECTIONS_ALLOWANCE_RECOMMENDATIONS],
    },
    ena_srd_mode: {
      readableName: "ENA Express Mode",
      description:
        "Indicates whether ENA Express is configured. 0 = ENA Express off, UDP off; 1 = ENA Express on, UDP off; 2 = ENA Express off, UDP on (only happens after disabling the previously enabled ENA Express with UDP); 3 = ENA Express on, UDP on.",
      desired: "fixed",
    },
    ena_srd_eligible_tx_pkts: {
      readableName: "ENA Express Eligible SRD TX Packets",
      description:
        "Number of transmitted packets that were eligible for SRD. If the metric's value is much larger than ena_srd_tx_pkts (the number of packages actually transmitted with SRD), eligible packets are not able to transmit via SRD and falling back to standard ENA transmission. This could happen when the network card attached to the instance has used up its maximum resources, or if packets are over the MTU limit. Packets can also fall into this gap during live migrations or live server updates. Additional troubleshooting is required to determine the root cause.",
      desired: "higher",
    },
    ena_srd_tx_pkts: {
      readableName: "ENA Express SRD TX Packets",
      description:
        "The number of SRD packets transmitted within a given time period. ENA Express is powered by AWS Scalable Reliable Datagram (SRD) technology, a high performance network transport protocol that uses dynamic routing to increase throughput and minimize tail latency.",
      desired: "higher",
    },
    ena_srd_rx_pkts: {
      readableName: "ENA Express SRD RX Packets",
      description:
        "The number of SRD packets received within a given time period. ENA Express is powered by AWS Scalable Reliable Datagram (SRD) technology, a high performance network transport protocol that uses dynamic routing to increase throughput and minimize tail latency.",
      desired: "higher",
    },
    ena_srd_resource_utilization: {
      readableName: "ENA Express SRD Resource Utilization",
      description:
        "The percentage of the maximum allowed memory utilization for concurrent SRD connections that the instance has consumed. As utilization approaches 100%, you can expect to see performance issues. ENA Express falls back from SRD to standard ENA transmission, and the possibility of dropped packets increases. High resource utilization is a sign that it’s time to scale the instance out to improve network performance.",
      desired: "lower",
      unit: "Utilization (%)",
    },
    total_resets: {
      readableName: "Total Resets",
      description:
        "Total number of ENA driver resets. A reset reinitializes the driver and temporarily disrupts network connectivity. Frequent resets indicate driver or hardware instability that should be investigated.",
      desired: "lower",
    },
    reset_fail: {
      readableName: "Reset Failures",
      description:
        "Number of ENA driver reset attempts that failed. A failed reset means the driver could not recover from an error state, potentially leaving the network interface in a degraded or non-functional state.",
      desired: "lower",
    },
    tx_timeout: {
      readableName: "TX Timeout",
      description:
        "Number of transmit timeout events where the kernel's TX watchdog detected that a transmit queue has not made progress within the expected time. This typically triggers a driver reset to recover.",
      desired: "lower",
    },
    wd_expired: {
      readableName: "Watchdog Expired",
      description:
        "Number of ENA driver watchdog timer expirations. The watchdog monitors driver health and triggers a reset when the device becomes unresponsive. Frequent expirations suggest device or driver issues.",
      desired: "lower",
    },
    admin_q_pause: {
      readableName: "Admin Queue Pause",
      description:
        "Number of times the ENA admin queue was paused. The admin queue handles control-plane operations such as queue creation and configuration. Pauses indicate the device is temporarily unable to process admin commands.",
      desired: "lower",
    },
    bad_tx_req_id: {
      readableName: "Bad TX Request ID",
      description:
        "Number of transmit completions received with an invalid request ID. This indicates a mismatch between the driver and device state, typically a sign of a firmware or driver bug.",
      desired: "lower",
    },
    bad_rx_req_id: {
      readableName: "Bad RX Request ID",
      description:
        "Number of receive completions with an invalid request ID. This indicates a mismatch between the driver and device state for receive operations.",
      desired: "lower",
    },
    bad_rx_desc_num: {
      readableName: "Bad RX Descriptor Number",
      description:
        "Number of receive completions referencing an invalid descriptor number. This indicates corruption or a bug in the driver-device communication for the receive path.",
      desired: "lower",
    },
    missing_intr: {
      readableName: "Missing Interrupt",
      description:
        "Number of expected hardware interrupts that were not received. The driver uses a watchdog mechanism to detect and recover from missed interrupts, which can cause temporary latency spikes.",
      desired: "lower",
    },
    suspected_poll_starvation: {
      readableName: "Suspected Poll Starvation",
      description:
        "Number of times the driver suspected that NAPI polling was not being scheduled frequently enough to keep up with incoming traffic. This can occur when CPU resources are contended or interrupt affinity is misconfigured.",
      desired: "lower",
    },
    missing_tx_cmpl: {
      readableName: "Missing TX Completion",
      description:
        "Number of transmit completions that were expected but not received within the timeout period. Missing completions can cause transmit queue stalls and may trigger a driver reset.",
      desired: "lower",
    },
    rx_desc_malformed: {
      readableName: "RX Descriptor Malformed",
      description:
        "Number of receive descriptors that were malformed or contained invalid data. This indicates a device firmware issue or memory corruption in the receive descriptor ring.",
      desired: "lower",
    },
    tx_desc_malformed: {
      readableName: "TX Descriptor Malformed",
      description:
        "Number of transmit descriptors that were malformed or contained invalid data. This indicates a device firmware issue or memory corruption in the transmit descriptor ring.",
      desired: "lower",
    },
    invalid_state: {
      readableName: "Invalid State",
      description:
        "Number of times the ENA driver detected an invalid internal state. This is a catch-all error counter for unexpected conditions that may require a driver reset to recover.",
      desired: "lower",
    },
    os_netdev_wd: {
      readableName: "OS Network Device Watchdog",
      description:
        "Number of times the Linux kernel's network device watchdog fired for this interface. The kernel watchdog monitors transmit queue activity and triggers when a queue appears hung.",
      desired: "lower",
    },
    missing_admin_interrupt: {
      readableName: "Missing Admin Interrupt",
      description:
        "Number of expected admin queue completion interrupts that were not received. The admin queue handles control-plane operations, and missing interrupts can delay queue management.",
      desired: "lower",
    },
    admin_to: {
      readableName: "Admin Timeout",
      description:
        "Number of admin queue command timeouts. An admin command timeout means the device did not respond to a control-plane request within the expected time, which may trigger a driver reset.",
      desired: "lower",
    },
    device_request_reset: {
      readableName: "Device Request Reset",
      description:
        "Number of reset requests initiated by the ENA device itself. The device may request a reset when it detects an internal error that requires reinitialization to recover.",
      desired: "lower",
    },
    missing_first_intr: {
      readableName: "Missing First Interrupt",
      description:
        "Number of times the first interrupt after queue creation was not received. This can indicate an interrupt configuration issue during queue initialization.",
      desired: "lower",
    },
    suspend: {
      readableName: "Suspend Events",
      description:
        "Number of times the ENA driver entered a suspended state, typically during system power management transitions such as hibernation or live migration.",
      desired: "lower",
    },
    resume: {
      readableName: "Resume Events",
      description:
        "Number of times the ENA driver resumed from a suspended state. Each resume should correspond to a prior suspend event.",
      desired: "lower",
    },
    interface_down: {
      readableName: "Interface Down",
      description:
        "Number of times the network interface was administratively brought down (e.g., via ifconfig down or ip link set down).",
      desired: "lower",
    },
    interface_up: {
      readableName: "Interface Up",
      description:
        "Number of times the network interface was administratively brought up (e.g., via ifconfig up or ip link set up).",
      desired: "lower",
    },
    ena_admin_q_aborted_cmd: {
      readableName: "Admin Queue Aborted Commands",
      description:
        "Number of admin queue commands that were aborted before completion. Aborted commands indicate the driver cancelled a pending control-plane operation, possibly due to a timeout or reset.",
      desired: "lower",
    },
    ena_admin_q_submitted_cmd: {
      readableName: "Admin Queue Submitted Commands",
      description:
        "Total number of commands submitted to the ENA admin queue. This reflects control-plane activity such as queue creation, destruction, and configuration changes.",
      desired: "depends",
    },
    ena_admin_q_completed_cmd: {
      readableName: "Admin Queue Completed Commands",
      description:
        "Total number of admin queue commands that completed successfully. Comparing this with submitted commands can reveal how many commands were lost or aborted.",
      desired: "depends",
    },
    ena_admin_q_out_of_space: {
      readableName: "Admin Queue Out of Space",
      description:
        "Number of times the admin queue ran out of space for new commands. This means the driver attempted to submit a control-plane command but the queue was full.",
      desired: "lower",
    },
    ena_admin_q_no_completion: {
      readableName: "Admin Queue No Completion",
      description:
        "Number of admin queue commands that received no completion from the device. This typically indicates a device hang or communication failure on the control plane.",
      desired: "lower",
    },
    num_of_active_io_queues: {
      readableName: "Number of Active I/O Queues",
      description:
        "Current number of active I/O queue pairs (TX + RX). This reflects the level of parallelism available for packet processing and is typically equal to the number of vCPUs or a configured maximum.",
      desired: "higher",
    },
    num_of_xdp_tx_queues: {
      readableName: "Number of XDP TX Queues",
      description:
        "Current number of dedicated XDP (eXpress Data Path) transmit queues. XDP queues are used for high-performance packet processing that bypasses the normal kernel networking stack.",
      desired: "higher",
    },
    // =====================================================================
    // ENA per-queue TX metrics (from ethtool -S, queue_N_tx_* transformed)
    // =====================================================================
    tx_bytes: {
      readableName: "TX Bytes",
      description:
        "Number of bytes transmitted per queue. This is the raw byte count from the ENA device, reflecting the total data volume sent through each transmit queue.",
      desired: "depends",
      unit: "Bytes",
    },
    tx_cnt: {
      readableName: "TX Packet Count",
      description:
        "Number of packets transmitted per queue. This is the raw packet count from the ENA device, reflecting transmit throughput at the queue level.",
      desired: "depends",
    },
    tx_tx_poll: {
      readableName: "TX Poll",
      description:
        "Number of times the transmit completion routine was invoked per queue. Each poll processes completed transmit descriptors and frees the associated buffers. A high poll count relative to packet count may indicate small batch sizes.",
      desired: "depends",
    },
    tx_doorbells: {
      readableName: "TX Doorbells",
      description:
        "Number of doorbell writes to the ENA device per transmit queue. A doorbell notifies the device that new transmit descriptors are ready for processing. Fewer doorbells relative to packets indicates efficient batching.",
      desired: "lower",
    },
    tx_unmask_interrupt: {
      readableName: "TX Unmask Interrupt",
      description:
        "Number of times the transmit interrupt was unmasked per queue. After NAPI polling completes, the driver unmasks the interrupt to receive the next completion notification.",
      desired: "depends",
    },
    tx_lost_interrupt: {
      readableName: "TX Lost Interrupt",
      description:
        "Number of times a software workaround was triggered to handle a lost hardware interrupt during transmission per queue. The driver detects this via a watchdog and re-polls for completions.",
      desired: "lower",
    },
    tx_queue_stop: {
      readableName: "TX Queue Stop",
      description:
        "Number of times a transmit queue was stopped because it ran out of descriptors. When stopped, the kernel queues packets in the qdisc layer until descriptors are freed by completions. Frequent stops indicate the queue depth is insufficient for the workload.",
      desired: "lower",
    },
    tx_queue_wakeup: {
      readableName: "TX Queue Wakeup",
      description:
        "Number of times a previously stopped transmit queue was restarted after descriptors became available. Each wakeup corresponds to a prior queue stop.",
      desired: "lower",
    },
    tx_dma_mapping_err: {
      readableName: "TX DMA Mapping Error",
      description:
        "Number of DMA mapping failures for transmit buffers per queue. A DMA mapping error means the driver could not map a packet buffer for device access, causing the packet to be dropped.",
      desired: "lower",
    },
    tx_linearize: {
      readableName: "TX Linearize",
      description:
        "Number of transmit packets that required linearization (copying scattered data into a single contiguous buffer) per queue. Linearization adds CPU overhead and indicates the packet layout was incompatible with the device's scatter-gather capabilities.",
      desired: "lower",
    },
    tx_linearize_failed: {
      readableName: "TX Linearize Failed",
      description:
        "Number of transmit packet linearization attempts that failed per queue, causing the packet to be dropped. This typically occurs due to memory allocation failure during the copy.",
      desired: "lower",
    },
    tx_napi_comp: {
      readableName: "TX NAPI Completions",
      description:
        "Number of times NAPI polling completed for a transmit queue, meaning all pending completions were processed and the driver returned to interrupt-driven mode.",
      desired: "depends",
    },
    tx_prepare_ctx_err: {
      readableName: "TX Prepare Context Error",
      description:
        "Number of transmit context preparation errors per queue. The driver prepares a context descriptor for each packet with offload information; a failure here drops the packet.",
      desired: "lower",
    },
    tx_bad_req_id: {
      readableName: "TX Bad Request ID",
      description:
        "Number of transmit completions with an invalid request ID per queue. This indicates a mismatch between the driver's descriptor tracking and the device's completion reports.",
      desired: "lower",
    },
    tx_llq_buffer_copy: {
      readableName: "TX LLQ Buffer Copy",
      description:
        "Number of packets copied into the Low Latency Queue (LLQ) push buffer per transmit queue. LLQ mode copies packet headers directly to device memory to reduce transmit latency.",
      desired: "depends",
    },
    tx_missed_tx: {
      readableName: "TX Missed TX",
      description:
        "Number of missed transmit opportunities per queue, where the driver had packets ready but could not submit them to the device in time.",
      desired: "lower",
    },
    tx_pending_timedout_pkt: {
      readableName: "TX Pending Timed Out Packets",
      description:
        "Number of transmit packets that timed out while pending in the queue. These packets were submitted to the device but never completed within the expected time.",
      desired: "lower",
    },
    tx_pending_timedout_pk: {
      readableName: "TX Pending Timed Out Packets (Legacy)",
      description:
        "Legacy counter for transmit packets that timed out while pending. This is an older variant of tx_pending_timedout_pkt found in some ENA driver versions.",
      desired: "lower",
    },
    tx_xdp_frags_exceeded: {
      readableName: "TX XDP Fragments Exceeded",
      description:
        "Number of XDP transmit operations that failed because the packet had more fragments than the device supports. The packet is dropped when this limit is exceeded.",
      desired: "lower",
    },
    tx_xdp_short_linear_par: {
      readableName: "TX XDP Short Linear Part",
      description:
        "Number of XDP transmit operations where the linear (non-fragmented) portion of the packet was too short for the device to process. This can occur when XDP modifies packet headers.",
      desired: "lower",
    },
    tx_xdp_short_linear_pa: {
      readableName: "TX XDP Short Linear Part (Legacy)",
      description:
        "Legacy counter for XDP transmit operations with a short linear part. This is an older variant of tx_xdp_short_linear_par found in some ENA driver versions.",
      desired: "lower",
    },
    tx_xsk_cnt: {
      readableName: "TX XSK Packet Count",
      description:
        "Number of packets transmitted through XDP sockets (AF_XDP) per queue. XDP sockets provide a high-performance zero-copy path for user-space packet processing.",
      desired: "depends",
    },
    tx_xsk_bytes: {
      readableName: "TX XSK Bytes",
      description: "Number of bytes transmitted through XDP sockets (AF_XDP) per queue.",
      desired: "depends",
      unit: "Bytes",
    },
    tx_xsk_need_wakeup_set: {
      readableName: "TX XSK Need Wakeup Set",
      description:
        "Number of times the XDP socket need-wakeup flag was set for a transmit queue, indicating the kernel needs to be woken up to process pending XSK transmit requests.",
      desired: "depends",
    },
    tx_xsk_wakeup_request: {
      readableName: "TX XSK Wakeup Request",
      description:
        "Number of wakeup requests issued for XDP socket transmit processing per queue. User-space sends a wakeup when it has new packets to transmit via AF_XDP.",
      desired: "depends",
    },
    // =====================================================================
    // ENA per-queue RX metrics (from ethtool -S, queue_N_rx_* transformed)
    // =====================================================================
    rx_bytes: {
      readableName: "RX Bytes",
      description:
        "Number of bytes received per queue. This is the raw byte count from the ENA device, reflecting the total data volume received through each receive queue.",
      desired: "depends",
      unit: "Bytes",
    },
    rx_cnt: {
      readableName: "RX Packet Count",
      description:
        "Number of packets received per queue. This is the raw packet count from the ENA device, reflecting receive throughput at the queue level.",
      desired: "depends",
    },
    rx_rx_copybreak_pkt: {
      readableName: "RX Copybreak Packets",
      description:
        "Number of received packets that were smaller than the copybreak threshold and were copied into a new smaller buffer per queue. This trades a memory copy for reduced memory usage on small packets.",
      desired: "depends",
    },
    rx_csum_good: {
      readableName: "RX Checksum Good",
      description:
        "Number of received packets where the hardware verified the checksum as correct per queue. Hardware checksum offload avoids redundant CPU-based checksum computation.",
      desired: "higher",
    },
    rx_refil_partial: {
      readableName: "RX Refill Partial",
      description:
        "Number of times the receive buffer ring could not be fully refilled per queue. Partial refills mean fewer buffers are available for incoming packets, which can lead to drops under high load.",
      desired: "lower",
    },
    rx_csum_bad: {
      readableName: "RX Checksum Bad",
      description:
        "Number of received packets where the hardware detected an invalid checksum per queue. These packets are passed to the kernel with a bad checksum flag and are typically dropped by the network stack.",
      desired: "lower",
    },
    rx_page_alloc_fail: {
      readableName: "RX Page Allocation Failure",
      description:
        "Number of memory page allocation failures when refilling the receive buffer ring per queue. Allocation failures reduce the number of available receive buffers and can cause packet drops under memory pressure.",
      desired: "lower",
    },
    rx_skb_alloc_fail: {
      readableName: "RX SKB Allocation Failure",
      description:
        "Number of socket buffer (sk_buff) allocation failures during receive processing per queue. An SKB allocation failure means the driver could not create the kernel data structure needed to pass the packet up the network stack.",
      desired: "lower",
    },
    rx_bad_desc_num: {
      readableName: "RX Bad Descriptor Number",
      description:
        "Number of receive completions referencing an invalid descriptor number per queue. This indicates corruption or a bug in the driver-device communication for the receive path.",
      desired: "lower",
    },
    rx_bad_req_id: {
      readableName: "RX Bad Request ID",
      description:
        "Number of receive completions with an invalid request ID per queue. This indicates a mismatch between the driver's descriptor tracking and the device's completion reports.",
      desired: "lower",
    },
    rx_empty_rx_ring: {
      readableName: "RX Empty Ring",
      description:
        "Number of times the receive ring was found completely empty per queue. An empty ring means no buffers were available for incoming packets, causing all arriving packets to be dropped by the device.",
      desired: "lower",
    },
    rx_csum_unchecked: {
      readableName: "RX Checksum Unchecked",
      description:
        "Number of received packets where the hardware did not perform checksum verification per queue. The kernel's software checksum path handles these packets instead.",
      desired: "depends",
    },
    rx_dma_mapping_err: {
      readableName: "RX DMA Mapping Error",
      description:
        "Number of DMA mapping failures for receive buffers per queue. A DMA mapping error means the driver could not map a buffer for device access, reducing the number of available receive slots.",
      desired: "lower",
    },
    rx_xdp_aborted: {
      readableName: "RX XDP Aborted",
      description:
        "Number of packets for which the XDP program returned XDP_ABORTED per queue. This typically indicates a bug in the XDP program and the packet is dropped with a trace event.",
      desired: "lower",
    },
    rx_xdp_drop: {
      readableName: "RX XDP Drop",
      description:
        "Number of packets intentionally dropped by the XDP program (XDP_DROP verdict) per queue. This is the expected fast-path drop mechanism for XDP-based filtering.",
      desired: "depends",
    },
    rx_xdp_pass: {
      readableName: "RX XDP Pass",
      description:
        "Number of packets passed by the XDP program to the normal kernel networking stack (XDP_PASS verdict) per queue.",
      desired: "depends",
    },
    rx_xdp_tx: {
      readableName: "RX XDP TX",
      description:
        "Number of packets transmitted back out the same interface by the XDP program (XDP_TX verdict) per queue. This enables hairpin forwarding without going through the kernel stack.",
      desired: "depends",
    },
    rx_xdp_invalid: {
      readableName: "RX XDP Invalid",
      description:
        "Number of packets for which the XDP program returned an unrecognized verdict per queue. Invalid verdicts are treated as errors and the packet is dropped.",
      desired: "lower",
    },
    rx_xdp_redirect: {
      readableName: "RX XDP Redirect",
      description:
        "Number of packets redirected by the XDP program to another interface, CPU, or XDP socket (XDP_REDIRECT verdict) per queue.",
      desired: "depends",
    },
    rx_lpc_warm_up: {
      readableName: "RX LPC Warm Up",
      description:
        "Number of Local Page Cache (LPC) warm-up operations per receive queue. The LPC caches recently freed pages for reuse in the same NUMA node, and warm-up populates this cache.",
      desired: "depends",
    },
    rx_lpc_full: {
      readableName: "RX LPC Full",
      description:
        "Number of times the Local Page Cache was full when the driver attempted to return a page per receive queue. A full LPC means the page must be freed back to the kernel allocator instead of being cached for reuse.",
      desired: "lower",
    },
    rx_lpc_wrong_numa: {
      readableName: "RX LPC Wrong NUMA",
      description:
        "Number of times a page from the Local Page Cache belonged to a different NUMA node than the one processing the receive queue. Cross-NUMA memory access adds latency to packet processing.",
      desired: "lower",
    },
    rx_zc_queue_pkt_copy: {
      readableName: "RX Zero Copy Queue Packet Copy",
      description:
        "Number of packets that required a copy in zero-copy (AF_XDP) receive mode per queue. Ideally zero-copy mode avoids copies, so this counter indicates fallback to the copy path.",
      desired: "lower",
    },
    rx_xsk_need_wakeup_set: {
      readableName: "RX XSK Need Wakeup Set",
      description:
        "Number of times the XDP socket need-wakeup flag was set for a receive queue, indicating the kernel needs to be woken up to process pending XSK receive completions.",
      desired: "depends",
    },
  },
};
