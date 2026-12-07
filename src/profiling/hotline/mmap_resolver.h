#pragma once

#include <stdbool.h>
#include <stdint.h>

#include "finode_map.h"

/// @brief Opaque handle to the Rust `MmapResolver<Finode>` (see
/// src/profiling/hotline/mmap_resolver_ffi.rs).
typedef struct hotline_mmaps hotline_mmaps_t;

hotline_mmaps_t *hotline_mmaps_new(void);
void hotline_mmaps_on_mmap(hotline_mmaps_t *mmaps, int32_t pid, uint64_t start, uint64_t len,
                           uint64_t pgoff, finode_t finode);
void hotline_mmaps_on_fork(hotline_mmaps_t *mmaps, int32_t pid, int32_t ppid);
void hotline_mmaps_on_exec(hotline_mmaps_t *mmaps, int32_t pid);
void hotline_mmaps_on_exit(hotline_mmaps_t *mmaps, int32_t pid, int32_t tid);
bool hotline_mmaps_resolve(const hotline_mmaps_t *mmaps, int32_t pid, uint64_t va, finode_t *finode,
                           uint64_t *offset);
