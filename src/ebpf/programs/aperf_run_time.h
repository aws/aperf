/* SPDX-License-Identifier: GPL-2.0-only OR MIT */
#ifndef APERF_RUN_TIME_H
#define APERF_RUN_TIME_H

/* Per-CPU run time of this object's programs, which APerf reports as its own kernel overhead. */
struct {
	__uint(type, BPF_MAP_TYPE_PERCPU_ARRAY);
	__uint(max_entries, 1);
	__type(key, __u32);
	__type(value, __u64);
} APERF_RUN_NS SEC(".maps");

/* Add the time since a program run started at start_ns to APERF_RUN_NS, and return the time now. */
static __always_inline __u64 add_run_time(__u64 start_ns)
{
	__u32 key = 0;
	__u64 *run_ns = bpf_map_lookup_elem(&APERF_RUN_NS, &key);
	__u64 now = bpf_ktime_get_ns();

	if (run_ns)
		*run_ns += now - start_ns;
	return now;
}

#endif
