/* SPDX-License-Identifier: GPL-2.0-only OR MIT */
#ifndef APERF_IRQ_TIME_H
#define APERF_IRQ_TIME_H

/* Per-CPU accumulator for the one function an instance of the program times. Timed functions run
 * with IRQs off, so a single start slot per CPU cannot be overwritten by a nested call. */
struct probe_acc {
	__u64 start_ns;
	__u64 total_ns;
};

_Static_assert(sizeof(struct probe_acc) == 16, "probe_acc layout");

#endif
