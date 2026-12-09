#pragma once

#include <stdint.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <sys/syscall.h>
#include <sys/types.h>

// Referenced from ARM Neoverse V2 Core TRM, Section 22
// and ARM SPE Performance Analysis Methodology White Paper, Section 2
#define PERF_ARM_SPE_RAW_CONFIG 0x10001  // enable load collection, branch collection
#define PERF_FORMAT_SPE 0x10

#define AUX_WATERMARK 64  // watermark notification for PERF_SAMPLE_AUX record generation

/// @brief populated from the first page of the buffers. Provides information on
/// how to convert between SPE time scale and perf time scale.
struct perf_tsc_conversion {
  uint16_t time_shift;
  uint32_t time_mult;
  uint64_t time_zero;
  uint64_t time_cycles;
  uint64_t time_mask;

  int cap_user_time_zero;
  int cap_user_time_short;
};

/// @brief CPU specific information
typedef struct cpu_session {
  uint32_t cpu;
  struct perf_tsc_conversion conv;  // ideally same across CPUs, but each core
                                    // emits it's own configuration
  uint64_t hardware_fd, software_fd;
  volatile struct perf_event_mmap_page *meta_page;
  void *perf_software_buffer;
  void *perf_aux_buffer;
  // buffer size - 1 (perf requires buffer sizes to be powers of two)
  uint64_t record_buffer_mask, aux_buffer_mask;

  pid_t active_pid;

  // how far each buffer has been read: SPE samples in the aux buffer, kernel records in the record
  // buffer
  uint64_t spe_sample_tail, kernel_record_tail;

  // record buffer head as of this wakeup's scan; kernel records written after it wait for the next
  // wakeup
  uint64_t kernel_record_head;

  // timestamp of the CPU's next pending SPE sample, or UINT64_MAX if none
  uint64_t next_sample_ts;

  // buffer used to join a kernel record that crosses the record buffer's end. At most one record
  // crosses the end per wakeup, so the buffer only needs to hold one record.
  char *wrapped_kernel_record;
} cpu_session_t;

void hotline(int argc, char *argv[]);
void process_up_to_ts(uint64_t target_ts);
uint64_t tsc_to_perf_time(uint64_t cyc, cpu_session_t *session);