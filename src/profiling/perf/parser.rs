use crate::data::common::data_formats::ProfilingData;
use crate::data_collection::InitParams;
use crate::profiling::perf::off_cpu::{self, OffCpuCapture, OffCpuEvent};
use crate::profiling::perf::{
    clock_ns, PerfSample, PERF_CONTEXT_MAX, PERF_CONTEXT_USER, PERF_RECORD_MISC_FORK_EXEC,
};
use crate::profiling::symbols::symbol_resolver::SymbolResolver;
use crate::profiling::{FrameType, Profiler, ThreadState};
use linux_perf_data::{PerfFile, PerfFileReader, PerfFileRecord};
use linux_perf_event_reader::{EventRecord, Mmap2FileId, RawData, SampleRecord};
use log::{debug, error, warn};
use std::borrow::Cow;
use std::collections::HashMap;
use std::env;
use std::ffi::CStr;
use std::fs::File;
use std::hash::BuildHasher;
use std::io::{BufReader, BufWriter, Write};
use std::iter::Peekable;
use std::path::Path;
use std::rc::Rc;
use std::time::Instant;

/// The cpu Profiler's inputs.
pub struct OnCpuInputs<'a> {
    pub raw_data_path: &'a Path,
    pub start_time_ms: i64,
    pub events_output_path: Option<&'a Path>,
}

/// The off_cpu Profiler's inputs.
pub struct OffCpuInputs<'a> {
    pub raw_data_path: &'a Path,
    pub events_output_path: Option<&'a Path>,
    pub capture: &'a OffCpuCapture,
}

/// This helper struct caches the leaf node id returned by Profiler::insert_stack, and uses
/// it to avoid repetitively symbolicating the same stack, through Profiler::add_leaf_samples.
struct CachedProfiler {
    profile_type: &'static str,
    profiler: Profiler,
    events_file: Option<BufWriter<File>>,
    // pid -> each process' cache.
    leaf_node_ids_cache: foldhash::HashMap<i32, foldhash::HashMap<u64, u32>>,
    cache_size: usize,
    hasher: foldhash::quality::RandomState,
    cache_enabled: bool,
}

impl CachedProfiler {
    const MAX_CACHE_SIZE: usize = 1_000_000;

    fn new(
        profile_type: &'static str,
        profiler: Profiler,
        events_output_path: Option<&Path>,
    ) -> Self {
        let events_file = events_output_path.and_then(|path| match File::create(path) {
            Ok(file) => Some(BufWriter::new(file)),
            Err(_) => {
                warn!(
                    "Failed to create file {} to save the {profile_type} events",
                    path.display()
                );
                None
            }
        });
        // The events file needs every sample's frames, so we cannot cache and only reuse leaf node id.
        let cache_enabled = events_file.is_none();

        CachedProfiler {
            profile_type,
            profiler,
            events_file,
            leaf_node_ids_cache: foldhash::HashMap::default(),
            cache_size: 0,
            hasher: foldhash::quality::RandomState::default(),
            cache_enabled,
        }
    }

    fn add_perf_sample(&mut self, sample: PerfSample, symbol_resolver: &mut SymbolResolver) {
        let key = self
            .hasher
            .hash_one((&sample.thread_name, &sample.call_chain));

        if self.cache_enabled {
            let stacks = self.leaf_node_ids_cache.get(&sample.pid);
            if let Some(&leaf_node) = stacks.and_then(|stacks| stacks.get(&key)) {
                self.profiler.add_leaf_samples(
                    self.profile_type,
                    ThreadState::None,
                    leaf_node,
                    &sample.samples,
                );
                return;
            }
        }

        let mut call_chain: Vec<Rc<str>> = sample
            .call_chain
            .iter()
            .map(|&addr| symbol_resolver.resolve(sample.pid, addr))
            .collect();
        if self.profile_type == "off_cpu" {
            call_chain = strip_probe_frames(call_chain);
        }

        // Following Perf, every stack is rooted at the sampled thread's name.
        call_chain.push(sample.thread_name.replace(' ', "_").into());
        // Perf sample's call chain is from leaf to root, so reverse the frames.
        call_chain.reverse();

        if let Some(file) = self.events_file.as_mut() {
            let frames = call_chain.join(";");
            for (time_ms, count) in &sample.samples {
                // A Perf sample's count is always 1, so its lines leave it out.
                let _ = if self.profile_type == "off_cpu" {
                    writeln!(file, "{}|{}|{}|{}", time_ms, sample.pid, count, frames)
                } else {
                    writeln!(file, "{}|{}|{}", time_ms, sample.pid, frames)
                };
            }
        }

        let leaf_node_id = self.profiler.insert_stack(
            self.profile_type,
            ThreadState::None,
            &call_chain,
            &sample.samples,
        );

        if self.cache_enabled {
            if self.cache_size >= Self::MAX_CACHE_SIZE {
                self.leaf_node_ids_cache.clear();
                self.cache_size = 0;
            }
            self.leaf_node_ids_cache
                .entry(sample.pid)
                .or_default()
                .insert(key, leaf_node_id);
            self.cache_size += 1;
        }
    }

    fn clear_cache(&mut self, pid: i32) {
        // If Kernel symbolication changes, all PIDs can be affected.
        if pid == -1 {
            self.leaf_node_ids_cache.clear();
            self.cache_size = 0;
        } else if let Some(stacks) = self.leaf_node_ids_cache.remove(&pid) {
            self.cache_size -= stacks.len();
        }
    }
}

/// Parse the raw Perf profile once and build both the cpu and (when off-CPU events are present)
/// the off_cpu Profilers in a single chronological pass, interleaving the off-CPU events into the
/// perf.data walk so each resolves against the resolver state at its own timestamp.
pub fn build_profiling_data(
    init_params: &InitParams,
    on_cpu: OnCpuInputs,
    off_cpu: Option<OffCpuInputs>,
) -> ProfilingData {
    debug!("Start parsing raw Perf profile...");

    let perf_parse_start_time = Instant::now();

    let mut cached_cpu_profiler = CachedProfiler::new(
        "cpu",
        Profiler::new(on_cpu.start_time_ms, init_params),
        on_cpu.events_output_path,
    );
    let mut cached_off_cpu_profiler = CachedProfiler::new(
        "off_cpu",
        match &off_cpu {
            Some(off_cpu) => Profiler::new_with_block_width(
                off_cpu.capture.start_time_ms,
                off_cpu.capture.block_width_ms,
            ),
            // Create a dummy one if off_cpu was not enabled. It'll be ignored anyway.
            None => Profiler::new(on_cpu.start_time_ms, init_params),
        },
        off_cpu
            .as_ref()
            .and_then(|off_cpu| off_cpu.events_output_path),
    );

    macro_rules! clear_cache {
        ($pid:expr) => {{
            cached_cpu_profiler.clear_cache($pid);
            cached_off_cpu_profiler.clear_cache($pid);
        }};
    }

    let perf_data_path = on_cpu.raw_data_path;
    let mut num_on_cpu_samples: usize = 0;
    let mut num_off_cpu_samples: usize = 0;
    let mut num_record_parsing_errors: usize = 0;

    let perf_data_file = match File::open(perf_data_path) {
        Ok(perf_data_file) => perf_data_file,
        Err(e) => {
            error!(
                "Failed to open raw Perf data file at {}: {e}",
                perf_data_path.display()
            );
            return ProfilingData::default();
        }
    };
    // Read an 1MB chunk at a time - the raw perf data typically has a size of several MB to ~500MB.
    let buf_reader = BufReader::with_capacity(1 << 20, perf_data_file);

    let PerfFileReader {
        mut perf_file,
        mut record_iter,
    } = match PerfFileReader::parse_file(buf_reader) {
        Ok(perf_file_reader) => perf_file_reader,
        Err(e) => {
            error!(
                "Failed to parse raw Perf data file at {}: {e}",
                perf_data_path.display()
            );
            return ProfilingData::default();
        }
    };

    let arch = if let Ok(Some(arch)) = perf_file.arch() {
        arch
    } else {
        env::consts::ARCH
    };

    let mut symbol_resolver = SymbolResolver::for_arch(arch);
    let epoch_offset_ns = monotonic_to_epoch_offset_ns(&perf_file);
    // Thread names by thread ID. Idle task is named "swapper".
    let mut thread_names: HashMap<i32, String> = HashMap::from([(0, "swapper".to_string())]);

    // Collect all ELF Build-IDs from the profile, which can be used to find the original
    // build version of an ELF file.
    match perf_file.build_ids() {
        Ok(build_ids) => {
            for dso_info in build_ids.values() {
                let elf_file_path = String::from_utf8_lossy(&dso_info.path).to_string();
                symbol_resolver.add_build_id(&elf_file_path, &dso_info.build_id)
            }
        }
        Err(e) => error!("Failed to read the Build-IDs from the Perf data: {e}"),
    };

    // Off-CPU events are written in switch_in_ns order, so stream them and flush each into the
    // walk once the record cursor reaches its timestamp.
    let mut off_cpu_events = off_cpu
        .iter()
        .flat_map(|off_cpu| off_cpu::read_events(off_cpu.raw_data_path))
        .peekable();
    let mut cur_on_cpu_mono_ns: u64 = 0;

    loop {
        let record = match record_iter.next_record(&mut perf_file) {
            Ok(Some(record)) => record,
            Ok(None) => break,
            Err(e) => {
                // An error cannot be recovered from by skipping ahead.
                error!(
                    "Stopped parsing the raw Perf profile after {num_on_cpu_samples} samples: {e}",
                );
                break;
            }
        };
        match record {
            PerfFileRecord::EventRecord { attr_index, record } => {
                if let Some(timestamp) = record.timestamp() {
                    cur_on_cpu_mono_ns = timestamp;
                }

                for sample in
                    flush_off_cpu_events(&mut off_cpu_events, cur_on_cpu_mono_ns, off_cpu.as_ref())
                {
                    num_off_cpu_samples += 1;
                    cached_off_cpu_profiler.add_perf_sample(sample, &mut symbol_resolver);
                }

                let parsed_record = match record.parse() {
                    Ok(parsed_record) => parsed_record,
                    Err(_) => {
                        num_record_parsing_errors += 1;
                        continue;
                    }
                };

                match parsed_record {
                    EventRecord::Mmap(mmap) => {
                        symbol_resolver.add_mmap(
                            mmap.pid,
                            mmap.address,
                            mmap.length,
                            mmap.page_offset,
                            rawdata_to_string(&mmap.path),
                        );
                        clear_cache!(mmap.pid);
                    }
                    EventRecord::Mmap2(mmap2) => {
                        let path = rawdata_to_string(&mmap2.path);
                        // With --buildid-mmap, the Build-IDs are here instead of in the header.
                        if let Mmap2FileId::BuildId(build_id) = &mmap2.file_id {
                            symbol_resolver.add_build_id(&path, build_id);
                        }
                        symbol_resolver.add_mmap(
                            mmap2.pid,
                            mmap2.address,
                            mmap2.length,
                            mmap2.page_offset,
                            path,
                        );
                        clear_cache!(mmap2.pid);
                    }
                    EventRecord::Comm(comm) => {
                        if comm.is_execve {
                            symbol_resolver.handle_exec(comm.pid);
                            clear_cache!(comm.pid);
                        }
                        thread_names.insert(comm.tid, rawdata_to_string(&comm.name));
                    }
                    EventRecord::Fork(fork) => {
                        match thread_names.get(&fork.ptid).cloned() {
                            Some(name) => thread_names.insert(fork.tid, name),
                            // Any earlier name is stale.
                            None => thread_names.remove(&fork.tid),
                        };
                        if fork.ppid != fork.pid && (record.misc & PERF_RECORD_MISC_FORK_EXEC) == 0
                        {
                            symbol_resolver.handle_forked_process_mmap(fork.ppid, fork.pid);
                            clear_cache!(fork.pid);
                        }
                    }
                    EventRecord::Sample(sample_record) => {
                        // For every PMU event that Perf record collects, it creates an entry in the
                        // attribute table. We only collect the cpu-clock event for now, so limit the
                        // scope to only handling one type of PMU event (the first one in the table).
                        if attr_index != 0 {
                            continue;
                        }
                        if let Some(perf_sample) = handle_sample_event(
                            &sample_record,
                            &thread_names,
                            &mut symbol_resolver,
                            epoch_offset_ns,
                        ) {
                            num_on_cpu_samples += 1;
                            cached_cpu_profiler.add_perf_sample(perf_sample, &mut symbol_resolver);
                        }
                    }
                    EventRecord::Exit(exit) if exit.pid == exit.tid => {
                        symbol_resolver.handle_exit(exit.pid);
                        clear_cache!(exit.pid);
                    }
                    _ => {}
                };
            }
            _ => {}
        }
    }

    // Flush any off-CPU events that outlast the last perf record against the final resolver state.
    for sample in flush_off_cpu_events(&mut off_cpu_events, u64::MAX, off_cpu.as_ref()) {
        num_off_cpu_samples += 1;
        cached_off_cpu_profiler.add_perf_sample(sample, &mut symbol_resolver);
    }

    debug!("Number of Perf profile parsing errors: {num_record_parsing_errors}");

    if num_off_cpu_samples > 0 {
        debug!(
            "Finished parsing {num_on_cpu_samples} Perf samples and {num_off_cpu_samples} off-CPU samples in {:?}",
            perf_parse_start_time.elapsed()
        );
    } else {
        debug!(
            "Finished parsing {num_on_cpu_samples} Perf samples in {:?}",
            perf_parse_start_time.elapsed()
        );
    }

    let mut profiling_data = ProfilingData::default();

    let mut cpu_profiler = cached_cpu_profiler.profiler;
    cpu_profiler.finish_build();
    profiling_data
        .profilers
        .insert(String::from("cpu"), cpu_profiler);

    if num_off_cpu_samples > 0 {
        let mut off_cpu_profiler = cached_off_cpu_profiler.profiler;
        off_cpu_profiler.finish_build();
        profiling_data
            .profilers
            .insert(String::from("off_cpu"), off_cpu_profiler);
    }

    profiling_data
}

/// Collect every pending off-CPU event whose timestamp is before `cur_on_cpu_mono_ns`, converting
/// its CLOCK_MONOTONIC time to epoch with the offset the kernel bucketed on, so each lands in its
/// bucket's block. Its call chain is the Kernel stack and then the user stack.
fn flush_off_cpu_events(
    off_cpu_events: &mut Peekable<impl Iterator<Item = OffCpuEvent>>,
    cur_on_cpu_mono_ns: u64,
    off_cpu: Option<&OffCpuInputs>,
) -> Vec<PerfSample<'static>> {
    let Some(OffCpuInputs { capture, .. }) = off_cpu else {
        return Vec::new();
    };
    // `dedup_leaf` drops the arm64 duplicate kernel leaf.
    let stack_addresses =
        |stacks: &HashMap<u32, Vec<u64>>, id: i64, dedup_leaf: bool| -> Vec<u64> {
            let ips: &[u64] = if id < 0 {
                &[]
            } else {
                stacks
                    .get(&(id as u32))
                    .map(Vec::as_slice)
                    .unwrap_or_default()
            };
            let ips = if dedup_leaf && ips.len() >= 2 && ips[0] == ips[1] {
                &ips[1..]
            } else {
                ips
            };
            ips.to_vec()
        };

    let mut perf_samples = Vec::new();
    while off_cpu_events
        .peek()
        .is_some_and(|event| event.value.switch_in_ns < cur_on_cpu_mono_ns)
    {
        let event = off_cpu_events.next().unwrap();
        let pid = event.key.pid as i32;
        let user = stack_addresses(&capture.ustacks, event.key.ustack_id, false);
        let kernel = stack_addresses(&capture.kstacks, event.key.kstack_id, true);

        let mut call_chain = kernel;
        call_chain.extend(user);

        perf_samples.push(PerfSample {
            pid,
            thread_name: CStr::from_bytes_until_nul(&event.key.comm)
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
                .into(),
            call_chain,
            samples: spread_off_cpu(&event, capture.block_width_ms),
        });
    }
    perf_samples
}

/// Splits an off-CPU event's microseconds over the blocks its stretches touched: the first block
/// gets `head_ns`, each middle block an equal share of `mid_ns` (every stretch covers it fully),
/// and the wake-up block `tail_ns`.
fn spread_off_cpu(event: &OffCpuEvent, block_width_ms: u64) -> Vec<(i64, u64)> {
    let (key, value) = (&event.key, &event.value);
    let block_ms = |bucket: u64| (bucket * block_width_ms) as i64;
    let mut samples = Vec::new();
    if value.head_ns > 0 {
        let mid_buckets = key.mid_buckets as u64;
        let first_bucket = key.bucket - mid_buckets - 1;
        samples.push((block_ms(first_bucket), value.head_ns / 1000));
        if let Some(middle_ns) = value.mid_ns.checked_div(mid_buckets) {
            samples.extend(
                (first_bucket + 1..key.bucket).map(|bucket| (block_ms(bucket), middle_ns / 1000)),
            );
        }
    }
    samples.push((block_ms(key.bucket), value.tail_ns / 1000));
    samples
}

/// The offset that converts a sample's CLOCK_MONOTONIC timestamp (perf record -k 1) into epoch
/// time. Perf records a wall-clock and a CLOCK_MONOTONIC reading taken at the same instant.
fn monotonic_to_epoch_offset_ns(perf_file: &PerfFile) -> i64 {
    if let Ok(Some(clock_data)) = perf_file.clock_data() {
        if clock_data.clockid == libc::CLOCK_MONOTONIC as u32 {
            return clock_data.wall_clock_ns as i64 - clock_data.clockid_time_ns as i64;
        }
    }
    // If the pair was not recorded in Perf, read them now as a fallback.
    clock_ns(libc::CLOCK_REALTIME) as i64 - clock_ns(libc::CLOCK_MONOTONIC) as i64
}

/// Handle a Perf sample event by collecting the instruction addresses of its call chain and
/// performing leaf frame recovery if needed to.
fn handle_sample_event<'a>(
    sample_record: &SampleRecord,
    thread_names: &'a HashMap<i32, String>,
    symbol_resolver: &mut SymbolResolver,
    epoch_offset_ns: i64,
) -> Option<PerfSample<'a>> {
    let pid = match sample_record.pid {
        Some(pid) => pid,
        None => return None,
    };
    let tid = match sample_record.tid {
        Some(tid) => tid,
        None => return None,
    };
    let timestamp = match sample_record.timestamp {
        Some(timestamp) => timestamp,
        None => return None,
    };
    let call_chain = match sample_record.callchain {
        Some(call_chain) => call_chain,
        None => return None,
    };

    let mut leaf_frame_idx: Option<usize> = None;
    let mut frame_addresses: Vec<u64> = Vec::new();

    // Refer to add_callchain_ip in
    // https://github.com/torvalds/linux/blob/master/tools/perf/util/machine.c
    for i in 0..call_chain.len() {
        let frame_addr = match call_chain.get(i) {
            Some(frame_addr) => frame_addr,
            None => continue,
        };
        // The userspace sentinel indicates that the following frames are all
        // from the userspace, and the next frame is the leaf frame.
        if frame_addr == PERF_CONTEXT_USER {
            leaf_frame_idx = Some(frame_addresses.len());
            continue;
        }
        if frame_addr >= PERF_CONTEXT_MAX {
            continue;
        }
        frame_addresses.push(frame_addr);
    }

    let time_ms = (timestamp.saturating_add_signed(epoch_offset_ns) / 1_000_000) as i64;
    let mut perf_sample = PerfSample {
        pid,
        thread_name: thread_names
            .get(&tid)
            .map(|thread_name| Cow::Borrowed(thread_name.as_str()))
            // Perf's placeholder for a thread that was never named.
            .unwrap_or_else(|| Cow::Owned(format!(":{tid}"))),
        call_chain: frame_addresses,
        samples: vec![(time_ms, 1)],
    };

    // On ARM, the caller of the leaf frame might not be in the call chain, due
    // to the fact that the function invocation instruction (bl) saves the return
    // address to the LR register, and it relies on the invoked function's prologue
    // to save it to stack. Therefore, Perf, which relies on the stack to trace
    // and create the call chain, might be missing the leaf frame's caller in the
    // call chain. We need to check if the value of the leaf frame's LR register
    // can be used to recover its caller frame.
    if symbol_resolver.support_leaf_caller_recovery() {
        let (lr, fp, sp) = match &sample_record.user_regs {
            Some(user_regs) => (user_regs.get(30), user_regs.get(29), user_regs.get(31)),
            None => return Some(perf_sample),
        };
        // LR is crucial, while fp and sp are used as fallback.
        if lr.is_none() {
            return Some(perf_sample);
        }

        // Perf only attempts this when there is at least a second userspace frame.
        let leaf_frame_idx = match leaf_frame_idx {
            Some(idx) if idx + 1 < perf_sample.call_chain.len() => idx,
            _ => return Some(perf_sample),
        };
        let leaf_addr = perf_sample.call_chain[leaf_frame_idx];
        let existing_caller_addr = perf_sample.call_chain[leaf_frame_idx + 1];

        if let Some(leaf_caller_addr) =
            symbol_resolver.recover_leaf_frame_caller(pid, leaf_addr, lr.unwrap(), fp, sp)
        {
            // Match perf's check: if (leaf_frame_caller && leaf_frame_caller != ip)
            if leaf_caller_addr != 0 && leaf_caller_addr != existing_caller_addr {
                perf_sample
                    .call_chain
                    .insert(leaf_frame_idx + 1, leaf_caller_addr);
            }
        }
    }

    Some(perf_sample)
}

fn rawdata_to_string(raw: &RawData) -> String {
    let cow = raw.as_slice();
    let bytes: &[u8] = match &cow {
        std::borrow::Cow::Borrowed(b) => b,
        std::borrow::Cow::Owned(b) => b.as_slice(),
    };
    // Strip trailing null bytes (perf data format null-terminates strings)
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).to_string()
}

/// The probe fires from `__schedule`, so drop every kernel frame leaf-ward of it, and `__schedule`
/// and its `schedule` caller too, so the leaf is the call that blocked.
fn strip_probe_frames(mut call_chain: Vec<Rc<str>>) -> Vec<Rc<str>> {
    const ANCHOR_WINDOW: usize = 8;

    // The off-CPU call chain starts with the Kernel stack, so a user frame ends it.
    fn kernel_name(frame: &Rc<str>) -> Option<&str> {
        frame.strip_suffix(FrameType::Kernel.literal_suffix())
    }

    let strip = call_chain
        .iter()
        .map_while(kernel_name)
        .take(ANCHOR_WINDOW)
        .position(|name| name == "__schedule" || name.starts_with("__schedule."))
        .map(|anchor| {
            let caller_is_schedule = call_chain
                .get(anchor + 1)
                .and_then(kernel_name)
                .is_some_and(|name| name == "schedule");
            anchor + 1 + usize::from(caller_is_schedule)
        })
        .unwrap_or_else(|| {
            call_chain
                .iter()
                .map_while(kernel_name)
                .take_while(|name| {
                    name.starts_with("bpf_prog")
                        || name.starts_with("bpf_trace_run")
                        || name.starts_with("__bpf_trace_")
                })
                .count()
        });
    call_chain.drain(..strip);

    call_chain
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiling::symbols::Symbol;
    use crate::profiling::FrameType;

    fn sym(name: &str, frame_type: FrameType) -> Symbol {
        Symbol {
            name: name.to_string(),
            resolved: true,
            source: None,
            frame_type,
        }
    }

    fn unknown(frame_type: FrameType) -> Symbol {
        Symbol {
            name: String::new(),
            resolved: false,
            source: None,
            frame_type,
        }
    }

    fn frames(symbols: Vec<Symbol>) -> Vec<Rc<str>> {
        symbols
            .into_iter()
            .map(|symbol| symbol.into_frame_string().into())
            .collect()
    }

    fn frames_of<const N: usize>(names: [&str; N]) -> Vec<Rc<str>> {
        names.into_iter().map(Rc::from).collect()
    }

    #[test]
    fn test_cached_profiler_folds_frames() {
        // A default resolver takes every address as a Kernel address
        let mut symbol_resolver = SymbolResolver::default();
        symbol_resolver.add_mmap(-1, 0x1000, 0x1000, 0, "/missing/leaf.ko".to_string());
        symbol_resolver.add_mmap(-1, 0x2000, 0x1000, 0, "/missing/main.ko".to_string());
        let events_file = tempfile::NamedTempFile::new().unwrap();
        let profiler = Profiler::new_with_block_width(0, 1000);
        let mut cached_profiler = CachedProfiler::new("cpu", profiler, Some(events_file.path()));
        let sample = |thread_name, call_chain| PerfSample {
            pid: 7,
            thread_name: Cow::Borrowed(thread_name),
            call_chain,
            samples: vec![(0, 1)],
        };

        // The frames go from the thread name to the leaf
        cached_profiler.add_perf_sample(
            sample("worker 1", vec![0x1000, 0x2000, 0x3000]),
            &mut symbol_resolver,
        );
        cached_profiler.add_perf_sample(sample("t", vec![0x2000]), &mut symbol_resolver);
        drop(cached_profiler);
        assert_eq!(
            std::fs::read_to_string(events_file.path()).unwrap(),
            "0|7|worker_1;[unknown][kallsyms]_[k];[unknown][/missing/main.ko]_[k];\
             [unknown][/missing/leaf.ko]_[k]\n0|7|t;[unknown][/missing/main.ko]_[k]\n"
        );
    }

    #[test]
    fn test_off_cpu_strip_probe_frames() {
        let strip = |call_chain: Vec<Symbol>| -> Vec<String> {
            strip_probe_frames(frames(call_chain))
                .iter()
                .map(|frame| frame.to_string())
                .collect()
        };
        assert_eq!(
            strip(vec![
                unknown(FrameType::Kernel),
                sym("bpf_trace_run4", FrameType::Kernel),
                sym("__bpf_trace_sched_switch", FrameType::Kernel),
                sym("__schedule", FrameType::Kernel),
                sym("schedule", FrameType::Kernel),
                sym("do_nanosleep", FrameType::Kernel),
            ]),
            vec!["do_nanosleep_[k]"]
        );
        assert_eq!(
            strip(vec![
                sym("bpf_prog_6deef7357e7b4530_off_cpu", FrameType::Kernel),
                sym("bpf_trace_run4", FrameType::Kernel),
                sym("__bpf_trace_sched_switch", FrameType::Kernel),
                sym("__schedule", FrameType::Kernel),
                sym("schedule", FrameType::Kernel),
                sym("do_nanosleep", FrameType::Kernel),
            ]),
            vec!["do_nanosleep_[k]"]
        );
        assert_eq!(
            strip(vec![
                sym("bpf_trace_run4", FrameType::Kernel),
                sym("__schedule", FrameType::Kernel),
                sym("preempt_schedule_irq", FrameType::Kernel),
                sym("el1_interrupt", FrameType::Kernel),
            ]),
            vec!["preempt_schedule_irq_[k]", "el1_interrupt_[k]"]
        );
        assert_eq!(
            strip(vec![
                sym("bpf_trace_run4", FrameType::Kernel),
                unknown(FrameType::Kernel),
                sym("schedule", FrameType::Kernel),
            ]),
            vec!["[unknown]_[k]", "schedule_[k]"]
        );
    }

    #[test]
    fn test_off_cpu_strip_probe_frames_only_in_kernel_stack() {
        // A user frame after the Kernel stack is never taken for `schedule`
        let call_chain = frames(vec![
            unknown(FrameType::Kernel),
            sym("__schedule", FrameType::Kernel),
            sym("schedule", FrameType::Native),
        ]);
        assert_eq!(strip_probe_frames(call_chain), frames_of(["schedule"]));
    }

    #[test]
    fn test_cached_profiler_stacks() {
        let mut symbol_resolver = SymbolResolver::default();
        let profiler = Profiler::new_with_block_width(0, 1000);
        let mut cached_profiler = CachedProfiler::new("cpu", profiler, None);
        let mut add_sample = |cached_profiler: &mut CachedProfiler, pid, thread_name| {
            let sample = PerfSample {
                pid,
                thread_name: Cow::Borrowed(thread_name),
                call_chain: vec![0x1000, 0x2000],
                samples: vec![(0, 1)],
            };
            cached_profiler.add_perf_sample(sample, &mut symbol_resolver);
        };
        // The second sample of a stack is added at its cached leaf node
        add_sample(&mut cached_profiler, 7, "worker");
        add_sample(&mut cached_profiler, 7, "worker");
        assert_eq!(cached_profiler.cache_size, 1);
        // The PID and the thread name are part of the stack
        add_sample(&mut cached_profiler, 8, "worker");
        add_sample(&mut cached_profiler, 7, "other");
        assert_eq!(cached_profiler.cache_size, 3);

        // A PID's mapping change drops its stacks, and the Kernel's drops every stack
        cached_profiler.clear_cache(7);
        assert_eq!(cached_profiler.cache_size, 1);
        assert!(!cached_profiler.leaf_node_ids_cache.contains_key(&7));
        cached_profiler.clear_cache(-1);
        assert_eq!(cached_profiler.cache_size, 0);
    }

    #[test]
    fn test_spread_off_cpu() {
        let ns_per_ms: u64 = 1_000_000;
        let spread = |bucket, mid_buckets, head_ns, mid_ns, tail_ns| {
            let key = off_cpu::OffCpuKey {
                pid: 0,
                comm: [0; 16],
                mid_buckets,
                kstack_id: 0,
                ustack_id: 0,
                bucket,
            };
            let value = off_cpu::OffCpuValue {
                switch_in_ns: 0,
                head_ns,
                mid_ns,
                tail_ns,
            };
            spread_off_cpu(&OffCpuEvent { key, value }, 100)
        };
        // 7 stretches over buckets 10-12 merged into 4 entries: 210 / 360 / 150 ms per block.
        assert_eq!(spread(10, 0, 0, 0, 60 * ns_per_ms), vec![(1_000, 60_000)]);
        assert_eq!(
            spread(11, 0, 50 * ns_per_ms, 0, 70 * ns_per_ms),
            vec![(1_000, 50_000), (1_100, 70_000)]
        );
        assert_eq!(
            spread(12, 0, 90 * ns_per_ms, 0, 50 * ns_per_ms),
            vec![(1_100, 90_000), (1_200, 50_000)]
        );
        assert_eq!(
            spread(12, 1, 100 * ns_per_ms, 200 * ns_per_ms, 100 * ns_per_ms),
            vec![(1_000, 100_000), (1_100, 200_000), (1_200, 100_000)]
        );
        // Two middle buckets; each part's sub-microsecond remainder is dropped.
        assert_eq!(
            spread(
                13,
                2,
                90 * ns_per_ms + 700,
                200 * ns_per_ms,
                50 * ns_per_ms + 800
            ),
            vec![
                (1_000, 90_000),
                (1_100, 100_000),
                (1_200, 100_000),
                (1_300, 50_000)
            ]
        );
    }
}
