export const CPU_UTILIZATION_OPTIMIZATION = `
### CPU utilization investigations
#### Higher-than-expected CPU utilization
To find out which part of the code is consuming more CPU time, you can perform [on-cpu profiling](https://aws.github.io/graviton/perfrunbook/debug_code_perf.html#on-cpu-profiling), which produces flamegraphs that indicate the CPU utilization of every stack trace. The profiling data is available in APerf if you used the \`--profile\` option during recording. To make sure the flamegraphs are correctly collected:
* Kernel addresses are only visible when \`kernel.kptr_restrict\` is 0 (in Sysctl Config). If it is not, set it with \`sudo sysctl -w kernel.kptr_restrict=0\` and record again.
* For native code, verify that it is built with \`-g -fno-omit-frame-pointer\`.
* For Java code, we recommend installing [async-profiler](https://github.com/async-profiler/async-profiler) and profiling through APerf's \`--profile-java\` option, which provides richer data; otherwise, ensure that the JVM is run with \`-XX:+PreserveFramePointer -agentpath:/usr/lib64/libperf-jvmti.so\`.
* For Node.js code, verify that it is started with \`--perf-basic-prof\`.
#### Lower-than-expected CPU utilization
Threads being blocked due to lock contention, I/O bottlenecks, or OS scheduler issues can cause low CPU utilization. To find call stacks that are putting threads to sleep via the OS, you can perform off-cpu profiling. The profiling data is available in APerf as the \`off_cpu\` profiler of Perf Profiling if you used the \`--profile --profile-off-cpu\` options during recording. Its counts are microseconds spent blocked. To make sure the flamegraphs are correctly collected:
* Off-CPU profiling loads an eBPF program, which needs a kernel with BTF (\`/sys/kernel/btf/vmlinux\`) and root, or the \`CAP_BPF\` and \`CAP_PERFMON\` capabilities.
* The stacks need the same \`kernel.kptr_restrict\`, frame pointer, and JVM or Node.js settings as on-cpu profiling above.
`;

export const IOWAIT_TIME_OPTIMIZATION = `
### Optimizations for high iowait time
High iowait time on idle CPUs usually indicates a bottleneck in disk operations. To confirm it, check each device in Disk Stats, where every value is the change over one collection interval:
* **Time with I/O In Progress** (\`time_in_progress\`) close to the interval (1000 ms at the default 1 s interval) means the device always had I/O outstanding. NVMe and EBS devices serve many requests in parallel, so this alone does not mean the device is saturated.
* **Weighted Time In Progress** (\`weighted_time_in_progress\`) divided by the interval is the average number of requests queued or in flight. A queue that grows while throughput stays flat means requests are waiting.
* **Time Spent Reading** (\`time_reading\`) divided by **Read Operations** (\`reads\`) is the average read latency, and **Time Spent Writing** (\`time_writing\`) divided by **Write Operations** (\`writes\`) the average write latency. Latency that rises with load points to a device limit.
* **Read Operations** plus **Write Operations** is the IOPS, and **Sectors Read** (\`sectors_read\`) plus **Sectors Written** (\`sectors_written\`) times 512 bytes is the throughput. Values that stay flat at the volume's provisioned IOPS or throughput, or at the instance's [EBS bandwidth and IOPS limits](https://docs.aws.amazon.com/AWSEC2/latest/UserGuide/ebs-optimized.html), mean the limit is reached.

To deep dive further and find which code waits for I/O, record with \`--profile --profile-off-cpu\` and look in the off_cpu profiler of Perf Profiling for stacks under io_schedule, where tasks sleep while their time counts as iowait. Unlike iowait, these waits show up even when the CPUs are busy.

If the host uses EBS, provision volumes with more IOPs ([optimization guide](https://docs.aws.amazon.com/AWSEC2/latest/UserGuide/ebs-optimized.html)), or consider migrating to instance types with local storage (e.g. the "d" variants, such as m9gd).
`;

export const NETWORK_USAGE_INVESTIGATION = `
### Investigate network usage
If the network throughput is not as expected, below are some steps to investigate:
* The aggregate TCP/IP counters are in the TCP/IP Stats data. APerf does not record per-connection state, so to find a single dominating connection, which can saturate one core and bottleneck the rest of the system, run \`watch netstat -t\` on the host.
* For EC2 instances, check in the ENA Stats data whether any ENA allowance is being exceeded:
    * \`bw_in_allowance_exceeded\`
    * \`bw_out_allowance_exceeded\`
    * \`conntrack_allowance_exceeded\`
    * \`linklocal_allowance_exceeded\`
    * \`pps_allowance_exceeded\`

    If an ENA allowance is being exceeded, provision a larger instance to get more bandwidth if possible. I/O bottlenecks tend to mask any CPU performance gains.
`;

export const MEMORY_USAGE_INVESTIGATION = `
### Investigate memory usage
If the memory usage is not as expected, it is useful to examine the memory allocation profiles.

Currently, APerf only supports memory allocation profiling for Java applications (enabled through \`--profile-java\`).
`;

export const INSTRUCTION_FOOTPRINT_OPTIMIZATION = `
### Optimizations for large instruction footprint
* For C/C++ applications, use the compiler options \`-flto\` and \`-Os\`, or look into [GCC Feedback Directed Optimization](https://gcc.gnu.org/wiki/AutoFDO/Tutorial) or [LLVM Feedback Directed Optimization](https://aaupov.github.io/blog/2023/07/09/pgo).
* For Java applications, JVM flags can reduce the instruction footprint caused by the JIT compiler:
    1. Start with \`-XX:-TieredCompilation -XX:ReservedCodeCacheSize=64M -XX:InitialCodeCacheSize=64M\` and then tune the sizes. Messages like \`code cache full\` indicate that the cache size needs to be increased.
    1. Then experiment with \`-XX:+TieredCompilation\` (the JVM default) for faster startup and better optimized code.
`;

export const DATA_FOOTPRINT_OPTIMIZATION = `
### Optimizations for a large data footprint
Common ways to reduce the data footprint improve the temporal and spatial locality of the code, for example (where they apply):
* reuse the same data as much as possible;
* store related data in contiguous memory (e.g. using an array list instead of a linked list);
* access memory sequentially (e.g. iterating through 2-D arrays row by row);
* break large loops into smaller ones.

You can also use APerf's hotline feature (only works for native code and on metal Graviton instances) to detect hotspots in code and then insert prefetch instructions.
`;

export const TLB_MISS_OPTIMIZATION = `
### Optimizations for high TLB misses
Since the TLB caches virtual-to-physical address translations, reducing its miss rate can improve performance. The Memory Settings data reports how huge pages are configured on the recorded host, so start there before changing anything:
* Enable Transparent Huge Pages (THP) by running
    \`\`\`shell
    echo always > /sys/kernel/mm/transparent_hugepage/enabled
    \`\`\`
    to enable THP for all processes, or
    \`\`\`shell
    echo madvise > /sys/kernel/mm/transparent_hugepage/enabled
    \`\`\`
    to enable THP for applications that opt in by calling \`madvise(MADV_HUGEPAGE)\`.
* On Linux kernels 6.8 and newer, multi-size THP uses [folios](https://lwn.net/Articles/937239/) to create 16kB and 64kB huge pages in addition to the 2MB ones, allowing the Linux kernel to use huge pages in more places. On arm64, 64kB pages reduce TLB misses only from kernel 6.9 on, since that release maps them with contiguous page table entries. The per-size settings are at
    * \`/sys/kernel/mm/transparent_hugepage/hugepages-16kB/enabled\`
    * \`/sys/kernel/mm/transparent_hugepage/hugepages-64kB/enabled\`
    * \`/sys/kernel/mm/transparent_hugepage/hugepages-2048kB/enabled\`

    Each of them can be set to \`always\`, \`madvise\` or \`never\`, or to \`inherit\` to follow the top-level THP setting.
* If your application can use HugeTLB pages (e.g. through \`mmap\` with \`MAP_HUGETLB\`), try reserving the huge pages directly via the OS, by either:
    * running \`sysctl -w vm.nr_hugepages=X\` (run time),
    * or adding \`hugepagesz=2M hugepages=512\` to \`GRUB_CMDLINE_LINUX\` in \`/etc/default/grub\`, regenerating the GRUB config and rebooting (boot time).
* For Java applications, consider adding the following JVM flags:
    * \`-XX:+UseTransparentHugePages\` if THP is set to \`madvise\` or \`always\`
    * \`-XX:+UseLargePages\` if you have reserved huge pages through the methods above.
`;

export const LOW_IPC_INVESTIGATION = `
### Investigating low IPC
If IPC on a system is lower than on another system running the same application, try to identify whether the bottleneck comes from the frontend or backend by checking the \`stall-frontend-pkc\` and \`stall-backend-pkc\` metrics.
`;

export const CPU_FRONTEND_STALLS_INVESTIGATION = `
### Investigating CPU frontend stalls
Frontend stalls are commonly due to inefficient instruction fetching, caused by either branch mispredictions or memory accesses (to fetch instructions or translate their addresses). Check the metrics below to further investigate the root cause:
* \`branch-mpki\`
* \`inst-l1-mpki\`
* \`inst-tlb-mpki\`
* \`inst-tlb-tw-pki\`
* \`code-sparsity\`
Consider using [BOLT](https://github.com/llvm/llvm-project/tree/main/bolt) to improve code layout of your binaries.
`;

export const CPU_BACKEND_STALLS_INVESTIGATION = `
### Investigating CPU backend stalls
Backend stalls are commonly due to slow instruction execution, usually caused by memory accesses to fetch data or translate its addresses. Check the metrics below to further investigate the root cause:
* \`data-l1-mpki\`
* \`l2-mpki\`
* \`l3-mpki\`
* \`data-tlb-mpki\`
* \`data-tlb-tw-pki\`
`;

export const LSE_OPTIMIZATION = `
### Enable Large-System Extensions (LSE)
For faster atomic operations, the compiler needs to generate LSE instructions instead of load/store exclusives (if the processor supports it). With GCC, use one of these flags:
* \`-march=armv8.2-a\` (or a \`-mcpu\` value for the target processor) if the binary only runs on processors with LSE, such as Graviton2 and newer. The atomic operations are then emitted as inline LSE instructions. See the [GCC AArch64 options](https://gcc.gnu.org/onlinedocs/gcc/AArch64-Options.html#index-march) for all \`-march\` values.
* \`-moutline-atomics\` if the binary must also run on processors without LSE. The atomic operations become calls to out-of-line helpers, which use the LSE instructions at run time if they are available. GCC 10 and later enable it by default when building for Armv8.0; older compilers, such as GCC 9 on Ubuntu 20.04, need the flag.

For a natively built Rust binary that only runs on Arm processors with LSE, use \`export RUSTFLAGS="-Ctarget-feature=+lse"\`.
`;

export const EC2_NETWORK_BANDWIDTH_ALLOWANCE_RECOMMENDATIONS = `
### Working with EC2 network bandwidth allowances
Every EC2 instance has a maximum bandwidth, which applies to both inbound and outbound traffic. The bandwidth allowance largely depends on the instance type and size.
If a \`bw_*_allowance_exceeded\` metric is consistently above zero, consider scaling up the instance, or, if the instance is behind a load balancer, adding more instances to distribute the load.
See [EC2 instance network bandwidth](https://docs.aws.amazon.com/AWSEC2/latest/UserGuide/ec2-instance-network-bandwidth.html) to learn more.
`;

export const EC2_NETWORK_PPS_ALLOWANCE_RECOMMENDATIONS = `
### Working with EC2 network PPS allowances
The packets-per-second (PPS) allowance is separate from the bandwidth allowances.
If the \`pps_allowance_exceeded\` metric is the only one breaching, while the \`bw_*_allowance_exceeded\` metrics stay zero,
this indicates that the traffic is dominated by small packets, possibly IP fragments.
Refer to this [guide](https://docs.aws.amazon.com/AWSEC2/latest/UserGuide/ena-nitro-perf.html#ena-nitro-perf-maximize) for tuning PPS performance.
Otherwise, also consider vertical or horizontal scaling.
`;

export const EC2_NETWORK_TRACKED_CONNECTIONS_ALLOWANCE_RECOMMENDATIONS = `
### Working with EC2 network connection tracking allowances
A security group tracks every connection, except TCP and UDP flows for which both the inbound and outbound rules allow all addresses (0.0.0.0/0 or ::/0) and the rule for the response traffic allows all ports. Connections made through certain external components ([full list](https://docs.aws.amazon.com/AWSEC2/latest/UserGuide/security-group-connection-tracking.html#automatic-tracking)) are tracked regardless.
To optimize network performance under tracked connections, consider the following configurations, if they apply:
* Use network [ACLs](https://docs.aws.amazon.com/vpc/latest/userguide/vpc-network-acls.html), which are stateless, to control access, and open the security group rules to all addresses in both directions, so that the connections in scope are untracked.
* If you have to use security groups to control access, configure the shortest idle connection tracking timeout possible, so that entries for idle connections are freed quickly.
* For long-lived connections, configure TCP keep alives to be sent at intervals of less than 5 minutes to ensure connections stay open and maintain their tracked state, to avoid overhead of connection re-establishment.

For more details, check the [official guide](https://docs.aws.amazon.com/AWSEC2/latest/UserGuide/security-group-connection-tracking.html) for EC2 security group connection tracking.
`;

export const EC2_NETWORK_LINK_LOCAL_ALLOWANCE_RECOMMENDATIONS = `
### Working with EC2 network link-local allowances
The link-local allowance is the same for all instance types. Therefore, for any non-zero values in the \`linklocal_allowance_exceeded\` metric, find which link-local service the traffic goes to, with tools such as \`tcpdump\` or \`iftop\`, and reduce that traffic.
The link-local address ranges are well-known, non-routable IP addresses, used by Amazon EC2 to provide services that are accessible only from an EC2 instance:
* IPv4: 169.254.0.0/16 (169.254.0.0 to 169.254.255.255)
* IPv6: fe80::/10

Common link-local services and their fixed IPs are:
* [Instance Metadata Service (IMDS)](https://docs.aws.amazon.com/AWSEC2/latest/UserGuide/instancedata-data-retrieval.html): \`169.254.169.254\`/\`fd00:ec2::254\`
* [Amazon Route 53 Resolver](https://docs.aws.amazon.com/vpc/latest/userguide/AmazonDNS-concepts.html): \`169.254.169.253\`/\`fd00:ec2::253\`/the base of the primary private IPv4 CIDR range provisioned to your VPC plus two
* [Amazon Time Sync Service](https://docs.aws.amazon.com/AWSEC2/latest/UserGuide/set-time.html): \`169.254.169.123\`/\`fd00:ec2::123\`
`;

export const MEMORY_COMPACTION_INVESTIGATION = `
### Investigate failing memory compaction
Compaction migrates in-use pages out of the way to build a physically contiguous block. Either the background \`kcompactd\` thread does it, which costs the workload nothing, or the thread that needs the memory does it itself and stays paused for the whole attempt. \`compact_stall\` in the Virtual Memory Stats data counts only the second kind. Transparent Huge Pages are the most common requester, but device and network drivers need contiguous memory too.

**Find out why it is failing**
Migrating pages needs somewhere to move them to, so compaction fails when there is no usable free memory:
* If \`MemAvailable\` in the Memory Usage data is low, there is nowhere to migrate pages to. Relieve the memory pressure; no compaction setting will help.
* Otherwise the free memory is pinned by kernel allocations, which cannot be migrated. Check the PageType and PageBlocks metrics in the Memory Allocation data for a large Unmovable share, which only freeing that kernel memory or a reboot resets.

**Find out which thread is paying for it**
For Transparent Huge Pages (compare \`thp_fault_alloc\` and \`thp_fault_fallback\` in the Virtual Memory Stats data), the \`transparent_hugepage/defrag\` setting in the Memory Settings data decides which of the two does the work:
* \`always\` compacts in the faulting thread, which is what produces these stalls.
* \`defer\` wakes \`kcompactd\` instead and falls back to regular pages for now, so the block is still built but off the application's critical path.
* \`never\` skips compaction altogether.

This setting only covers huge pages. A driver asking for a contiguous buffer compacts in its own thread regardless, so if the stalls are not coming from huge pages, changing it will not help.

**Related settings**
* \`vm.compaction_proactiveness\` in the Sysctl Config data - how aggressively \`kcompactd\` compacts in the background, before an application ever asks.
* \`vm.extfrag_threshold\` in the Sysctl Config data - how fragmented a zone must be before the kernel prefers compaction over reclaim.
* On kernels 6.8 and newer, the per-size \`transparent_hugepage/hugepages-*kB/enabled\` settings in the Memory Settings data ask for less contiguous memory each, so they succeed far more often than the largest size.
* A reserved HugeTLB pool, shown as \`hugepages/hugepages-*kB/nr_hugepages\` in the Memory Settings data, sets memory aside while it is still unfragmented so no search is needed later.
`;

export const PAGE_TABLE_OVERHEAD_INVESTIGATION = `
### Reduce page table memory
Every process needs its own page table entries for the memory it maps, so the cost is the number of processes multiplied by the size each one maps. With 4kB pages, a 64GB mapping costs about 128MB of entries per process, which is why hundreds of processes sharing one large region can spend as much memory on the entries as the region itself. Huge pages make each entry cover 2MB instead of 4kB.

**Back the mapped memory with huge pages**
\`ShmemHugePages\` and \`HugePages_Total\` in the Memory Usage data show whether either mechanism is in use. Both being zero means every entry maps a page of the system's default size (e.g. 4kB).
* If the application can request huge pages itself, that is the most direct route. For PostgreSQL, set \`huge_pages=on\` and reserve a pool large enough for \`shared_buffers\` through \`vm.nr_hugepages\`, which the Memory Settings data reports as \`hugepages/hugepages-*kB/nr_hugepages\`.
* Otherwise allow transparent huge pages for shared memory. A shared anonymous mapping is shmem internally, so it follows \`transparent_hugepage/shmem_enabled\` in the Memory Settings data and not \`transparent_hugepage/enabled\`. If that setting reads \`never\`, \`within_size\` is the usual choice, since it only uses a huge page where one fits entirely inside the mapping: \`echo within_size > /sys/kernel/mm/transparent_hugepage/shmem_enabled\`.

**Or reduce the number of processes**
The entries are paid per process, so fewer processes mapping the region saves proportionally. For a database this usually means a connection pooler.
`;

export const DIRTY_WRITEBACK_INVESTIGATION = `
### Investigate dirty page writeback
The kernel holds data written by an application in the page cache as dirty pages until it flushes them to disk. How much the kernel buffers, and how eagerly it flushes, decides how much time the application spends waiting on the disk.
If a performance regression is suspected to be related to dirty page writeback, check whether any of the settings below differ between the runs.

**Related settings**
The current value of each setting below is in the Sysctl Config data. To change one, run for example
\`\`\`shell
sysctl -w vm.dirty_bytes=1073741824
\`\`\`
and persist it under \`/etc/sysctl.d/\`.
* \`vm.dirty_bytes\` or \`vm.dirty_ratio\` - the limit at which a writing process is made to stop and flush data itself. Only one of them can be set to non-zero.
* \`vm.dirty_background_bytes\` or \`vm.dirty_background_ratio\` - the point where the kernel starts flushing in the background, without blocking the application.
* \`vm.dirty_writeback_centisecs\` - how often the kernel flusher threads wake up.
* \`vm.dirty_expire_centisecs\` - how old dirty data has to be before it is written out.

\`CONFIG_BLK_WBT\` and \`CONFIG_BLK_WBT_MQ\` are the two related kernel configs, in the Kernel Config data. They let the block layer hold back background writeback so that it does not delay the application's own I/O.
`;

export const PERF_MULTIPLEXING_OVERHEAD_RECOMMENDATIONS = `
### Reduce the overhead of PMU multiplexing
When there are more PMU events to count than hardware counters on a core, the kernel time-shares the counters by rotating the events in and out every \`perf_event_mux_interval_ms\`. Each rotation costs CPU time on every core being collected:
* On kernels older than v6.2, as high as 0.5% per CPU on metal instances and 1.2% per CPU on virtualized instances.
* On v6.2 and newer kernels, about 0.005% per CPU on metal instances, but still around 0.6% per CPU on virtualized instances, since the cost is dominated by traps to the hypervisor.

**Increase the rotation interval**
The interval in use during the recording is shown as \`Perf Event Mux Interval\` on the Report Home page, and defaults to 1000/HZ ms, depending on the kernel's \`CONFIG_HZ\` (e.g. 4ms at HZ=250, 10ms at HZ=100). Raising it to 100ms before recording cuts the rotation cost by 10x or more, which matters most on virtualized instances:
\`\`\`shell
echo 100 | sudo tee /sys/bus/event_source/devices/*/perf_event_mux_interval_ms
\`\`\`
The setting is not persisted, so it resets to the default after a reboot. Fewer rotations also mean fewer collection windows per event, so record for at least 600 seconds (\`aperf record -p 600\`) to keep the counter values accurate.
`;

export const APERF_KERNEL_TIME_INVESTIGATION = `
### Investigate APerf's kernel time
These series show the kernel's work on APerf's behalf while no APerf thread is running, in addition to the system calls of APerf and its subprocesses:
* \`perf_mux_hrtimer_handler\` - PMU multiplexing, which rotates the counters every \`perf_event_mux_interval_ms\`.
* \`perf_swevent_hrtimer\` - taking each cpu-clock profile sample.
* \`__perf_event_read\` - reading PMU counters on the CPU that counts them, for example when another CPU asks for the value.
* \`arm_spe_pmu_irq_handler\` - handling Arm SPE buffer interrupts.
* \`aperf_bpf_<program>\`, such as \`aperf_bpf_irq_time\` and \`aperf_bpf_off_cpu\` - the run time of each of APerf's own eBPF programs, which they measure themselves.

The kernel functions are timed with eBPF entry/exit probes, which leave out calls made while an APerf thread is running, since that time is already part of the APerf process CPU time. They also include work for other tools' perf events on the system. \`aperf_bpf_irq_time\`, the probes' own run time, leaves out their runs at those calls too. \`aperf_bpf_off_cpu\` includes off-CPU profiling's runs at APerf's own context switches, part of which is also in the APerf process CPU time.
`;

export const PAGE_SIZE_INVESTIGATION = `
### Investigate a page size difference
The page size is fixed when the kernel is built, so two runs with different page sizes are running different kernels even if the version looks the same. x86 kernels always use 4KB pages. Arm64 kernels can be built with 4KB, 16KB or 64KB pages, and some distributions ship a 64KB-page kernel by default or as an alternative package.

**Check the page size**
\`\`\`shell
getconf PAGESIZE
\`\`\`

**What changes with a larger page size**
* Memory footprint - memory is allocated in whole pages, so small or sparse allocations, the page cache and per-thread stacks can take noticeably more memory. Some applications use several times more resident memory on a 64KB-page kernel.
* TLB reach - each TLB entry covers more memory, so workloads with large working sets can see fewer TLB misses and page faults.
* Huge pages - the transparent huge page size grows with the base page size (2MB with 4KB pages, 512MB with 64KB pages), which changes how often huge pages can be used.

**What to do**
* When comparing runs, use kernels with the same page size, so the comparison measures the application and the instance rather than the kernel build.
* If memory usage is higher than expected on a 64KB-page kernel, try a 4KB-page kernel for that workload.
* If the workload has a large working set and suffers from TLB misses, a 64KB-page kernel may help. Measure both before choosing.
`;
