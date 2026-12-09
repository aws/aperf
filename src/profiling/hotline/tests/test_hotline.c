#include <assert.h>
#include <string.h>

#include "test.h"

extern cpu_session_t *sessions;
extern hotline_mmaps_t *mmaps;

#define NUM_TEST_CPUS 2
#define RECORD_BUFFER_SIZE 4096
#define AUX_SAMPLES 16
#define TEST_PID 5000000  // above any pid_max, so it never matches a real process
#define CHILD_PID 5000001
#define MAP_START 0x1000
#define NEW_MAP_START 0x8000  // a mapping the child adds itself (not inherited from the parent)
#define MAP_LEN 0x1000

/// @brief One CPU's meta page, record buffer, aux buffer, and wrapped-record buffer, in memory
typedef struct fake_cpu {
  struct perf_event_mmap_page meta;
  char records[RECORD_BUFFER_SIZE];
  spe_record_raw_t aux[AUX_SAMPLES];
  char wrapped_kernel_record[UINT16_MAX + 1];
} fake_cpu_t;

static fake_cpu_t cpus[NUM_TEST_CPUS];
static cpu_session_t test_sessions[NUM_TEST_CPUS];

static void reset_cpus() {
  memset(cpus, 0, sizeof(cpus));
  memset(test_sessions, 0, sizeof(test_sessions));
  for (int c = 0; c < NUM_TEST_CPUS; c++) {
    cpus[c].meta.time_mult = 1;  // SPE timestamps are already perf time (no conversion)
    test_sessions[c].cpu = c;
    test_sessions[c].meta_page = &cpus[c].meta;
    test_sessions[c].perf_software_buffer = cpus[c].records;
    test_sessions[c].perf_aux_buffer = cpus[c].aux;
    test_sessions[c].record_buffer_mask = RECORD_BUFFER_SIZE - 1;
    test_sessions[c].aux_buffer_mask = sizeof(cpus[c].aux) - 1;
    test_sessions[c].wrapped_kernel_record = cpus[c].wrapped_kernel_record;
  }
  sessions = test_sessions;
  cpu_system_config.num_cpus = NUM_TEST_CPUS;

  mmaps = hotline_mmaps_new();
  init_finode_map();
  init_lat_map();
}

/// @brief Appends a kernel record to the CPU's record buffer. A record that crosses the buffer's
/// end is split into two parts (matching the kernel).
static void add_kernel_record(int cpu, const void *record, uint16_t size) {
  uint64_t offset = cpus[cpu].meta.data_head % RECORD_BUFFER_SIZE;
  uint64_t first = size < RECORD_BUFFER_SIZE - offset ? size : RECORD_BUFFER_SIZE - offset;
  memcpy(cpus[cpu].records + offset, record, first);
  memcpy(cpus[cpu].records, (const char *)record + first, size - first);
  cpus[cpu].meta.data_head += size;
}

/// @brief Adds an MMAP2 record for `pid` that maps [`start`, `start + MAP_LEN`) ->
/// (finode with inode `start`, pgoff 0). The file's inode is `start`, so a `lat_map` row shows
/// which mapping a sample resolved to.
static void add_mmap2(int cpu, pid_t pid, uint64_t start, uint64_t ts) {
  char record[sizeof(mmap2_record_t) + 8 + sizeof(sample_id_t)] = {0};
  mmap2_record_t *mmap2 = (mmap2_record_t *)record;
  mmap2->header.type = PERF_RECORD_MMAP2;
  mmap2->header.size = sizeof(record);
  mmap2->pid = mmap2->tid = pid;
  mmap2->addr = start;
  mmap2->len = MAP_LEN;
  mmap2->ino = start;
  mmap2->ino_generation = 1;  // nonzero; Hotline must drop it to match seeded finodes
  strcpy(mmap2->filename, "/test");
  sample_id_t sid = {.time = ts};
  memcpy(record + sizeof(mmap2_record_t) + 8, &sid, sizeof(sid));
  add_kernel_record(cpu, record, sizeof(record));
}

static void add_exit(int cpu, uint64_t ts) {
  process_exit_record_t exit = {
      .header = {.type = PERF_RECORD_EXIT, .size = sizeof(exit)},
      .pid = TEST_PID,
      .tid = TEST_PID,
      .sid = {.time = ts},
  };
  add_kernel_record(cpu, &exit, sizeof(exit));
}

static void add_fork(int cpu, pid_t pid, pid_t ppid, uint64_t ts) {
  fork_record_t fork = {
      .header = {.type = PERF_RECORD_FORK, .size = sizeof(fork)},
      .pid = pid,
      .ppid = ppid,
      .tid = pid,
      .ptid = ppid,
      .sid = {.time = ts},
  };
  add_kernel_record(cpu, &fork, sizeof(fork));
}

/// @brief Adds a COMM record for `pid`: an exec if `misc` is PERF_RECORD_MISC_COMM_EXEC, a rename
/// if it's 0
static void add_comm(int cpu, pid_t pid, uint16_t misc, uint64_t ts) {
  char record[sizeof(comm_record_t) + 8 + sizeof(sample_id_t)] = {0};
  comm_record_t *comm = (comm_record_t *)record;
  comm->header.type = PERF_RECORD_COMM;
  comm->header.misc = misc;
  comm->header.size = sizeof(record);
  comm->pid = comm->tid = pid;
  strcpy(comm->comm, "child");
  sample_id_t sid = {.time = ts};
  memcpy(record + sizeof(comm_record_t) + 8, &sid, sizeof(sid));
  add_kernel_record(cpu, record, sizeof(record));
}

/// @brief A SWITCH out record naming pid as the next task, so it becomes the active PID
static void add_switch(int cpu, pid_t pid, uint64_t ts) {
  switch_cpu_wide_record_t switch_rec = {
      .header = {.type = PERF_RECORD_SWITCH_CPU_WIDE,
                 .misc = PERF_RECORD_MISC_SWITCH_OUT,
                 .size = sizeof(switch_rec)},
      .next_prev_pid = pid,
      .sid = {.time = ts},
  };
  add_kernel_record(cpu, &switch_rec, sizeof(switch_rec));
}

static void add_spe_sample(int cpu, uint64_t pc, uint64_t ts) {
  spe_record_raw_t *sample =
      &cpus[cpu].aux[cpus[cpu].meta.aux_head / sizeof(spe_record_raw_t) % AUX_SAMPLES];
  memset(sample, 0, sizeof(*sample));
  sample->type = AUX_PACKET_TYPE_LAT;
  sample->issue_lat = AUX_PACKET_SATURATED;
  memcpy(sample->pc, &pc, sizeof(sample->pc));
  sample->timestamp = ts;
  cpus[cpu].meta.aux_head += sizeof(*sample);
}

/// @brief Whether an SPE sample at `pc` resolved through the mapping
/// [`start`, `start + MAP_LEN`) -> (finode with inode `start`, pgoff 0), so to file offset
/// `pc - start`. Processing a sample looks up its pc in the active PID's MMAP table, and only a
/// sample that a mapping covers is added to `lat_map`, under (finode, file offset). So the row in
/// `lat_map` only exists if the MMAP2 creating the mapping was applied, and no EXIT or exec
/// dropped it.
static bool resolved(uint64_t start, uint64_t pc) {
  lat_map_entry_t key = {.finode = {.ino = start}, .offset = pc - start};
  return btree_get(lat_map, &key) != NULL;
}

// An MMAP2 on CPU 1 must be applied before a later SPE sample on CPU 0.
static void test_mmap2_before_later_sample_on_other_cpu() {
  reset_cpus();
  add_switch(0, TEST_PID, 1);
  add_spe_sample(0, MAP_START + 0x10, 5);
  add_mmap2(1, TEST_PID, MAP_START, 3);

  process_up_to_ts(10);

  assert(resolved(MAP_START, MAP_START + 0x10));
}

// An EXIT on CPU 0 must not be applied before an earlier SPE sample on CPU 1.
static void test_exit_after_earlier_sample_on_other_cpu() {
  reset_cpus();
  add_mmap2(0, TEST_PID, MAP_START, 2);
  add_exit(0, 7);
  add_switch(1, TEST_PID, 1);
  add_spe_sample(1, MAP_START + 0x20, 5);

  process_up_to_ts(10);

  assert(resolved(MAP_START, MAP_START + 0x20));
}

// An MMAP2 on a CPU with no later SPE samples is applied once, not again on the next wakeup.
static void test_mmap2_applied_once_across_wakeups() {
  reset_cpus();
  add_mmap2(0, TEST_PID, MAP_START, 2);  // CPU 0 has no SPE samples
  add_switch(1, TEST_PID, 1);
  add_spe_sample(1, MAP_START + 0x34, 4);  // between the MMAP2 and the EXIT
  add_exit(1, 6);
  add_spe_sample(1, 0, 7);  // pc 0 resolves to nothing; moves CPU 1's cursor past the EXIT

  process_up_to_ts(10);

  assert(resolved(MAP_START, MAP_START + 0x34));  // the MMAP2 was applied

  add_spe_sample(1, MAP_START + 0x30, 15);

  process_up_to_ts(20);

  // the EXIT at 6 dropped the table
  assert(!resolved(MAP_START, MAP_START + 0x30));
}

// Ties: an MMAP2 is applied before an SPE sample with the same timestamp on another CPU.
static void test_mmap2_before_sample_at_same_ts() {
  reset_cpus();
  add_switch(0, TEST_PID, 1);
  add_spe_sample(0, MAP_START + 0x40, 5);
  add_mmap2(1, TEST_PID, MAP_START, 5);

  process_up_to_ts(10);

  assert(resolved(MAP_START, MAP_START + 0x40));
}

// MMAP2/EXIT records from different CPUs are applied in time order, not CPU order.
static void test_mmap_table_records_in_time_order_across_cpus() {
  reset_cpus();
  add_mmap2(0, TEST_PID, MAP_START, 4);  // CPU 0: a new process reusing the PID maps a file at 4
  add_exit(1, 3);                        // CPU 1: the old process with that PID exits at 3
  add_switch(1, TEST_PID, 1);
  add_spe_sample(1, MAP_START + 0x50, 5);

  process_up_to_ts(10);

  assert(resolved(MAP_START, MAP_START + 0x50));
}

// A FORK on CPU 1 must be applied before a later SPE sample of the child on CPU 0, so the child
// resolves through its inherited mapping.
static void test_fork_before_later_child_sample_on_other_cpu() {
  reset_cpus();
  add_mmap2(1, TEST_PID, MAP_START, 2);
  add_fork(1, CHILD_PID, TEST_PID, 3);
  add_switch(0, CHILD_PID, 1);
  add_spe_sample(0, MAP_START + 0x60, 5);

  process_up_to_ts(10);

  assert(resolved(MAP_START, MAP_START + 0x60));
}

// A FORK on CPU 1 must be applied before the child's later MMAP2 on CPU 0. Otherwise the FORK's
// copy of the parent's table would replace the child's own mapping.
static void test_child_mmap2_after_fork_is_kept() {
  reset_cpus();
  add_mmap2(1, TEST_PID, MAP_START, 2);
  add_fork(1, CHILD_PID, TEST_PID, 3);
  add_mmap2(0, CHILD_PID, NEW_MAP_START, 4);
  add_switch(0, CHILD_PID, 1);
  add_spe_sample(0, NEW_MAP_START + 0x70, 6);

  process_up_to_ts(10);

  assert(resolved(NEW_MAP_START, NEW_MAP_START + 0x70));
}

// A child's exec COMM on CPU 0 must be applied after its FORK on CPU 1, so the exec drops the
// inherited table: afterwards, only the new program's mapping resolves.
static void test_exec_drops_inherited_mappings() {
  reset_cpus();
  add_mmap2(1, TEST_PID, MAP_START, 2);
  add_fork(1, CHILD_PID, TEST_PID, 3);
  add_comm(0, CHILD_PID, PERF_RECORD_MISC_COMM_EXEC, 4);
  add_mmap2(0, CHILD_PID, NEW_MAP_START, 5);
  add_switch(0, CHILD_PID, 1);
  add_spe_sample(0, MAP_START + 0x80, 7);      // only the parent mapped this
  add_spe_sample(0, NEW_MAP_START + 0x80, 8);  // the new program's mapping

  process_up_to_ts(10);

  assert(!resolved(MAP_START, MAP_START + 0x80));
  assert(resolved(NEW_MAP_START, NEW_MAP_START + 0x80));
}

// A rename COMM (no PERF_RECORD_MISC_COMM_EXEC) doesn't drop the table.
static void test_rename_comm_keeps_mappings() {
  reset_cpus();
  add_mmap2(0, TEST_PID, MAP_START, 2);
  add_comm(0, TEST_PID, 0, 3);  // misc 0: a rename
  add_switch(0, TEST_PID, 1);
  add_spe_sample(0, MAP_START + 0x90, 5);

  process_up_to_ts(10);

  assert(resolved(MAP_START, MAP_START + 0x90));
}

// If the last SPE sample before T were held back to the next wakeup, then the final record
// buffer walk in the current wakeup would apply a SWITCH that follows it, causing the sample to
// be processed under the wrong pid.
static void test_last_sample_not_held_back() {
  reset_cpus();
  add_switch(0, TEST_PID, 1);
  add_mmap2(0, TEST_PID, MAP_START, 2);
  add_spe_sample(0, MAP_START + 0xa0, 5);  // the last SPE sample before T, while TEST_PID runs
  add_switch(0, CHILD_PID, 6);

  process_up_to_ts(10);
  add_spe_sample(0, 0, 15);  // pc 0 resolves to nothing; lets a held-back SPE sample at 5 through
  process_up_to_ts(20);

  assert(resolved(MAP_START, MAP_START + 0xa0));
}

// An SPE sample taken just before `time_cycles` (`sched_clock`'s epoch) converts to a slightly
// earlier perf time, not a huge one. As the kernel does, `time_zero` is the epoch's perf time
// (5000) minus `time_cycles` (1000).
static void test_sample_before_time_cycles_converts_exactly() {
  struct perf_event_mmap_page meta = {.cap_user_time_short = 1,
                                      .time_cycles = 1000,
                                      .time_mask = (1ULL << 56) - 1,
                                      .time_mult = 1,
                                      .time_zero = 4000};
  cpu_session_t session = {.meta_page = &meta};

  assert(tsc_to_perf_time(1001, &session) == 5001);
  assert(tsc_to_perf_time(999, &session) == 4999);
}

// A kernel record that crosses the record buffer's end is applied with its real timestamp and
// fields, and the CPU's later kernel records are still processed.
static void test_record_crossing_buffer_end() {
  reset_cpus();
  // start CPU 0's buffer 16 bytes before its end, so the 112-byte MMAP2 crosses it
  cpus[0].meta.data_head = test_sessions[0].kernel_record_tail = RECORD_BUFFER_SIZE - 16;
  add_mmap2(0, TEST_PID, MAP_START, 2);  // crossing record
  add_switch(0, TEST_PID, 3);
  add_spe_sample(0, MAP_START + 0xb0, 4);
  add_mmap2(0, TEST_PID, NEW_MAP_START, 5);  // after the crossing record
  add_spe_sample(0, NEW_MAP_START + 0xb0, 6);

  process_up_to_ts(10);

  assert(resolved(MAP_START, MAP_START + 0xb0));
  assert(resolved(NEW_MAP_START, NEW_MAP_START + 0xb0));
}

// After the aux buffer's last slot, the next SPE sample is read from its first slot.
static void test_spe_samples_continue_at_aux_buffer_start() {
  reset_cpus();
  // start CPU 0's aux buffer one SPE sample before its end, so the second sample is in slot 0
  cpus[0].meta.aux_head = test_sessions[0].spe_sample_tail =
      sizeof(cpus[0].aux) - sizeof(spe_record_raw_t);
  add_switch(0, TEST_PID, 1);
  add_mmap2(0, TEST_PID, MAP_START, 2);
  add_spe_sample(0, MAP_START + 0xc0, 4);  // the aux buffer's last slot
  add_spe_sample(0, MAP_START + 0xd0, 5);  // continues at slot 0

  process_up_to_ts(10);

  assert(resolved(MAP_START, MAP_START + 0xc0));
  assert(resolved(MAP_START, MAP_START + 0xd0));
}

// A file seeded from /proc/<pid>/maps and the same file mapped by an MMAP2 record get the same
// finode, so samples in both processes are counted in one `lat_map` row.
static void test_seeded_and_mmap2_finodes_match() {
  reset_cpus();
  uint64_t start, end, offset;
  finode_t finode;
  char path[4096];
  // the same file as `add_mmap2(..., MAP_START, ...)`: device 00:00, inode MAP_START (4096)
  parse_maps_line("1000-2000 r-xp 00000000 00:00 4096  /test\n", &start, &end, &offset, &finode,
                  path);
  hotline_mmaps_on_mmap(mmaps, TEST_PID, start, end - start, offset, finode);
  add_switch(0, TEST_PID, 1);
  add_spe_sample(0, MAP_START + 0xe0, 3);
  add_switch(1, CHILD_PID, 1);
  add_mmap2(1, CHILD_PID, MAP_START, 2);
  add_spe_sample(1, MAP_START + 0xe0, 4);

  process_up_to_ts(10);

  lat_map_entry_t key = {.finode = {.ino = MAP_START}, .offset = 0xe0};
  const lat_map_entry_t *entry = btree_get(lat_map, &key);
  assert(entry && entry->count == 2);
}

void test_hotline() {
  uint64_t num_cpus = cpu_system_config.num_cpus;

  test_mmap2_before_later_sample_on_other_cpu();
  test_exit_after_earlier_sample_on_other_cpu();
  test_mmap2_applied_once_across_wakeups();
  test_mmap2_before_sample_at_same_ts();
  test_mmap_table_records_in_time_order_across_cpus();
  test_fork_before_later_child_sample_on_other_cpu();
  test_child_mmap2_after_fork_is_kept();
  test_exec_drops_inherited_mappings();
  test_rename_comm_keeps_mappings();
  test_last_sample_not_held_back();
  test_sample_before_time_cycles_converts_exactly();
  test_record_crossing_buffer_end();
  test_spe_samples_continue_at_aux_buffer_start();
  test_seeded_and_mmap2_finodes_match();

  sessions = NULL;
  cpu_system_config.num_cpus = num_cpus;
}
