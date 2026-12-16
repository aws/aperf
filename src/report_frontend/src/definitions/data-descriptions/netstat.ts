import type { DataDescription } from "../data-descriptions";
import { NETWORK_USAGE_INVESTIGATION } from "./optimization-guides";

export const NETSTAT_DATA_DESCRIPTION: DataDescription = {
  readableName: "TCP/IP Stats",
  summary:
    "Network stats metrics measure various networking stats at the TCP/IP layer. Note that since the metric values were computed using the delta between two snapshots, the first value is always zero.",
  defaultUnit: "Counts",
  fieldDescriptions: {
    "TcpExt:ArpFilter": {
      readableName: "ARP Filter Events",
      description: "Number of ARP packets filtered or dropped due to security policies or network configuration rules.",
      desired: "lower",
    },
    "IpExt:InBcastPkts": {
      readableName: "Incoming Broadcast Packets",
      description: "Number of broadcast packets received by the network interface from the local network segment.",
      desired: "depends",
    },
    "MPTcpExt:MPJoinAckRx": {
      readableName: "MPTCP Join ACK Received",
      description:
        "Multipath TCP join acknowledgment packets received for establishing additional subflows in MPTCP connections.",
      desired: "depends",
    },
    "MPTcpExt:RmAddr": {
      readableName: "MPTCP Remove Address",
      description: "Multipath TCP remove address operations for managing multiple network paths in MPTCP connections.",
      desired: "lower",
    },
    "TcpExt:TCPFastOpenCookieReqd": {
      readableName: "TCP Fast Open Cookie Required",
      description:
        "TCP Fast Open connections that required cookie validation for security before allowing data transmission.",
      desired: "lower",
    },
    "MPTcpExt:MPJoinSynAckRx": {
      readableName: "MPTCP Join SYN-ACK Received",
      description:
        "Multipath TCP join SYN-ACK packets received for establishing additional subflows in MPTCP connections.",
      desired: "depends",
    },
    "TcpExt:TCPDSACKRecv": {
      readableName: "TCP DSACK Received",
      description:
        "Duplicate Selective Acknowledgment packets received indicating duplicate data transmission and potential network issues.",
      desired: "lower",
    },
    "TcpExt:TCPDeliveredCE": {
      readableName: "TCP Delivered CE",
      description:
        "TCP packets delivered with Congestion Experienced marking indicating network congestion encountered during transmission.",
      desired: "lower",
    },
    "MPTcpExt:MPTCPRetrans": {
      readableName: "MPTCP Retransmissions",
      description: "Multipath TCP packet retransmissions across multiple network paths for reliable data delivery.",
      desired: "lower",
    },
    "TcpExt:PAWSActive": {
      readableName: "PAWS Active",
      description:
        "Protection Against Wrapped Sequences active connections preventing old duplicate packets from being accepted.",
      desired: "lower",
    },
    "TcpExt:TCPDSACKUndo": {
      readableName: "TCP DSACK Undo",
      description:
        "TCP congestion control undo operations triggered by Duplicate Selective Acknowledgments indicating false loss detection.",
      desired: "lower",
    },
    "MPTcpExt:MPJoinSynAckHMacFailure": {
      readableName: "MPTCP Join SYN-ACK HMAC Failure",
      description: "Multipath TCP join SYN-ACK packets with HMAC authentication failures indicating security issues.",
      desired: "lower",
    },
    "TcpExt:BusyPollRxPackets": {
      readableName: "Busy Poll RX Packets",
      description:
        "Packets received using busy polling for reduced latency in high-performance networking applications.",
      desired: "higher",
    },
    "TcpExt:TCPACKSkippedChallenge": {
      readableName: "TCP ACK Skipped Challenge",
      description: "TCP acknowledgments skipped due to challenge ACK rate limiting for security protection.",
      desired: "lower",
    },
    "TcpExt:TCPSackMerged": {
      readableName: "TCP SACK Merged",
      description: "TCP Selective Acknowledgment blocks merged to reduce protocol overhead and improve efficiency.",
      desired: "lower",
    },
    "MPTcpExt:DSSCorruptionReset": {
      readableName: "MPTCP DSS Corruption Reset",
      description:
        "Multipath TCP connections reset due to Data Sequence Signal corruption indicating data integrity issues.",
      desired: "lower",
    },
    "IpExt:ReasmOverlaps": {
      readableName: "IP Reassembly Overlaps",
      description:
        "IP packet fragments with overlapping data during reassembly indicating potential fragmentation issues or attacks.",
      desired: "lower",
    },
    "MPTcpExt:MPCapableFallbackACK": {
      readableName: "MPTCP Capable Fallback ACK",
      description: "Multipath TCP connections falling back to regular TCP due to capability negotiation failures.",
      desired: "lower",
    },
    "TcpExt:SpuriousRtxHostQueues": {
      readableName: "TCP Spurious Retransmit Host Queues",
      description:
        "TCP spurious retransmissions caused by host queue management issues that can indicate network stack inefficiencies.",
      desired: "lower",
    },
    "TcpExt:WantZeroWindowAdv": {
      readableName: "TCP Want Zero Window Advertise",
      description:
        "TCP connections that want to advertise a zero window size to pause incoming data when receive buffers are full.",
      desired: "lower",
    },
    "TcpExt:ReqQFullDrop": {
      readableName: "TCP Request Queue Full Drop",
      description:
        "TCP connection requests dropped because the server's request queue is full indicating potential overload conditions.",
      desired: "lower",
    },
    "TcpExt:OutOfWindowIcmps": {
      readableName: "Out of Window ICMPs",
      description:
        "ICMP packets received outside the expected TCP sequence window indicating potential network issues or attacks.",
      desired: "lower",
    },
    "MPTcpExt:RmSubflow": {
      readableName: "MPTCP Remove Subflow",
      description: "Multipath TCP subflow removal operations for managing multiple network paths in MPTCP connections.",
      desired: "lower",
    },
    "TcpExt:TCPLossFailures": {
      readableName: "TCP Loss Failures",
      description: "TCP loss recovery failures indicating unsuccessful attempts to recover from packet loss events.",
      desired: "lower",
    },
    "IpExt:OutBcastPkts": {
      readableName: "Outgoing Broadcast Packets",
      description: "Number of broadcast packets transmitted by the network interface to the local network segment.",
      desired: "lower",
    },
    "TcpExt:TCPDSACKRecvSegs": {
      readableName: "TCP DSACK Received Segments",
      description:
        "Duplicate Selective Acknowledgment segments received indicating duplicate data transmission issues.",
      desired: "lower",
    },
    "TcpExt:TCPFastOpenBlackhole": {
      readableName: "TCP Fast Open Blackhole",
      description: "TCP Fast Open connections that encountered blackhole detection indicating network path issues.",
      desired: "lower",
    },
    "IpExt:InNoECTPkts": {
      readableName: "Incoming Non-ECT Packets",
      description:
        "IP packets received without Explicit Congestion Notification marking indicating no congestion awareness.",
      desired: "lower",
    },
    "MPTcpExt:EchoAdd": {
      readableName: "MPTCP Echo Add",
      description: "Multipath TCP echo add operations for managing address advertisements in MPTCP connections.",
      desired: "lower",
    },
    "IpExt:OutMcastOctets": {
      readableName: "Outgoing Multicast Octets",
      description: "Total bytes transmitted in multicast packets for group communication.",
      unit: "Bytes",
      desired: "lower",
    },
    "TcpExt:TCPAutoCorking": {
      readableName: "TCP Auto Corking",
      description: "TCP connections using automatic corking to batch small writes for improved network efficiency.",
      desired: "lower",
    },
    "MPTcpExt:DuplicateData": {
      readableName: "MPTCP Duplicate Data",
      description: "Multipath TCP duplicate data packets received across multiple subflows.",
      desired: "lower",
    },
    "TcpExt:TCPRcvCoalesce": {
      readableName: "TCP Receive Coalesce",
      description: "TCP segments coalesced in the receive path to reduce processing overhead.",
      desired: "lower",
    },
    "TcpExt:TCPHystartTrainDetect": {
      readableName: "TCP HyStart Train Detect",
      description: "TCP HyStart algorithm train detection events for congestion control optimization.",
      desired: "lower",
    },
    "TcpExt:TWRecycled": {
      readableName: "TIME-WAIT Recycled",
      description: "TCP TIME-WAIT sockets recycled for new connections to conserve resources.",
      desired: "lower",
    },
    "TcpExt:TCPOFODrop": {
      readableName: "TCP Out-of-Order Drop",
      description: "TCP out-of-order packets dropped due to receive buffer limitations or memory pressure.",
      desired: "lower",
    },
    "MPTcpExt:MPJoinNoTokenFound": {
      readableName: "MPTCP Join No Token Found",
      description: "Multipath TCP join attempts that failed because no matching connection token was found.",
      desired: "lower",
    },
    "TcpExt:TCPRetransFail": {
      readableName: "TCP Retransmission Fail",
      description: "TCP retransmission attempts that failed due to network issues or connection problems.",
      desired: "lower",
    },
    "TcpExt:PAWSEstab": {
      readableName: "PAWS Established",
      description:
        "Protection Against Wrapped Sequences established connections preventing old duplicate packets from being accepted.",
      desired: "lower",
    },
    "TcpExt:TCPSynRetrans": {
      readableName: "TCP SYN Retransmissions",
      description: "TCP SYN packet retransmissions due to connection establishment failures or network issues.",
      desired: "lower",
    },
    "TcpExt:TCPPureAcks": {
      readableName: "TCP Pure ACKs",
      description:
        "Count of TCP acknowledgment packets that contain no data payload and are used purely for connection management and flow control.",
      desired: "depends",
    },
    "MPTcpExt:MPCapableACKRX": {
      readableName: "MPTCP Capable ACK Received",
      description: "Multipath TCP capable acknowledgment packets received during connection establishment.",
      desired: "lower",
    },
    "TcpExt:TCPMinTTLDrop": {
      readableName: "TCP Minimum TTL Drop",
      description:
        "TCP packets dropped because their TTL value was below the configured minimum threshold for security.",
      desired: "lower",
    },
    "TcpExt:TW": {
      readableName: "TCP TIME-WAIT",
      description: "TCP connections transitioning to or operating in the TIME-WAIT state for connection cleanup.",
      desired: "lower",
    },
    "TcpExt:IPReversePathFilter": {
      readableName: "IP Reverse Path Filter",
      description:
        "IP packets dropped due to reverse path filtering violations indicating potential spoofing or routing issues.",
      desired: "lower",
    },
    "TcpExt:TCPSackRecovery": {
      readableName: "TCP SACK Recovery",
      description:
        "TCP Selective Acknowledgment based loss recovery events for efficient retransmission of missing segments.",
      desired: "lower",
    },
    "TcpExt:TCPRenoReorder": {
      readableName: "TCP Reno Reorder",
      description: "TCP Reno algorithm packet reordering detections indicating out-of-order packet delivery.",
      desired: "lower",
    },
    "TcpExt:TCPOFOQueue": {
      readableName: "TCP Out-of-Order Queue",
      description:
        "TCP out-of-order packets queued for later processing when segments arrive before expected sequence numbers.",
      desired: "lower",
    },
    "TcpExt:TcpDuplicateDataRehash": {
      readableName: "TCP Duplicate Data Rehash",
      description: "TCP connections that required hash table rehashing due to duplicate data detection and processing.",
      desired: "lower",
    },
    "TcpExt:TCPAbortOnMemory": {
      readableName: "TCP Abort On Memory",
      description: "TCP connections aborted due to insufficient memory for connection processing.",
      desired: "lower",
    },
    "IpExt:InTruncatedPkts": {
      readableName: "IP Truncated Packets Received",
      description: "IP packets received that were truncated due to insufficient buffer space or transmission errors.",
      desired: "lower",
    },
    "TcpExt:TCPMemoryPressuresChrono": {
      readableName: "TCP Memory Pressures Chrono",
      description:
        "Chronological count of TCP memory pressure events indicating sustained memory constraints over time.",
      desired: "lower",
    },
    "TcpExt:TCPRcvCollapsed": {
      readableName: "TCP Receive Collapsed",
      description: "TCP receive buffer segments collapsed to save memory during high memory pressure conditions.",
      desired: "lower",
    },
    "MPTcpExt:MPJoinSynRx": {
      readableName: "MPTCP Join SYN Received",
      description: "Multipath TCP join SYN packets received for establishing additional subflows in MPTCP connections.",
      desired: "depends",
    },
    "IpExt:InCEPkts": {
      readableName: "IP CE Packets Received",
      description:
        "IP packets received with Congestion Experienced marking indicating network congestion encountered during transmission.",
      desired: "lower",
    },
    "TcpExt:TCPSlowStartRetrans": {
      readableName: "TCP Slow Start Retransmissions",
      description: "TCP retransmissions that occurred during the slow start phase of congestion control.",
      desired: "lower",
    },
    "TcpExt:TCPFastOpenActive": {
      readableName: "TCP Fast Open Active",
      description: "TCP connections that actively used Fast Open to send data with the initial SYN packet.",
      desired: "higher",
    },
    "TcpExt:PFMemallocDrop": {
      readableName: "PF Memory Allocation Drop",
      description: "Packets dropped due to page frame memory allocation failures during network processing.",
      desired: "lower",
    },
    "TcpExt:TCPBacklogCoalesce": {
      readableName: "TCP Backlog Coalesce",
      description: "TCP segments coalesced in the backlog queue to reduce processing overhead and improve efficiency.",
      desired: "higher",
    },
    "TcpExt:TCPSpuriousRTOs": {
      readableName: "TCP Spurious RTOs",
      description: "TCP spurious retransmission timeouts that were later determined to be unnecessary.",
      desired: "lower",
    },
    "TcpExt:TCPMigrateReqFailure": {
      readableName: "TCP Migrate Request Failure",
      description: "TCP connection migration requests that failed during socket migration between CPU cores.",
      desired: "lower",
    },
    "TcpExt:DelayedACKs": {
      readableName: "Delayed ACKs",
      description:
        "TCP acknowledgments that were delayed to potentially piggyback on outgoing data packets for improved network efficiency.",
      desired: "moderate",
    },
    "MPTcpExt:AddAddr": {
      readableName: "MPTCP Add Address",
      description:
        "Multipath TCP add address operations for advertising additional network interfaces to establish multiple subflows.",
      desired: "lower",
    },
    "TcpExt:TCPMD5NotFound": {
      readableName: "TCP MD5 Not Found",
      description: "TCP connections that failed MD5 signature verification because the expected MD5 key was not found.",
      desired: "lower",
    },
    "IpExt:InCsumErrors": {
      readableName: "IP Checksum Errors",
      description: "IP packets received with invalid checksums indicating data corruption during transmission.",
      desired: "lower",
    },
    "MPTcpExt:InfiniteMapRx": {
      readableName: "MPTCP Infinite Map Received",
      description:
        "Multipath TCP infinite mapping packets received indicating the entire remaining data stream maps to one subflow.",
      desired: "lower",
    },
    "TcpExt:TCPChallengeACK": {
      readableName: "TCP Challenge ACK",
      description:
        "TCP challenge acknowledgments sent to verify connection state and prevent blind attacks on established connections.",
      desired: "lower",
    },
    "TcpExt:TCPMD5Unexpected": {
      readableName: "TCP MD5 Unexpected",
      description:
        "TCP packets received with unexpected MD5 signatures when MD5 authentication was not expected for the connection.",
      desired: "lower",
    },
    "TcpExt:TCPToZeroWindowAdv": {
      readableName: "TCP To Zero Window Advertise",
      description:
        "TCP connections that advertised a zero window size to pause incoming data when receive buffers became full.",
      desired: "lower",
    },
    "TcpExt:TCPRenoFailures": {
      readableName: "TCP Reno Failures",
      description:
        "TCP Reno congestion control algorithm failures during loss recovery indicating network congestion handling issues.",
      desired: "lower",
    },
    "TcpExt:TCPMTUPSuccess": {
      readableName: "TCP MTU Probe Success",
      description:
        "Successful TCP Maximum Transmission Unit path discovery probes for optimizing packet size across network paths.",
      desired: "higher",
    },
    "TcpExt:TCPSACKDiscard": {
      readableName: "TCP SACK Discard",
      description:
        "TCP Selective Acknowledgment blocks discarded due to invalid or duplicate sequence numbers during loss recovery.",
      desired: "lower",
    },
    "TcpExt:TCPHPHits": {
      readableName: "TCP High Performance Hits",
      description: "TCP high performance path cache hits for optimized packet processing and routing decisions.",
      desired: "higher",
    },
    "TcpExt:TCPHystartDelayDetect": {
      readableName: "TCP HyStart Delay Detect",
      description: "TCP HyStart algorithm delay-based congestion detection events for improved slow start exit timing.",
      desired: "lower",
    },
    "TcpExt:TCPAbortOnData": {
      readableName: "TCP Abort On Data",
      description:
        "TCP connections aborted due to unexpected data received during connection termination or invalid states.",
      desired: "lower",
    },
    "TcpExt:TCPFastOpenPassiveAltKey": {
      readableName: "TCP Fast Open Passive Alt Key",
      description: "TCP Fast Open passive connections using alternative key validation for enhanced security.",
      desired: "lower",
    },
    "TcpExt:TCPECNRehash": {
      readableName: "TCP ECN Rehash",
      description:
        "TCP connections requiring hash table rehashing due to Explicit Congestion Notification state changes.",
      desired: "lower",
    },
    "TcpExt:TCPDelivered": {
      readableName: "TCP Delivered",
      description:
        "Total number of TCP data packets successfully delivered to applications indicating successful data transmission.",
      desired: "higher",
    },
    "MPTcpExt:OFOQueueTail": {
      readableName: "MPTCP OFO Queue Tail",
      description: "Multipath TCP out-of-order packets queued at the tail for reordering across multiple subflows.",
      desired: "lower",
    },
    "TcpExt:SyncookiesRecv": {
      readableName: "SYN Cookies Received",
      description: "TCP SYN cookies received and validated during connection establishment under high load conditions.",
      desired: "lower",
    },
    "TcpExt:TCPMigrateReqSuccess": {
      readableName: "TCP Migrate Request Success",
      description: "Successful TCP connection migration requests for load balancing or failover scenarios.",
      desired: "higher",
    },
    "TcpExt:TCPLossProbeRecovery": {
      readableName: "TCP Loss Probe Recovery",
      description:
        "TCP loss probe packets that successfully recovered from potential packet loss without triggering full retransmission.",
      desired: "higher",
    },
    "TcpExt:TCPHPAcks": {
      readableName: "TCP High Performance ACKs",
      description:
        "TCP high performance acknowledgment packets processed through optimized fast path for improved throughput.",
      desired: "higher",
    },
    "TcpExt:TCPSackFailures": {
      readableName: "TCP SACK Failures",
      description:
        "TCP Selective Acknowledgment processing failures due to invalid SACK blocks or sequence number issues.",
      desired: "lower",
    },
    "TcpExt:TCPReqQFullDoCookies": {
      readableName: "TCP Request Queue Full Do Cookies",
      description: "TCP SYN cookies generated when the request queue is full to handle connection overload situations.",
      desired: "lower",
    },
    "TcpExt:TCPACKSkippedSynRecv": {
      readableName: "TCP ACK Skipped SYN Received",
      description:
        "TCP acknowledgments skipped for connections in SYN-RECEIVED state to optimize connection establishment.",
      desired: "lower",
    },
    "TcpExt:TCPFastOpenPassive": {
      readableName: "TCP Fast Open Passive",
      description:
        "TCP Fast Open passive connections established allowing data transmission during the initial handshake.",
      desired: "higher",
    },
    "IpExt:InNoRoutes": {
      readableName: "IP Input No Routes",
      description: "IP packets received that could not be routed due to missing routing table entries.",
      desired: "lower",
    },
    "TcpExt:TCPOrigDataSent": {
      readableName: "TCP Original Data Sent",
      description:
        "TCP original data segments transmitted before any retransmissions indicating initial transmission efficiency.",
      desired: "depends",
    },
    "TcpExt:TCPLostRetransmit": {
      readableName: "TCP Lost Retransmit",
      description:
        "TCP retransmitted segments that were subsequently lost requiring additional retransmission attempts.",
      desired: "lower",
    },
    "TcpExt:TCPOFOMerge": {
      readableName: "TCP Out-of-Order Merge",
      description: "TCP out-of-order segments successfully merged into the receive queue for proper data sequencing.",
      desired: "higher",
    },
    "IpExt:InBcastOctets": {
      readableName: "IP Input Broadcast Octets",
      description: "Total bytes received from broadcast packets on the network interface.",
      unit: "Bytes",
      desired: "depends",
    },
    "TcpExt:SyncookiesFailed": {
      readableName: "SYN Cookies Failed",
      description: "TCP SYN cookies that failed validation during connection establishment under high load conditions.",
      desired: "lower",
    },
    "TcpExt:SyncookiesSent": {
      readableName: "SYN Cookies Sent",
      description:
        "TCP SYN cookies transmitted when the connection request queue is full to prevent denial of service.",
      desired: "lower",
    },
    "TcpExt:TCPAbortFailed": {
      readableName: "TCP Abort Failed",
      description: "TCP connection abort attempts that failed to properly terminate the connection.",
      desired: "lower",
    },
    "TcpExt:TCPAckCompressed": {
      readableName: "TCP ACK Compressed",
      description: "TCP acknowledgment packets compressed to reduce network overhead and improve bandwidth efficiency.",
      desired: "higher",
    },
    "IpExt:OutMcastPkts": {
      readableName: "IP Output Multicast Packets",
      description: "Number of multicast packets transmitted by the network interface.",
      desired: "depends",
    },
    "TcpExt:TCPDSACKOfoSent": {
      readableName: "TCP DSACK Out-of-Order Sent",
      description: "TCP Duplicate SACK blocks sent for out-of-order segments to inform sender of reception status.",
      desired: "lower",
    },
    "TcpExt:TCPDSACKOldSent": {
      readableName: "TCP DSACK Old Sent",
      description: "TCP Duplicate SACK blocks sent for previously acknowledged segments to clarify reception status.",
      desired: "lower",
    },
    "IpExt:InECT0Pkts": {
      readableName: "IP ECT0 Packets Received",
      description:
        "IP packets received with ECT(0) marking indicating ECN-capable transport with no congestion experienced.",
      desired: "depends",
    },
    "IpExt:InOctets": {
      readableName: "Incoming Octets",
      description: "Total number of bytes received by the network interface at the IP layer.",
      unit: "Bytes",
      desired: "depends",
      optimization: [NETWORK_USAGE_INVESTIGATION],
      helpfulLinks: ["https://aws.github.io/graviton/perfrunbook/debug_system_perf.html#check-network-usage"],
    },
    "IpExt:InMcastPkts": {
      readableName: "IP Multicast Packets Received",
      description: "Number of multicast packets received by the network interface for group communication.",
      desired: "depends",
    },
    "TcpExt:TCPKeepAlive": {
      readableName: "TCP Keep Alive",
      description: "TCP keep-alive packets sent to maintain idle connections and detect broken connections.",
      desired: "moderate",
    },
    "TcpExt:TCPACKSkippedTimeWait": {
      readableName: "TCP ACK Skipped Time Wait",
      description: "TCP acknowledgments skipped for connections in TIME-WAIT state to optimize connection cleanup.",
      desired: "lower",
    },
    "TcpExt:TCPFastRetrans": {
      readableName: "TCP Fast Retransmit",
      description: "TCP fast retransmission events triggered by duplicate acknowledgments indicating packet loss.",
      desired: "lower",
    },
    "TcpExt:TCPFromZeroWindowAdv": {
      readableName: "TCP From Zero Window Advertise",
      description:
        "TCP connections recovering from zero window advertisements when receive buffer space becomes available.",
      desired: "higher",
    },
    "MPTcpExt:MPCapableFallbackSYNACK": {
      readableName: "MPTCP Capable Fallback SYN-ACK",
      description:
        "Multipath TCP connections falling back to regular TCP during SYN-ACK phase due to capability negotiation issues.",
      desired: "lower",
    },
    "TcpExt:TCPPartialUndo": {
      readableName: "TCP Partial Undo",
      description:
        "TCP partial undo operations during congestion control recovery to optimize window size adjustments.",
      desired: "higher",
    },
    "MPTcpExt:NoDSSInWindow": {
      readableName: "MPTCP No DSS In Window",
      description:
        "Multipath TCP data sequence signal missing within the receive window causing subflow synchronization issues.",
      desired: "lower",
    },
    "TcpExt:TCPRenoRecoveryFail": {
      readableName: "TCP Reno Recovery Fail",
      description:
        "TCP Reno congestion control recovery failures requiring fallback to alternative recovery mechanisms.",
      desired: "lower",
    },
    "MPTcpExt:OFOMerge": {
      readableName: "MPTCP Out-of-Order Merge",
      description:
        "Multipath TCP out-of-order segments successfully merged across multiple subflows for proper data sequencing.",
      desired: "higher",
    },
    "IpExt:OutBcastOctets": {
      readableName: "IP Output Broadcast Octets",
      description: "Total bytes transmitted in broadcast packets on the network interface.",
      unit: "Bytes",
      desired: "depends",
    },
    "TcpExt:TCPFastOpenPassiveFail": {
      readableName: "TCP Fast Open Passive Fail",
      description: "TCP Fast Open passive connection attempts that failed during the initial handshake process.",
      desired: "lower",
    },
    "TcpExt:TCPSYNChallenge": {
      readableName: "TCP SYN Challenge",
      description: "TCP SYN challenge responses sent to validate connection requests and prevent SYN flood attacks.",
      desired: "lower",
    },
    "TcpExt:DelayedACKLost": {
      readableName: "Delayed ACK Lost",
      description:
        "TCP delayed acknowledgments that were lost requiring retransmission and potentially impacting performance.",
      desired: "lower",
    },
    "TcpExt:TCPDSACKIgnoredNoUndo": {
      readableName: "TCP DSACK Ignored No Undo",
      description: "TCP Duplicate SACK blocks ignored when undo operations are not available during loss recovery.",
      desired: "lower",
    },
    "TcpExt:TCPSACKReneging": {
      readableName: "TCP SACK Reneging",
      description:
        "TCP Selective Acknowledgment reneging events where previously acknowledged data is later reported as missing.",
      desired: "lower",
    },
    "TcpExt:TCPLossProbes": {
      readableName: "TCP Loss Probes",
      description:
        "TCP loss probe packets sent to detect potential packet loss without waiting for timeout expiration.",
      desired: "lower",
    },
    "TcpExt:TCPZeroWindowDrop": {
      readableName: "TCP Zero Window Drop",
      description: "TCP packets dropped due to zero window conditions when the receiver cannot accept more data.",
      desired: "lower",
    },
    "TcpExt:TCPHystartDelayCwnd": {
      readableName: "TCP HyStart Delay Congestion Window",
      description:
        "TCP HyStart algorithm congestion window adjustments based on delay measurements for optimal throughput.",
      desired: "higher",
    },
    "TcpExt:TCPSackShiftFallback": {
      readableName: "TCP SACK Shift Fallback",
      description:
        "TCP SACK processing fallback when shift operations cannot be performed requiring alternative handling methods.",
      desired: "lower",
    },
    "TcpExt:TCPAbortOnLinger": {
      readableName: "TCP Abort On Linger",
      description:
        "TCP connections aborted during linger timeout when socket close operations cannot complete gracefully.",
      desired: "lower",
    },
    "TcpExt:TCPDSACKIgnoredDubious": {
      readableName: "TCP DSACK Ignored Dubious",
      description: "TCP Duplicate SACK blocks ignored due to dubious or suspicious sequence number information.",
      desired: "lower",
    },
    "TcpExt:TCPBacklogDrop": {
      readableName: "TCP Backlog Drop",
      description: "TCP connection requests dropped due to listen backlog queue overflow during high connection load.",
      desired: "lower",
    },
    "TcpExt:EmbryonicRsts": {
      readableName: "Embryonic RSTs",
      description: "TCP reset packets sent for connections in embryonic state before full establishment.",
      desired: "lower",
    },
    "TcpExt:TCPDeferAcceptDrop": {
      readableName: "TCP Defer Accept Drop",
      description:
        "TCP connections dropped due to deferred accept timeout when no data is received within the specified time.",
      desired: "lower",
    },
    "TcpExt:TCPTimeouts": {
      readableName: "TCP Timeouts",
      description:
        "Number of TCP connection timeouts indicating network congestion or connectivity issues that may impact application performance.",
      desired: "lower",
    },
    "TcpExt:TCPDSACKOfoRecv": {
      readableName: "TCP DSACK Out-of-Order Received",
      description: "TCP Duplicate SACK blocks received for out-of-order segments indicating network reordering issues.",
      desired: "lower",
    },
    "TcpExt:DelayedACKLocked": {
      readableName: "Delayed ACK Locked",
      description:
        "TCP delayed acknowledgments locked due to socket buffer constraints preventing immediate transmission.",
      desired: "lower",
    },
    "TcpExt:TCPWinProbe": {
      readableName: "TCP Window Probe",
      description:
        "TCP window probe packets sent to detect when the receiver's window opens after zero window conditions.",
      desired: "lower",
    },
    "TcpExt:TCPMemoryPressures": {
      readableName: "TCP Memory Pressures",
      description: "TCP memory pressure events when socket buffer allocation fails due to system memory constraints.",
      desired: "lower",
    },
    "TcpExt:OfoPruned": {
      readableName: "Out-of-Order Pruned",
      description:
        "TCP out-of-order segments pruned from the receive queue due to memory pressure or buffer limitations.",
      desired: "lower",
    },
    "TcpExt:TCPHystartTrainCwnd": {
      readableName: "TCP HyStart Train Congestion Window",
      description: "TCP HyStart algorithm congestion window training adjustments for optimal bandwidth utilization.",
      desired: "higher",
    },
    "TcpExt:TCPTimeWaitOverflow": {
      readableName: "TCP Time Wait Overflow",
      description: "TCP TIME-WAIT state overflow when too many connections are in the time-wait state.",
      desired: "lower",
    },
    "TcpExt:TCPWqueueTooBig": {
      readableName: "TCP Write Queue Too Big",
      description: "TCP write queue overflow when the transmission queue becomes too large for efficient processing.",
      desired: "lower",
    },
    "TcpExt:TCPMTUPFail": {
      readableName: "TCP MTU Probe Fail",
      description: "TCP Maximum Transmission Unit path discovery probe failures indicating network path MTU issues.",
      desired: "lower",
    },
    "TcpExt:TCPACKSkippedFinWait2": {
      readableName: "TCP ACK Skipped FIN-WAIT-2",
      description: "TCP acknowledgments skipped for connections in FIN-WAIT-2 state during connection termination.",
      desired: "lower",
    },
    "IpExt:InMcastOctets": {
      readableName: "IP Input Multicast Octets",
      description: "Total bytes received from multicast packets on the network interface.",
      unit: "Bytes",
      desired: "depends",
    },
    "TcpExt:TCPMD5Failure": {
      readableName: "TCP MD5 Failure",
      description: "TCP MD5 signature authentication failures indicating security or configuration issues.",
      desired: "lower",
    },
    "TcpExt:TCPRenoRecovery": {
      readableName: "TCP Reno Recovery",
      description: "TCP Reno congestion control recovery operations during packet loss detection and handling.",
      desired: "higher",
    },
    "TcpExt:RcvPruned": {
      readableName: "Receive Pruned",
      description: "TCP receive buffer segments pruned due to memory pressure or buffer overflow conditions.",
      desired: "lower",
    },
    "TcpExt:TCPACKSkippedPAWS": {
      readableName: "TCP ACK Skipped PAWS",
      description:
        "TCP acknowledgments skipped due to Protection Against Wrapped Sequences timestamp validation failures.",
      desired: "lower",
    },
    "MPTcpExt:MPJoinAckHMacFailure": {
      readableName: "MPTCP Join ACK HMAC Failure",
      description: "Multipath TCP join acknowledgment HMAC authentication failures during subflow establishment.",
      desired: "lower",
    },
    "TcpExt:LockDroppedIcmps": {
      readableName: "Lock Dropped ICMPs",
      description: "TCP ICMP messages dropped due to socket lock contention during processing.",
      desired: "lower",
    },
    "TcpExt:TCPSackRecoveryFail": {
      readableName: "TCP SACK Recovery Fail",
      description:
        "TCP Selective Acknowledgment recovery failures requiring fallback to alternative loss recovery mechanisms.",
      desired: "lower",
    },
    "TcpExt:TcpTimeoutRehash": {
      readableName: "TCP Timeout Rehash",
      description: "TCP connection timeout events requiring hash table rehashing for connection management.",
      desired: "lower",
    },
    "MPTcpExt:MPJoinSynBackupRx": {
      readableName: "MPTCP Join SYN Backup Received",
      description: "MPTCP MP_JOIN SYN packets received on backup subflows for multipath connection establishment.",
      desired: "lower",
    },
    "TcpExt:TCPTSReorder": {
      readableName: "TCP Timestamp Reorder",
      description: "TCP packets received with timestamp reordering indicating out-of-order delivery or network issues.",
      desired: "lower",
    },
    "TcpExt:TWKilled": {
      readableName: "TIME-WAIT Killed",
      description: "TCP connections in TIME-WAIT state that were killed due to resource constraints or timeout.",
      desired: "lower",
    },
    "TcpExt:TCPAbortOnTimeout": {
      readableName: "TCP Abort On Timeout",
      description:
        "TCP connections aborted due to timeout events during data transmission or connection establishment.",
      desired: "lower",
    },
    "MPTcpExt:DSSNotMatching": {
      readableName: "MPTCP DSS Not Matching",
      description: "MPTCP Data Sequence Signal (DSS) options that do not match expected sequence numbers.",
      desired: "lower",
    },
    "TcpExt:PruneCalled": {
      readableName: "TCP Prune Called",
      description: "TCP socket buffer pruning operations called to free memory during high memory pressure.",
      desired: "lower",
    },
    "TcpExt:TCPDSACKIgnoredOld": {
      readableName: "TCP DSACK Ignored Old",
      description: "TCP Duplicate SACK blocks ignored because they reference old sequence numbers.",
      desired: "lower",
    },
    "TcpExt:TCPLossUndo": {
      readableName: "TCP Loss Undo",
      description: "TCP loss recovery operations that were undone due to spurious loss detection.",
      desired: "higher",
    },
    "TcpExt:ListenOverflows": {
      readableName: "TCP Listen Overflows",
      description: "TCP listen queue overflows when incoming connection requests exceed the listen backlog.",
      desired: "lower",
    },
    "MPTcpExt:MPCapableSYNRX": {
      readableName: "MPTCP Capable SYN Received",
      description: "MPTCP-capable SYN packets received indicating multipath TCP capability negotiation.",
      desired: "depends",
    },
    "TcpExt:TCPACKSkippedSeq": {
      readableName: "TCP ACK Skipped Sequence",
      description: "TCP ACK packets skipped due to sequence number gaps or out-of-order delivery.",
      desired: "lower",
    },
    "TcpExt:TCPSACKReorder": {
      readableName: "TCP SACK Reorder",
      description: "TCP Selective Acknowledgment packets indicating reordered segments.",
      desired: "lower",
    },
    "TcpExt:TCPAbortOnClose": {
      readableName: "TCP Abort On Close",
      description: "TCP connections aborted during the close process due to errors or timeouts.",
      desired: "lower",
    },
    "TcpExt:TCPRcvQDrop": {
      readableName: "TCP Receive Queue Drop",
      description: "TCP packets dropped from the receive queue due to buffer overflow or resource constraints.",
      desired: "lower",
    },
    "TcpExt:TCPFastOpenListenOverflow": {
      readableName: "TCP Fast Open Listen Overflow",
      description: "TCP Fast Open listen queue overflows when TFO requests exceed the queue capacity.",
      desired: "lower",
    },
    "MPTcpExt:MPJoinSynAckBackupRx": {
      readableName: "MPTCP Join SYN-ACK Backup Received",
      description: "MPTCP MP_JOIN SYN-ACK packets received on backup subflows during connection establishment.",
      desired: "lower",
    },
    "IpExt:InECT1Pkts": {
      readableName: "IP ECT1 Packets In",
      description: "IP packets received with ECN Capable Transport (ECT1) marking for congestion notification.",
      desired: "depends",
    },
    "MPTcpExt:OFOQueue": {
      readableName: "MPTCP Out-of-Order Queue",
      description: "MPTCP packets queued due to out-of-order arrival across multiple subflows.",
      desired: "lower",
    },
    "TcpExt:TCPSackShifted": {
      readableName: "TCP SACK Shifted",
      description: "TCP SACK blocks that were shifted to optimize acknowledgment processing.",
      desired: "higher",
    },
    "MPTcpExt:DSSCorruptionFallback": {
      readableName: "MPTCP DSS Corruption Fallback",
      description: "MPTCP connections falling back to regular TCP due to Data Sequence Signal corruption.",
      desired: "lower",
    },
    "IpExt:OutOctets": {
      readableName: "Outgoing Octets",
      description: "Total number of bytes transmitted by the network interface at the IP layer.",
      unit: "Bytes",
      desired: "depends",
      optimization: [NETWORK_USAGE_INVESTIGATION],
      helpfulLinks: ["https://aws.github.io/graviton/perfrunbook/debug_system_perf.html#check-network-usage"],
    },
    "TcpExt:TCPFastOpenActiveFail": {
      readableName: "TCP Fast Open Active Fail",
      description: "TCP Fast Open connection attempts that failed during active open.",
      desired: "lower",
    },
    "TcpExt:ListenDrops": {
      readableName: "TCP Listen Drops",
      description: "TCP connection requests dropped at the listen socket due to resource constraints.",
      desired: "lower",
    },
    "TcpExt:TCPFullUndo": {
      readableName: "TCP Full Undo",
      description: "TCP congestion control state fully undone due to spurious loss detection.",
      desired: "higher",
    },
    "MPTcpExt:RcvWndConflictUpdate": {
      readableName: "MPTCP Receive Window Conflict Update",
      description: "MPTCP receive window conflicts requiring updates across subflows.",
      desired: "lower",
    },
    "MPTcpExt:PortAdd": {
      readableName: "MPTCP Port Add",
      description: "MPTCP ADD_ADDR options sent to advertise additional addresses with port numbers.",
      desired: "depends",
    },
    "MPTcpExt:AddAddrDrop": {
      readableName: "MPTCP Add Address Drop",
      description: "MPTCP ADD_ADDR options dropped due to processing errors or resource constraints.",
      desired: "lower",
    },
    "MPTcpExt:MPFailRx": {
      readableName: "MPTCP Fail Received",
      description: "MPTCP MP_FAIL options received indicating subflow failure.",
      desired: "lower",
    },
    "MPTcpExt:RmAddrTx": {
      readableName: "MPTCP Remove Address Transmit",
      description: "MPTCP REMOVE_ADDR options transmitted to remove addresses from the connection.",
      desired: "depends",
    },
    "MPTcpExt:MPRstRx": {
      readableName: "MPTCP Reset Received",
      description: "MPTCP MP_RST options received indicating connection reset.",
      desired: "lower",
    },
    "MPTcpExt:InfiniteMapTx": {
      readableName: "MPTCP Infinite Map Transmit",
      description: "MPTCP infinite data sequence mappings transmitted for fallback scenarios.",
      desired: "lower",
    },
    "TcpExt:TCPAODroppedIcmps": {
      readableName: "TCP AO Dropped ICMPs",
      description: "TCP Authentication Option packets dropped due to ICMP message validation failures.",
      desired: "lower",
    },
    "MPTcpExt:RcvWndShared": {
      readableName: "MPTCP Receive Window Shared",
      description: "MPTCP receive window space shared across multiple subflows.",
      desired: "higher",
    },
    "MPTcpExt:MPFailTx": {
      readableName: "MPTCP Fail Transmit",
      description: "MPTCP MP_FAIL options transmitted to signal subflow failure.",
      desired: "lower",
    },
    "MPTcpExt:RmAddrTxDrop": {
      readableName: "MPTCP Remove Address Transmit Drop",
      description: "MPTCP REMOVE_ADDR options dropped during transmission.",
      desired: "lower",
    },
    "MPTcpExt:EchoAddTxDrop": {
      readableName: "MPTCP Echo Add Transmit Drop",
      description: "MPTCP ECHO ADD_ADDR options dropped during transmission.",
      desired: "lower",
    },
    "MPTcpExt:MPJoinPortSynAckRx": {
      readableName: "MPTCP Join Port SYN-ACK Received",
      description: "MPTCP MP_JOIN SYN-ACK packets received with port information.",
      desired: "lower",
    },
    "MPTcpExt:AddAddrTx": {
      readableName: "MPTCP Add Address Transmit",
      description: "MPTCP ADD_ADDR options transmitted to advertise additional addresses.",
      desired: "depends",
    },
    "TcpExt:TCPAOKeyNotFound": {
      readableName: "TCP AO Key Not Found",
      description: "TCP Authentication Option packets rejected due to missing authentication keys.",
      desired: "lower",
    },
    "TcpExt:TCPAORequired": {
      readableName: "TCP AO Required",
      description: "TCP connections requiring Authentication Option that was not provided.",
      desired: "lower",
    },
    "MPTcpExt:RmAddrDrop": {
      readableName: "MPTCP Remove Address Drop",
      description: "MPTCP REMOVE_ADDR options dropped due to processing errors.",
      desired: "lower",
    },
    "MPTcpExt:MPCapableSYNTX": {
      readableName: "MPTCP Capable SYN Transmit",
      description: "MPTCP-capable SYN packets transmitted to initiate multipath connections.",
      desired: "depends",
    },
    "MPTcpExt:MPCapableSYNACKRX": {
      readableName: "MPTCP Capable SYN-ACK Received",
      description: "MPTCP-capable SYN-ACK packets received confirming multipath capability.",
      desired: "depends",
    },
    "TcpExt:TCPAOBad": {
      readableName: "TCP AO Bad",
      description: "TCP Authentication Option packets with invalid authentication signatures.",
      desired: "lower",
    },
    "MPTcpExt:AddAddrTxDrop": {
      readableName: "MPTCP Add Address Transmit Drop",
      description: "MPTCP ADD_ADDR options dropped during transmission due to errors.",
      desired: "lower",
    },
    "MPTcpExt:MPFallbackTokenInit": {
      readableName: "MPTCP Fallback Token Init",
      description: "MPTCP connections falling back to regular TCP during token initialization.",
      desired: "lower",
    },
    "MPTcpExt:DataCsumErr": {
      readableName: "MPTCP Data Checksum Error",
      description: "MPTCP data packets with checksum validation errors.",
      desired: "lower",
    },
    "MPTcpExt:RcvWndConflict": {
      readableName: "MPTCP Receive Window Conflict",
      description: "MPTCP receive window conflicts between subflows requiring resolution.",
      desired: "lower",
    },
    "MPTcpExt:MPFastcloseTx": {
      readableName: "MPTCP Fast Close Transmit",
      description: "MPTCP MP_FASTCLOSE options transmitted to rapidly close connections.",
      desired: "lower",
    },
    "MPTcpExt:MPJoinPortAckRx": {
      readableName: "MPTCP Join Port ACK Received",
      description: "MPTCP MP_JOIN ACK packets received with port information during subflow establishment.",
      desired: "lower",
    },
    "MPTcpExt:SubflowStale": {
      readableName: "MPTCP Subflow Stale",
      description: "MPTCP subflows marked as stale due to inactivity or failure.",
      desired: "lower",
    },
    "MPTcpExt:RcvPruned": {
      readableName: "MPTCP Receive Pruned",
      description: "MPTCP receive buffer pruning operations to free memory during high pressure.",
      desired: "lower",
    },
    "MPTcpExt:MPCurrEstab": {
      readableName: "MPTCP Current Established",
      description: "Current number of MPTCP connections in established state.",
      desired: "depends",
    },
    "MPTcpExt:MPPrioRx": {
      readableName: "MPTCP Priority Received",
      description: "MPTCP MP_PRIO options received to change subflow priority.",
      desired: "depends",
    },
    "MPTcpExt:EchoAddTx": {
      readableName: "MPTCP Echo Add Transmit",
      description: "MPTCP ECHO ADD_ADDR options transmitted in response to ADD_ADDR.",
      desired: "depends",
    },
    "MPTcpExt:DSSNoMatchTCP": {
      readableName: "MPTCP DSS No Match TCP",
      description: "MPTCP Data Sequence Signal options that do not match TCP sequence numbers.",
      desired: "lower",
    },
    "TcpExt:TCPAOGood": {
      readableName: "TCP AO Good",
      description: "TCP Authentication Option packets with valid authentication signatures.",
      desired: "higher",
    },
    "MPTcpExt:MPRstTx": {
      readableName: "MPTCP Reset Transmit",
      description: "MPTCP MP_RST options transmitted to reset connections.",
      desired: "lower",
    },
    "MPTcpExt:MPCapableEndpAttempt": {
      readableName: "MPTCP Capable Endpoint Attempt",
      description: "MPTCP-capable endpoint connection attempts.",
      desired: "depends",
    },
    "MPTcpExt:SndWndShared": {
      readableName: "MPTCP Send Window Shared",
      description: "MPTCP send window space shared across multiple subflows.",
      desired: "higher",
    },
    "TcpExt:TCPPLBRehash": {
      readableName: "TCP PLB Rehash",
      description: "TCP Packet Load Balancer hash table rehashing operations for connection distribution.",
      desired: "lower",
    },
    "MPTcpExt:MismatchPortSynRx": {
      readableName: "MPTCP Mismatch Port SYN Received",
      description: "MPTCP MP_JOIN SYN packets received with mismatched port information.",
      desired: "lower",
    },
    "MPTcpExt:MPFastcloseRx": {
      readableName: "MPTCP Fast Close Received",
      description: "MPTCP MP_FASTCLOSE options received to rapidly close connections.",
      desired: "lower",
    },
    "MPTcpExt:MPPrioTx": {
      readableName: "MPTCP Priority Transmit",
      description: "MPTCP MP_PRIO options transmitted to change subflow priority.",
      desired: "depends",
    },
    "MPTcpExt:MPJoinPortSynRx": {
      readableName: "MPTCP Join Port SYN Received",
      description: "MPTCP MP_JOIN SYN packets received with port information for subflow establishment.",
      desired: "lower",
    },
    "MPTcpExt:MismatchPortAckRx": {
      readableName: "MPTCP Mismatch Port ACK Received",
      description: "MPTCP MP_JOIN ACK packets received with mismatched port information.",
      desired: "lower",
    },
    "MPTcpExt:SubflowRecover": {
      readableName: "MPTCP Subflow Recover",
      description: "MPTCP subflows recovered from failure or stale state.",
      desired: "higher",
    },
    "MPTcpExt:MPCapableSYNTXDrop": {
      readableName: "MPTCP Capable SYN Transmit Drop",
      description: "MPTCP-capable SYN packets dropped during transmission.",
      desired: "lower",
    },
    "MPTcpExt:MPCapableSYNTXDisabled": {
      readableName: "MPTCP Capable SYN Transmit Disabled",
      description: "MPTCP-capable SYN transmission disabled due to configuration or policy.",
      desired: "lower",
    },
    "MPTcpExt:MPJoinSynTxBindErr": {
      readableName: "MPTCP Join SYN Transmit Bind Error",
      description: "MPTCP MP_JOIN SYN transmission failures due to socket binding errors.",
      desired: "lower",
    },
    "MPTcpExt:MPJoinSynTxCreatSkErr": {
      readableName: "MPTCP Join SYN Transmit Create Socket Error",
      description: "MPTCP MP_JOIN SYN transmission failures due to socket creation errors.",
      desired: "lower",
    },
    "MPTcpExt:Blackhole": {
      readableName: "MPTCP Blackhole",
      description: "MPTCP connections experiencing blackhole conditions where packets are silently dropped.",
      desired: "lower",
    },
    "TcpExt:PAWSOldAck": {
      readableName: "PAWS Old ACK",
      description: "TCP Protection Against Wrapped Sequence numbers rejecting old ACK packets.",
      desired: "higher",
    },
    "MPTcpExt:MPJoinSynTxConnectErr": {
      readableName: "MPTCP Join SYN Transmit Connect Error",
      description: "MPTCP MP_JOIN SYN transmission failures due to connection errors.",
      desired: "lower",
    },
    "MPTcpExt:MPJoinSynTx": {
      readableName: "MPTCP Join SYN Transmit",
      description: "MPTCP MP_JOIN SYN packets transmitted to establish subflows.",
      desired: "depends",
    },
  },
};
