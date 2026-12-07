#include "sys.h"

#include <ctype.h>
#include <dirent.h>
#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/types.h>
#include <unistd.h>

#include "log.h"

cpu_system_configuration_t cpu_system_config;

/// @brief Opens a file descriptor to cpuinfo
/// @return File Descriptor
FILE *open_cpu_info() {
  FILE *fp;
  fp = fopen("/proc/cpuinfo", "r");
  ASSERT(fp != NULL, "Error opening /proc/cpuinfo.");
  return fp;
}

/// @brief Uses the CPU file descriptor to read in the CPU part, so we can
/// assign latency bins
/// @return CPU part
uint64_t get_cpu_part() {
  FILE *fp = open_cpu_info();
  uint64_t part = 0;

  char line[256];
  while (fgets(line, sizeof(line), fp) != NULL) {
    if (sscanf(line, "CPU part\t: 0x%lx", &part) == 1) {
      break;
    }
  }

  fclose(fp);
  return part;
}

/// @brief Wrapper for page size to standardize everything
uint64_t get_page_size() {
  int page_sz = sysconf(_SC_PAGE_SIZE);
  ASSERT(page_sz != -1, "Failed to get page size.");
  return (uint64_t)page_sz;
}

/// @brief Gets the frequency of the machine in Hz using dmidecode
/// @return CPU Frequency in Hz
uint64_t get_frequency() {
  switch (get_cpu_part()) {
    case CPU_PART_ID_GRV2:
      return CPU_FREQ_GRV2;
    case CPU_PART_ID_GRV3:
      return CPU_FREQ_GRV3;
    case CPU_PART_ID_GRV4:
      return CPU_FREQ_GRV4;
    case CPU_PART_ID_GRV5:
      return CPU_FREQ_GRV5;
    default:
      ASSERT(false, "Unkown part ID");
  }
}

/// @brief Wrapper to get num CPUs
uint64_t get_num_cpus() {
  int part = sysconf(_SC_NPROCESSORS_ONLN);
  ASSERT(part != -1, "Failed to get num CPUs.");
  return (uint64_t)part;
}

/// @brief Read the part number to bin latencies, which are later used for
///        histogramming data. Time granularity is picosecond so we preserve
///        the decimal in the ns, but don't cause unecessary floating point ops
///        or lose precision for larger amounts of samples. Picoseconds are also
///        well under the limit and won't saturate the counters for our use cases.
/// @param limits Bin to populate
void get_latency_bins(completion_latency_limits_t *limits) {
  uint64_t part = get_cpu_part();

  // These latencies were gathered from lat_mem_rd
  switch (part) {
    case CPU_PART_ID_GRV2:
      limits->l1_latency_cap_ps = 1800;   // 1.8 ns
      limits->l2_latency_cap_ps = 5700;   // 5.7 ns
      limits->l3_latency_cap_ps = 34000;  // 34 ns
      break;
    case CPU_PART_ID_GRV3:
      limits->l1_latency_cap_ps = 1800;   // 1.8 ns
      limits->l2_latency_cap_ps = 5700;   // 5.7 ns
      limits->l3_latency_cap_ps = 34000;  // 34 ns
      break;
    case CPU_PART_ID_GRV4:
      limits->l1_latency_cap_ps = 1500;   // 1.5 ns
      limits->l2_latency_cap_ps = 5000;   // 5.0 ns
      limits->l3_latency_cap_ps = 31000;  // 31 ns
      break;
    case CPU_PART_ID_GRV5:
      limits->l1_latency_cap_ps = 1300;   // 1.3 ns
      limits->l2_latency_cap_ps = 4000;   // 4 ns
      limits->l3_latency_cap_ps = 31000;  // 31 ns
      break;
    default:
      ASSERT(0, "Unknown CPU part.");
      break;
  }
}

/// @brief Configures the perf_event_open type, which is dependent on CPU generation
/// @return Perf type
uint64_t get_perf_event_type() {
  FILE *f = fopen("/sys/bus/event_source/devices/arm_spe_0/type", "r");
  ASSERT(f != NULL, "Failed to open ARM SPE type file");

  char buffer[32];
  ASSERT(fgets(buffer, sizeof(buffer), f) != NULL, "Failed to read SPE type");

  fclose(f);

  errno = 0;
  uint64_t type = strtoull(buffer, NULL, 10);
  ASSERT(errno == 0, "Failed to convert SPE type to integer");

  return type;
}

/// @brief Initializes global CPU_SYSTEM_CONFIG struct
void init_sys_info() {
  cpu_system_config.cpu_part = get_cpu_part();
  cpu_system_config.frequency = get_frequency();
  cpu_system_config.page_size = get_page_size();
  cpu_system_config.num_cpus = get_num_cpus();

  get_latency_bins(&cpu_system_config.latency_limits);
  cpu_system_config.perf_event_type = get_perf_event_type();
  cpu_system_config.cyc_to_ps_conv_factor = SECOND_TO_PS / cpu_system_config.frequency;
}

/// @brief Parses a /proc/<pid>/maps line into the mapping's range, file offset, finode, and path.
/// The finode uses the mapped file's device and inode number, read from the line rather than by
/// looking up `path`.
/// @return Whether the line has a path or name (unnamed anonymous mappings have neither)
bool parse_maps_line(const char *line, uint64_t *start, uint64_t *end, uint64_t *offset,
                     finode_t *finode, char path[4096]) {
  int res = sscanf(line, "%lx-%lx %*s %lx %x:%x %lu %4095s", start, end, offset, &finode->maj,
                   &finode->min, &finode->ino, path);
  ASSERT(res >= 6, "Incorrectly read from /proc/.");
  finode->ino_generation = 0;  // /proc/<pid>/maps lines have no inode generation
  return res == 7;
}

/// @brief Perf does not emit MMAP2 records for already running processes.
/// We will read through /proc/.../maps and get the virtual address mappings.
void insert_initial_mappings(hotline_mmaps_t *mmaps) {
  DIR *proc_dir;
  struct dirent *pid_entry;

  proc_dir = opendir("/proc");
  ASSERT(proc_dir != NULL, "Unable to open /proc.");

  while ((pid_entry = readdir(proc_dir))) {
    if (!isdigit(pid_entry->d_name[0])) continue;

    char maps_path[256];
    int res = snprintf(maps_path, sizeof(maps_path), "/proc/%.230s/maps", pid_entry->d_name);
    ASSERT(res > 0, "snprintf failed.");

    FILE *maps = fopen(maps_path, "r");
    if (maps == NULL) continue;

    pid_t pid = (pid_t)atol(pid_entry->d_name);
    ASSERT(pid != 0, "0 PID detected in /proc");
    char line[4096];

    while (fgets(line, sizeof(line), maps)) {
      uint64_t start, end, offset;
      finode_t finode;
      char path[4096];
      if (!parse_maps_line(line, &start, &end, &offset, &finode, path)) continue;
      insert_finode_entry(finode, path);
      hotline_mmaps_on_mmap(mmaps, pid, start, end - start, offset, finode);
    }
    fclose(maps);
  }
}
