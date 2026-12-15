/* SPDX-License-Identifier: GPL-2.0-only OR MIT */
#include "kernel_types.h"
#include <bpf/bpf_helpers.h>
#include "irq_time.h"
#include "aperf_run_time.h"

char LICENSE[] SEC("license") = "Dual MIT/GPL";

/* Userspace loads one instance of this object per timed function, attaches either the fentry/fexit
 * or the kprobe/kretprobe pair to it, and picks the function at load time. */

/* Calls while a thread of this process is current are not timed, so that time already charged to
 * the process is not counted again. 0 times every call. */
const volatile __u32 exclude_tgid = 0;
/* Device and inode of the PID namespace exclude_tgid is in, or 0 for the initial namespace. */
const volatile __u64 pidns_dev = 0;
const volatile __u64 pidns_ino = 0;

// IRQ_TIME_ACC: per-CPU start timestamp and accumulated ns of the function
struct {
	__uint(type, BPF_MAP_TYPE_PERCPU_ARRAY);
	__uint(max_entries, 1);
	__type(key, __u32);
	__type(value, struct probe_acc);
} IRQ_TIME_ACC SEC(".maps");

// Returns true if current tgid matches exclude_tgid in PID namespace (usually aperf tgid).
static __always_inline bool excluded(void)
{
	struct bpf_pidns_info ns;

	if (!exclude_tgid)
		return 0;
	/* Kernels <5.7 lack bpf_get_ns_current_pid_tgid*/
	if (!pidns_ino)
		return bpf_get_current_pid_tgid() >> 32 == exclude_tgid;
	return !bpf_get_ns_current_pid_tgid(pidns_dev, pidns_ino, &ns, sizeof(ns)) &&
	       ns.tgid == exclude_tgid;
}

/* The function's time starts when the entry probe ends, and ends when the exit probe starts, so
 * neither counts the probes' own run time. Excluded calls count neither. */
static __always_inline void probe_enter(void)
{
	__u64 start_ns = bpf_ktime_get_ns();
	__u32 key = 0;
	struct probe_acc *acc = bpf_map_lookup_elem(&IRQ_TIME_ACC, &key);

	if (acc)
		acc->start_ns = excluded() ? 0 : add_run_time(start_ns);
}

static __always_inline void probe_exit(void)
{
	__u64 now = bpf_ktime_get_ns();
	__u32 key = 0;
	struct probe_acc *acc = bpf_map_lookup_elem(&IRQ_TIME_ACC, &key);

	if (acc && acc->start_ns) {
		acc->total_ns += now - acc->start_ns;
		acc->start_ns = 0;
		add_run_time(now);
	}
}

SEC("fentry")
int aperf_fentry(void *ctx)
{
	probe_enter();
	return 0;
}

SEC("fexit")
int aperf_fexit(void *ctx)
{
	probe_exit();
	return 0;
}

SEC("kprobe")
int aperf_kprobe(void *ctx)
{
	probe_enter();
	return 0;
}

SEC("kretprobe")
int aperf_kretprobe(void *ctx)
{
	probe_exit();
	return 0;
}
