#include "hotline.h"

#include <fcntl.h>
#include <signal.h>
#include <stddef.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

#include "bmiss_map.h"
#include "config.h"
#include "finode_map.h"
#include "lat_map.h"
#include "log.h"
#include "mmap_resolver.h"
#include "perf_interface.h"
#include "sys.h"

cpu_session_t *sessions = NULL;
hotline_mmaps_t *mmaps = NULL;
bool terminate_flag = 0;

/// @brief syscall wrapper for invoking the perf event open syscall
/// @param hw_event event attribute struct
/// @param pid pid to profile, -1 if pid independent
/// @param cpu cpu to profile, -1 if cpu independent
/// @param group_fd fd to forward data to
/// @param flags additional configuration flags
/// @return result of the syscall
int perf_event_open(struct perf_event_attr *hw_event, pid_t pid, int cpu, int group_fd,
                    unsigned long flags) {
  int ret;
  ret = syscall(SYS_perf_event_open, hw_event, pid, cpu, group_fd, flags);
  return ret;
}

/// @brief Initializes the hardware perf event for the PMU
/// @param session Active CPU session
void init_perf_hardware_event(cpu_session_t *session) {
  int fd;
  struct perf_event_attr attr;
  memset(&attr, 0, sizeof(attr));
  attr.type = cpu_system_config.perf_event_type;
  attr.config = PERF_ARM_SPE_RAW_CONFIG;
  attr.size = sizeof(attr);
  attr.disabled = 1;
  attr.inherit = 1;
  attr.read_format = PERF_FORMAT_ID | PERF_FORMAT_SPE;
  attr.sample_type = PERF_SAMPLE_IP | PERF_SAMPLE_TID | PERF_SAMPLE_TIME | PERF_SAMPLE_CPU |
                     PERF_SAMPLE_DATA_SRC | PERF_SAMPLE_IDENTIFIER | PERF_SAMPLE_BRANCH_STACK;
  attr.sample_period = cpu_system_config.frequency / profile_configuration.hotline_frequency;
  attr.sample_id_all = 1;
  attr.context_switch = 1;
  attr.aux_watermark = AUX_WATERMARK;
  attr.exclude_guest = 1;
  attr.branch_sample_type = PERF_SAMPLE_BRANCH_ANY;

  // assign pid=-1 to profile for all processes, on this particular CPU
  fd = perf_event_open(&attr, -1, session->cpu, -1, PERF_FLAG_FD_CLOEXEC);
  ASSERT(fd != -1, "Failed to open perf hardware event.");

  session->hardware_fd = fd;
}

/// @brief Initializes the software perf event for the PMU, used for emitting
/// context switches/MMAP2/exits
/// @param session Active CPU session
void init_perf_software_event(cpu_session_t *session) {
  struct perf_event_attr attr;
  int fd;
  memset(&attr, 0, sizeof(attr));
  attr.type = PERF_TYPE_SOFTWARE;
  attr.size = sizeof(attr);
  attr.config = PERF_COUNT_SW_DUMMY;
  attr.sample_period = cpu_system_config.frequency / profile_configuration.hotline_frequency;
  attr.sample_type = PERF_SAMPLE_IP | PERF_SAMPLE_TID | PERF_SAMPLE_TIME | PERF_SAMPLE_CPU |
                     PERF_SAMPLE_IDENTIFIER;
  attr.read_format = PERF_FORMAT_ID | PERF_FORMAT_SPE;
  attr.disabled = 1;
  // attr.inherit = 1;
  attr.exclude_kernel = 1;
  attr.exclude_hv = 1;
  attr.mmap = 1;
  attr.comm = 1;
  // attr.task = 1;
  attr.sample_id_all = 1;
  attr.exclude_guest = 1;
  attr.mmap2 = 1;
  // attr.comm_exec = 1;
  attr.context_switch = 1;
  // attr.ksymbol = 1;
  // attr.bpf_event = 1;
  attr.watermark = 1;

  fd = perf_event_open(&attr, -1, session->cpu, -1, PERF_FLAG_FD_CLOEXEC);
  ASSERT(fd != -1, "Failed to open perf software event.");

  session->software_fd = fd;
}

/// @brief MMAPs record and aux buffers for the perf events
/// @param session Active CPU session
void mmap_perf_buffers(cpu_session_t *session) {
  perf_buffer_size_t buffer_sizes;
  get_perf_buffer_sizes(&buffer_sizes);

  struct perf_event_mmap_page *meta_page = (struct perf_event_mmap_page *)mmap(
      NULL, buffer_sizes.perf_record_buf_sz, PROT_READ | PROT_WRITE, MAP_SHARED,
      session->hardware_fd, 0);

  ASSERT(meta_page != MAP_FAILED, "Failed to mmap perf buffer.");

  meta_page->aux_offset = buffer_sizes.perf_aux_off;
  meta_page->aux_size = buffer_sizes.perf_aux_buf_sz;

  void *aux_buffer = mmap(NULL, buffer_sizes.perf_aux_buf_sz, PROT_READ | PROT_WRITE, MAP_SHARED,
                          session->hardware_fd, buffer_sizes.perf_aux_off);

  ASSERT(aux_buffer != MAP_FAILED, "Failed to mmap aux buffer.");

  session->meta_page = meta_page;
  session->perf_software_buffer = (char *)meta_page + cpu_system_config.page_size;
  session->perf_aux_buffer = aux_buffer;
}

/// @brief initializes the hardware and software perf events for a CPU session
void init_perf_events(cpu_session_t *session) {
  init_perf_hardware_event(session);
  init_perf_software_event(session);
  mmap_perf_buffers(session);

  int ret = fcntl(session->hardware_fd, F_SETFL, O_RDONLY | O_NONBLOCK);
  ASSERT(ret != -1, "Failed to set hardware event to non-blocking.");
  ret = ioctl(session->software_fd, PERF_EVENT_IOC_SET_OUTPUT, session->hardware_fd);
  ASSERT(ret != -1, "Failed to set software event output to hardware event.");
  ret = fcntl(session->software_fd, F_SETFL, O_RDONLY | O_NONBLOCK);
  ASSERT(ret != -1, "Failed to set software event to non-blocking.");
}

/// @brief Toggles the PMU to either enable, disable, or reset
/// @param session Active CPU session
/// @param toggle Flag to toggle to
void toggle_pmu(cpu_session_t *session, uint64_t toggle) {
  int ret;
  ret = ioctl(session->hardware_fd, toggle, 0);
  ret = ioctl(session->software_fd, toggle, 0);
  // we don't need to toggle the software_fd after this. This is because
  // hardware_fd is the leader of the group, and both are going to be scheduled
  // together, so if hardware_fd is disabled, software_fd is essentially
  // disabled (cannot be scheduled).
  ASSERT(ret != -1, "Failed to toggle hardware PMU");
}

/// @brief Configures the time conversions for the perf event so we can convert
/// from SPE to perf
/// @param session Active CPU session
void configure_session_conv(cpu_session_t *session) {
  session->conv.cap_user_time_short = 1;
  session->conv.cap_user_time_zero = 1;
  session->conv.time_cycles = session->meta_page->time_cycles;
  session->conv.time_mask = session->meta_page->time_mask;
  session->conv.time_mult = session->meta_page->time_mult;
  session->conv.time_shift = session->meta_page->time_shift;
  session->conv.time_zero = session->meta_page->time_zero;
}

/// @brief Initializes all the perf events for each CPU
void init_sessions() {
  sessions = calloc(cpu_system_config.num_cpus, sizeof(cpu_session_t));
  ASSERT(sessions != NULL, "Failed to malloc sessions.");
  for (uint64_t i = 0; i < cpu_system_config.num_cpus; i++) {
    sessions[i].cpu = i;
    // room for the largest possible kernel record (its size is a u16 in `perf_event_header`)
    sessions[i].wrapped_kernel_record = malloc(UINT16_MAX + 1);
    ASSERT(sessions[i].wrapped_kernel_record != NULL, "Failed to allocate wrapped_kernel_record.");
    init_perf_events(&sessions[i]);
    configure_session_conv(&sessions[i]);
  }
}

/// @brief Enables perf profiling across all CPUs
void enable_perf_profiling() {
  for (uint64_t i = 0; i < cpu_system_config.num_cpus; i++) {
    toggle_pmu(&sessions[i], PERF_EVENT_IOC_ENABLE);
  }
}

/// @brief Conversion function from SPE time scale to Perf time scale, so we can
/// directly compare SPE samples and kernel records.
/// referenced from linux perf: linux/tools/perf/util/tsc.c and
/// https://man7.org/linux/man-pages/man2/perf_event_open.2.html
/// @param cyc cycles in SPE time scale
/// @param session CPU session, which has meta_page and conversion info
/// @return perf time
uint64_t tsc_to_perf_time(uint64_t cyc, cpu_session_t *session) {
  uint64_t quot, rem;

  volatile struct perf_event_mmap_page *meta = session->meta_page;

  // skip the mask when `cyc < time_cycles`: the unsigned difference would wrap to a huge value,
  // and the plain conversion below is exact for those SPE samples
  if (meta->cap_user_time_short && cyc >= meta->time_cycles)
    cyc = meta->time_cycles + ((cyc - meta->time_cycles) & meta->time_mask);

  quot = cyc >> meta->time_shift;
  rem = cyc & (((uint64_t)1 << meta->time_shift) - 1);
  return meta->time_zero + quot * meta->time_mult + ((rem * meta->time_mult) >> meta->time_shift);
}

/// @brief Given a kernel record, gets the timestamp from it. Special care is
///       required for MMAP2 records. Returns `0` on no event found, and the
///       timestamp of the record.
uint64_t get_kernel_record_timestamp(struct perf_event_header *header) {
  switch (header->type) {
    case PERF_RECORD_AUX: {
      return ((aux_record_t *)header)->sid.time;
    }

    // We need to handle the PERF_RECORD_MMAP2 separately because of the `char
    // filename[];`. The sample sid struct is *after* the filename, so we use
    // full size of the record, offset it by the sample id, and extract the
    // timestamp.
    case PERF_RECORD_MMAP2: {
      mmap2_record_t *mmap2_rec = (mmap2_record_t *)header;
      size_t fixed_size = offsetof(mmap2_record_t, filename);
      size_t filename_len = header->size - fixed_size - sizeof(struct sample_id);
      sample_id_t *sid = (sample_id_t *)((char *)mmap2_rec + fixed_size + filename_len);
      return sid->time;
    }

    // Like PERF_RECORD_MMAP2, the sample sid struct is after the variable-length `char comm[];`.
    case PERF_RECORD_COMM: {
      comm_record_t *comm = (comm_record_t *)header;
      sample_id_t *sid = (sample_id_t *)((char *)comm + header->size - sizeof(sample_id_t));
      return sid->time;
    }

    case PERF_RECORD_SWITCH_CPU_WIDE: {
      return ((switch_cpu_wide_record_t *)header)->sid.time;
    }

    case PERF_RECORD_EXIT: {
      return ((process_exit_record_t *)header)->sid.time;
    }

    case PERF_RECORD_FORK: {
      return ((fork_record_t *)header)->sid.time;
    }

    default: {
      return 0;
    }
  }
}

static inline bool is_mmap_table_record(struct perf_event_header *header) {
  switch (header->type) {
    case PERF_RECORD_MMAP2:
    case PERF_RECORD_FORK:
    case PERF_RECORD_EXIT:
      return true;
    case PERF_RECORD_COMM:
      return header->misc & PERF_RECORD_MISC_COMM_EXEC;  // an exec, not a rename
    default:
      return false;
  }
}

/// @brief Returns the kernel record at `tail`, or NULL if it isn't complete by
/// `kernel_record_head` or is newer than `max_ts`.
static struct perf_event_header *next_kernel_record(cpu_session_t *session, uint64_t tail,
                                                    uint64_t max_ts) {
  if (tail + sizeof(struct perf_event_header) >= session->kernel_record_head) return NULL;

  // `data_size` is a power of two (perf requires it)
  uint64_t data_size = session->meta_page->data_size, offset = tail & (data_size - 1);
  struct perf_event_header *header =
      (struct perf_event_header *)((char *)session->perf_software_buffer + offset);

  if (tail + header->size > session->kernel_record_head) return NULL;
  if (offset + header->size > data_size) {
    // the record crosses the buffer's end, so join its two parts in `wrapped_kernel_record`. Its
    // header always fits before the end, since records are 8-byte multiples.
    uint64_t first = data_size - offset;
    memcpy(session->wrapped_kernel_record, header, first);
    memcpy(session->wrapped_kernel_record + first, session->perf_software_buffer,
           header->size - first);
    header = (struct perf_event_header *)session->wrapped_kernel_record;
  }
  if (get_kernel_record_timestamp(header) > max_ts) return NULL;
  return header;
}

/// @brief Processes a kernel record from the record buffer
/// @param session Active CPU session
/// @param header Perf header for the kernel record to process
static inline void process_kernel_record(struct perf_event_header *header,
                                         cpu_session_t *session) {
  switch (header->type) {
    case PERF_RECORD_MMAP2: {
      struct mmap2_record *mmap2_rec = (struct mmap2_record *)header;

      finode_t finode = {.maj = mmap2_rec->maj,
                         .min = mmap2_rec->min,
                         .ino = mmap2_rec->ino,
                         .ino_generation = 0};  // 0 to match finodes seeded from /proc/<pid>/maps
      insert_finode_entry(finode, mmap2_rec->filename);
      hotline_mmaps_on_mmap(mmaps, mmap2_rec->pid, mmap2_rec->addr, mmap2_rec->len,
                            mmap2_rec->pgoff, finode);
      break;
    }

    case PERF_RECORD_FORK: {
      fork_record_t *fork = (fork_record_t *)header;
      hotline_mmaps_on_fork(mmaps, fork->pid, fork->ppid);
      break;
    }

    case PERF_RECORD_COMM: {
      comm_record_t *comm = (comm_record_t *)header;
      if (comm->header.misc & PERF_RECORD_MISC_COMM_EXEC) hotline_mmaps_on_exec(mmaps, comm->pid);
      break;
    }

    case PERF_RECORD_EXIT: {
      process_exit_record_t *exit = (process_exit_record_t *)header;
      hotline_mmaps_on_exit(mmaps, exit->pid, exit->tid);
      break;
    }

    case PERF_RECORD_SWITCH_CPU_WIDE: {
      struct switch_cpu_wide_record *switch_rec = (struct switch_cpu_wide_record *)header;
      session->active_pid = switch_rec->header.misc & PERF_RECORD_MISC_SWITCH_OUT
                                ? (pid_t)switch_rec->next_prev_pid
                                : session->active_pid;
      break;
    }

    case PERF_RECORD_MMAP:
    case PERF_RECORD_SAMPLE:
    case PERF_RECORD_AUX:
    case PERF_RECORD_ITRACE_START:
    case PERF_RECORD_LOST_SAMPLES:
    case PERF_RECORD_LOST:
    case PERF_RECORD_THROTTLE:
    case PERF_RECORD_UNTHROTTLE:
    case PERF_RECORD_READ:
    case PERF_RECORD_SWITCH: {
      break;
    }

    case PERF_RECORD_NAMESPACES:
    case PERF_RECORD_KSYMBOL:
    case PERF_RECORD_BPF_EVENT:
    case PERF_RECORD_CGROUP:
    case PERF_RECORD_TEXT_POKE: {
      ASSERT(false, "Unexpected buffer entry.");
    }
  }
}

/// @brief Process an SPE sample from the aux buffer
/// @param session Active CPU session
/// @param sample SPE sample to process
void process_spe_sample(cpu_session_t *session, spe_record_raw_t *sample) {
  uint64_t pc;
  memcpy(&pc, &sample->pc, 7);
  pc = pc & 0x00FFFFFFFFFFFFFF;  // zero out the top byte because
                                 // SPE PC is 7 bytes

  uint64_t offset;
  finode_t finode;
  bool res = hotline_mmaps_resolve(mmaps, session->active_pid, pc, &finode, &offset);

  if (res == false) {
    return;  // unable to map pc back to file/file offset
  }

  switch (sample->type) {
    case AUX_PACKET_TYPE_LAT:
      parse_and_insert_lat_entry(sample, &finode, offset);
      break;

    case AUX_PACKET_TYPE_BRANCH:
      parse_and_insert_bmiss_entry(sample, &finode, offset);
      break;
  }
}

/// @brief Walks the record buffer up to `target_ts`, advancing its tail past every kernel record:
/// skips MMAP-table records (applied separately in global time order) and applies the rest through
/// `process_kernel_record` (e.g., SWITCH records).
/// @param session Active CPU session
/// @param target_ts Timestamp to go up until
void process_non_mmap_table_records_up_to_ts(cpu_session_t *session, uint64_t target_ts) {
  uint64_t data_tail = session->kernel_record_tail;  // use session's last position

  struct perf_event_header *header;
  while ((header = next_kernel_record(session, data_tail, target_ts)) != NULL) {
    if (!is_mmap_table_record(header)) process_kernel_record(header, session);

    data_tail += header->size;
  }

  session->kernel_record_tail = data_tail;

  session->meta_page->data_tail = data_tail;
}

/// @brief Process a CPU session's SPE samples up to `target_ts`
/// @param session Active CPU session
/// @param target_ts Timestamp to go up until
/// @return Timestamp of the CPU's next pending SPE sample, or UINT64_MAX if it has none
uint64_t process_spe_samples_up_to_ts(cpu_session_t *session, uint64_t target_ts) {
  void *aux = session->perf_aux_buffer;
  uint64_t aux_size = session->meta_page->aux_size;
  uint64_t aux_head = session->meta_page->aux_head;

  // "On SMP-capable platforms, after reading the data_head value, user space
  // should issue an rmb()." The same must be done for the `aux_head`, according
  // to the docs. https://man7.org/linux/man-pages/man2/perf_event_open.2.html
#ifdef __aarch64__
  asm volatile("dmb ishld" ::: "memory");  // memory barrier for reading
#endif
  uint64_t aux_tail = session->spe_sample_tail;

  uint64_t last_processed_ts = 0;

  while (aux_tail + sizeof(spe_record_raw_t) <= aux_head) {
    // `aux_size` is a power of two (perf requires it)
    spe_record_raw_t *sample = (spe_record_raw_t *)(aux + (aux_tail & (aux_size - 1)));

    uint64_t timestamp = sample->timestamp;

    uint64_t perf_ts = tsc_to_perf_time(timestamp, session);
    if (perf_ts > target_ts) return perf_ts;

    if (perf_ts >= last_processed_ts) {
      process_non_mmap_table_records_up_to_ts(session, perf_ts);
      // the CPU's active PID is now current for this sample

      process_spe_sample(session, sample);
      last_processed_ts = perf_ts;
    }

    aux_tail += sizeof(spe_record_raw_t);
    session->spe_sample_tail = aux_tail;
    session->meta_page->aux_tail = aux_tail;
  }
  return UINT64_MAX;
}

/// @brief For every CPU, processes its SPE samples with timestamp <= `target_ts` and walks its
/// record buffer up to `target_ts`. If `only_cpus_with_samples` is true, skips each CPU whose next
/// SPE sample is after `target_ts`.
/// @return Timestamp of the earliest pending SPE sample on any CPU, or UINT64_MAX if none
static uint64_t process_cpus_up_to_ts(uint64_t target_ts, bool only_cpus_with_samples) {
  uint64_t earliest_pending_sample_ts = UINT64_MAX;
  for (uint64_t c = 0; c < cpu_system_config.num_cpus; c++) {
    cpu_session_t *session = &sessions[c];
    if (!only_cpus_with_samples || session->next_sample_ts <= target_ts) {
      session->next_sample_ts = process_spe_samples_up_to_ts(session, target_ts);
      // walk the kernel records stamped after the last SPE sample
      process_non_mmap_table_records_up_to_ts(session, target_ts);
    }
    if (session->next_sample_ts < earliest_pending_sample_ts)
      earliest_pending_sample_ts = session->next_sample_ts;
  }
  return earliest_pending_sample_ts;
}

typedef struct mmap_table_record {
  uint64_t ts;
  uint32_t cpu;
  uint64_t pos;  // position in the CPU's record buffer
  struct perf_event_header *header;
} mmap_table_record_t;

static int compare_mmap_table_records(const void *a, const void *b) {
  const mmap_table_record_t *x = a, *y = b;
  if (x->ts != y->ts) return x->ts < y->ts ? -1 : 1;
  if (x->cpu != y->cpu) return x->cpu < y->cpu ? -1 : 1;
  return (x->pos > y->pos) - (x->pos < y->pos);  // keeps buffer order when ts and cpu match
}

/// @brief Snapshots every CPU's `kernel_record_head`, collects every CPU's MMAP-table records
/// (MMAP2, FORK, exec COMM, EXIT) with timestamp <= `target_ts` into an array, and sorts the array
/// by (timestamp, CPU, position). Returns the array in `*out` and the number of records.
static size_t collect_mmap_table_records(uint64_t target_ts, mmap_table_record_t **out) {
  static mmap_table_record_t *mmap_table_records = NULL;
  static size_t capacity = 0;
  size_t count = 0;

  for (uint32_t c = 0; c < cpu_system_config.num_cpus; c++) {
    cpu_session_t *session = &sessions[c];
    session->kernel_record_head = session->meta_page->data_head;
    // "On SMP-capable platforms, after reading the data_head value, user space
    // should issue an rmb()."
    // https://man7.org/linux/man-pages/man2/perf_event_open.2.html
#ifdef __aarch64__
    asm volatile("dmb ishld" ::: "memory");  // memory barrier for reading
#endif

    struct perf_event_header *header;
    for (uint64_t tail = session->kernel_record_tail;
         (header = next_kernel_record(session, tail, target_ts)) != NULL; tail += header->size) {
      if (!is_mmap_table_record(header)) continue;

      if (count == capacity) {
        capacity = capacity ? 2 * capacity : 64;
        mmap_table_records = realloc(mmap_table_records, capacity * sizeof(*mmap_table_records));
        ASSERT(mmap_table_records != NULL, "Failed to grow the MMAP-table record list.");
      }
      mmap_table_records[count++] =
          (mmap_table_record_t){get_kernel_record_timestamp(header), c, tail, header};
    }
  }

  qsort(mmap_table_records, count, sizeof(*mmap_table_records), compare_mmap_table_records);
  *out = mmap_table_records;
  return count;
}

/// @brief Processes every CPU's SPE samples and kernel records with timestamp <= `target_ts`,
/// applying each MMAP-table record in global time order relative to every CPU's SPE samples.
void process_up_to_ts(uint64_t target_ts) {
  mmap_table_record_t *mmap_table_records;
  size_t count = collect_mmap_table_records(target_ts, &mmap_table_records);

  // new wakeup: each CPU's next SPE sample is unknown, so reset its timestamp to 0
  for (uint64_t c = 0; c < cpu_system_config.num_cpus; c++) sessions[c].next_sample_ts = 0;

  uint64_t earliest_pending_sample_ts = 0;
  for (size_t i = 0; i < count; i++) {
    // If there are no pending SPE samples stamped before the current MMAP-table record, then
    // there is no need to go through every CPU before applying it. If there are, only the CPUs
    // with those SPE samples need to be gone through. A skipped CPU's SWITCH records are walked
    // later, before its next SPE sample is processed.
    //
    // Process up to X - 1 (inclusive, X = `mmap_table_records[i].ts`), not X. With X:
    // - an SPE sample stamped exactly X would be processed before this MMAP-table record is
    //   applied;
    // - the record buffer walk would reach this kernel record, skip it like any MMAP-table
    //   record and move `data_tail` past it, letting the kernel reuse its bytes before it is
    //   applied below.
    if (earliest_pending_sample_ts < mmap_table_records[i].ts)
      earliest_pending_sample_ts = process_cpus_up_to_ts(mmap_table_records[i].ts - 1, true);
    process_kernel_record(mmap_table_records[i].header, &sessions[mmap_table_records[i].cpu]);
  }

  // process the SPE samples and kernel records left up to `target_ts`; `false` walks every CPU, so
  // every record buffer's tail reaches `target_ts`
  process_cpus_up_to_ts(target_ts, false);
}

void serialize_bmiss_map() {
  char path[4096];
  FILE *branch_fp = NULL;
  struct btree_iter *iter = NULL;
  bool ok;

  // open branch file
  int res = snprintf(path, sizeof(path), "%s/%s", profile_configuration.data_dir,
                     profile_configuration.bmiss_map_filename);
  ASSERT(res >= 0, "Failed to create branch path.");
  branch_fp = fopen(path, "w");

  // write header
  res = fprintf(branch_fp,
                "filename,offset,count,not_taken_branches,"
                "mispredicted,total_latency,issue_latency,branch_type\n");
  ASSERT(res >= 0, "Failed to write branch header.");

  // write branch map entries
  iter = btree_iter_new(bmiss_map);
  ok = btree_iter_seek(iter, &(bmiss_map_entry_t){});

  while (ok) {
    const bmiss_map_entry_t *entry = btree_iter_item(iter);
    finode_map_entry_t key = {0};
    key.finode = entry->finode;
    const finode_map_entry_t *finode_entry = btree_get(finode_map, &key);

    ASSERT(finode_entry != NULL, "Failed to recover filename.");

    int write_result =
        fprintf(branch_fp, "%s,0x%lx,%lu,%lu,%x\n", finode_entry->filename, entry->offset,
                entry->count, entry->mispredicted, entry->branch_type);
    ASSERT(write_result >= 0, "Failed to write branch entry");
    ok = btree_iter_next(iter);
  }

  fclose(branch_fp);
}

void serialize_lat_map() {
  char path[4096];
  FILE *lat_fp = NULL;
  struct btree_iter *iter = NULL;
  bool ok;

  // open lat file
  int res = snprintf(path, sizeof(path), "%s/%s", profile_configuration.data_dir,
                     profile_configuration.lat_map_filename);
  ASSERT(res >= 0, "Failed to create load path.");
  lat_fp = fopen(path, "w");

  ASSERT(lat_fp != NULL, "Failed to open output files");

  // write header
  res = fprintf(lat_fp,
                "filename,offset,count,total_latency,issue_latency,"
                "translation_latency,"
                "l1_bin1,l1_bin2,l1_bin3,l1_bin4,"
                "l2_bin1,l2_bin2,l2_bin3,l2_bin4,"
                "l3_bin1,l3_bin2,l3_bin3,l3_bin4,"
                "dram_bin1,dram_bin2,dram_bin3,dram_bin4,saturated\n");
  ASSERT(res >= 0, "Failed to write lat map header.");

  // write lat map entries
  iter = btree_iter_new(lat_map);
  ok = btree_iter_seek(iter, &(lat_map_entry_t){});

  while (ok) {
    const lat_map_entry_t *entry = btree_iter_item(iter);
    finode_map_entry_t key = {0};
    key.finode = entry->finode;
    const finode_map_entry_t *finode_entry = btree_get(finode_map, &key);

    ASSERT(finode_entry != NULL, "Failed to recover filename.");

    int write_result =
        fprintf(lat_fp,
                "%s,0x%lx,%lu,%lu,%lu,%lu,"
                "%lu,%lu,%lu,%lu,"        // l1 bins
                "%lu,%lu,%lu,%lu,"        // l2 bins
                "%lu,%lu,%lu,%lu,"        // l3 bins
                "%lu,%lu,%lu,%lu,%lu\n",  // dram bins
                finode_entry->filename, entry->offset, entry->count, entry->total_latency,
                entry->issue_latency, entry->translation_latency, entry->l1.l1_bound_bin,
                entry->l1.l2_bound_bin, entry->l1.l3_bound_bin, entry->l1.dram_bound_bin,
                entry->l2.l1_bound_bin, entry->l2.l2_bound_bin, entry->l2.l3_bound_bin,
                entry->l2.dram_bound_bin, entry->l3.l1_bound_bin, entry->l3.l2_bound_bin,
                entry->l3.l3_bound_bin, entry->l3.dram_bound_bin, entry->dram.l1_bound_bin,
                entry->dram.l2_bound_bin, entry->dram.l3_bound_bin, entry->dram.dram_bound_bin,
                entry->saturated);
    ok = btree_iter_next(iter);
    ASSERT(write_result >= 0, "Failed to write lat entry");
  }

  fclose(lat_fp);
}

/// @brief Serializes the lat_map and bmiss_map into files
void serialize_maps() {
  serialize_bmiss_map();
  serialize_lat_map();
}

void handle_signal(int signum __attribute__((unused))) { terminate_flag = true; }

uint64_t clock_gettime_monotonic() {
  struct timespec ts;
  clock_gettime(CLOCK_MONOTONIC, &ts);
  return (uint64_t)ts.tv_sec * 1000000000ULL + ts.tv_nsec;
}

/// @brief Returns the current perf time: reads the system counter and converts it to perf
/// nanoseconds. Kernel records and SPE samples (after `tsc_to_perf_time`) use the same clock.
static uint64_t read_perf_time() {
  uint64_t cyc;
  asm volatile("isb; mrs %0, cntvct_el0" : "=r"(cyc)::"memory");
  return tsc_to_perf_time(cyc, &sessions[0]);
}

/// @brief Flushes every CPU's aux buffer by disabling and re-enabling SPE. Ensures every SPE sample
/// taken before this call is readable. Software events keep running (no kernel records are missed).
static void flush_spe() {
  for (uint64_t c = 0; c < cpu_system_config.num_cpus; c++) {
    ASSERT(ioctl(sessions[c].hardware_fd, PERF_EVENT_IOC_DISABLE, 0) != -1 &&
               ioctl(sessions[c].hardware_fd, PERF_EVENT_IOC_ENABLE, 0) != -1,
           "Failed to flush SPE.");
  }
}

/// @brief Exposed wrapper function that APerf will call
/// @param argc Standard C like argc
/// @param argv Standard C like argv
void hotline(int argc, char *argv[]) {
  init_sys_info();
  parse_arguments(argc, argv);

  init_sessions();
  init_finode_map();
  mmaps = hotline_mmaps_new();
  insert_initial_mappings(mmaps);
  init_lat_map();
  init_bmiss_map();

  // configure signal handling
  struct sigaction sa = {.sa_handler = handle_signal, .sa_flags = 0};
  sigemptyset(&sa.sa_mask);

  ASSERT(sigaction(SIGTERM, &sa, NULL) != -1, "Sigaction failed.");

  uint64_t start_time = clock_gettime_monotonic();
  uint64_t timeout_ns = (uint64_t)profile_configuration.timeout * 1000000000ULL;

  uint64_t end_time = start_time + timeout_ns;

  enable_perf_profiling();

  while (clock_gettime_monotonic() < end_time && !terminate_flag) {
    sleep(profile_configuration.wakeup_period);
    // Read `now` before the flush: after it, every SPE sample stamped <= `now` is readable.
    uint64_t now = read_perf_time();
    flush_spe();
    process_up_to_ts(now);
  }

  serialize_maps();
}