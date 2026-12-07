#pragma once

#include <stdint.h>

#include "finode_map.h"
#include "mmap_resolver.h"

#define CPU_FREQ_GRV2 2500000000  // 2.5 GHz
#define CPU_PART_ID_GRV2 0xd0c

#define CPU_FREQ_GRV3 2600000000  // 2.6 GHz
#define CPU_PART_ID_GRV3 0xd40

#define CPU_FREQ_GRV4 2800000000  // 2.8 GHz
#define CPU_PART_ID_GRV4 0xd4f

#define CPU_FREQ_GRV5 3300000000  // 3.3 GHz
#define CPU_PART_ID_GRV5 0xd84

#define SECOND_TO_PS 1000000000000

/// @brief Bins for grouping latencies by completion node
typedef struct completion_latency_limits {
  uint64_t l1_latency_cap_ps;
  uint64_t l2_latency_cap_ps;
  uint64_t l3_latency_cap_ps;
} completion_latency_limits_t;

/// @brief Global struct to access system configuration
typedef struct cpu_system_configuration {
  uint64_t cpu_part;
  uint64_t page_size;
  uint64_t frequency;
  uint64_t num_cpus;
  completion_latency_limits_t latency_limits;
  uint64_t perf_event_type;
  uint64_t cyc_to_ps_conv_factor;
} cpu_system_configuration_t;

void init_sys_info();
bool parse_maps_line(const char *line, uint64_t *start, uint64_t *end, uint64_t *offset,
                     finode_t *finode, char path[4096]);
void insert_initial_mappings(hotline_mmaps_t *mmaps);

/// @brief Exposed global system configuration for other modules to use
extern cpu_system_configuration_t cpu_system_config;
