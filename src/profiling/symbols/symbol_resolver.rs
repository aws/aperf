use crate::profiling::symbols::elf_build_ids::ElfBuildIds;
use crate::profiling::symbols::elf_symbols::ElfSymbols;
use crate::profiling::symbols::jit_symbols::JitSymbols;
use crate::profiling::symbols::kernel_symbols::KernelSymbols;
use crate::profiling::symbols::mmap_resolver::MmapResolver;
use crate::profiling::symbols::vdso_symbols::read_vdso_elf_data;
use crate::profiling::symbols::{SourceLocation, Symbol, DEBUG_FILE_DIR, VDSO_ELF_FILE_PATH};
use crate::profiling::FrameType;
use log::{debug, error, warn};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::rc::Rc;

/// The most frames `SymbolResolver::frame_cache` holds before it is cleared.
const MAX_CACHED_FRAMES: usize = 1_000_000;

#[derive(Default)]
pub struct SymbolResolver {
    /// Store and resolve an instruction address into a file offset within an ELF file.
    mmap_resolver: MmapResolver<String>,
    /// Cache the list of PIDs that have MMAP-ed a file path. It is used during the fallback of
    /// reading the file from a process's root file system exposed by the Kernel.
    file_path_pids_cache: HashMap<String, HashSet<i32>>,
    /// Store all ELF files' Build-IDs to help locate the original ELF file.
    elf_build_ids: ElfBuildIds,
    /// All ELF symbol tables mapped to ELF file paths.
    elf_symbol_tables: HashMap<String, ElfSymbols>,
    /// All JIT symbol tables mapped to PIDs.
    jit_symbol_tables: HashMap<i32, JitSymbols>,
    /// All Kernel symbols.
    kernel_symbols: KernelSymbols,
    /// The start of kernel space, used to distinguish Kernel instructions from userspace instructions.
    kernel_space_start_address: u64,
    /// Whether to create the frame unwinder to support leaf frame recovery.
    support_leaf_caller_recovery: bool,
    /// Whether to support resolving a file offset to its source file and line.
    support_source_lines: bool,
    /// The frame names of resolved addresses by PID (-1 for Kernel addresses), dropped when the
    /// PID's mappings change or it exits.
    frame_cache: foldhash::HashMap<i32, foldhash::HashMap<u64, Rc<str>>>,
    /// The cache size.
    num_cached_frames: usize,
    /// One shared copy of each frame name resolved so far.
    frame_names: foldhash::HashSet<Rc<str>>,
}

impl SymbolResolver {
    /// Initialize the Symbol Resolver for a specific architecture.
    pub fn for_arch(arch: &str) -> Self {
        let mut symbol_resolver = Self::default();

        // Expect string values from uname -m.
        let arch = arch.to_lowercase();
        if arch == "aarch64" || arch == "arm64" {
            // https://www.kernel.org/doc/html/next/arm64/memory.html
            symbol_resolver.kernel_space_start_address = 0xffff_0000_0000_0000;
            symbol_resolver.support_leaf_caller_recovery = true;
        } else if arch == "x86_64" {
            // https://www.kernel.org/doc/Documentation/x86/x86_64/mm.txt
            symbol_resolver.kernel_space_start_address = 0xffff_8000_0000_0000;
            symbol_resolver.support_leaf_caller_recovery = false;
        } else {
            warn!("Unrecognized arch value when creating Symbol Resolver: {arch}");
            symbol_resolver.kernel_space_start_address = 0xffff_0000_0000_0000;
            symbol_resolver.support_leaf_caller_recovery = false;
        }

        // Parse /proc/kallsyms and create the Kernel Symbol table.
        match KernelSymbols::from_kallsyms() {
            Ok(kernel_symbols) => symbol_resolver.kernel_symbols = kernel_symbols,
            Err(e) => error!(
                "Failed to parse Kernel symbols from /proc/kallsyms: {:?}",
                e
            ),
        }

        symbol_resolver
    }

    /// Support resolving a file offset to its source file and line.
    pub fn with_source_line_support(mut self) -> Self {
        self.support_source_lines = true;
        self
    }

    /// Whether the resolver supports leaf frame recovery.
    pub fn support_leaf_caller_recovery(&self) -> bool {
        self.support_leaf_caller_recovery
    }

    /// Store an MMAP event to be used for future symbol resolutions.
    pub fn add_mmap(
        &mut self,
        pid: i32,
        start_addr: u64,
        len: u64,
        page_offset: u64,
        filename: String,
    ) {
        self.drop_cached_frames(pid);

        if pid == -1 {
            self.mmap_resolver
                .handle_kernel_mmap(start_addr, len, page_offset, filename)
        } else {
            self.file_path_pids_cache
                .entry(filename.clone())
                .or_insert_with(|| HashSet::new())
                .insert(pid);

            self.mmap_resolver
                .handle_mmap(pid, start_addr, len, page_offset, filename);
        }
    }

    /// Retrieves the list of PIDs that have MMAP-ed the file path.
    fn get_file_path_pids(&self, file_path: &str) -> Vec<i32> {
        self.file_path_pids_cache
            .get(file_path)
            .map(|pids| pids.into_iter().map(|pid| *pid).collect())
            .unwrap_or(Vec::new())
    }

    /// Update the MMAP table when a process is forked - its parent's MMAP tables
    /// should be inherited, until the process is exec'd and receives its own MMAP events.
    pub fn handle_forked_process_mmap(&mut self, ppid: i32, pid: i32) {
        self.mmap_resolver.handle_fork(ppid, pid);
        self.jit_symbol_tables.remove(&pid);
        self.drop_cached_frames(pid);
    }

    /// Handle the case where a process execs - its previous address space and JIT
    /// symbols no longer apply to the new image.
    pub fn handle_exec(&mut self, pid: i32) {
        self.mmap_resolver.handle_exec(pid);
        self.jit_symbol_tables.remove(&pid);
        self.drop_cached_frames(pid);
    }

    /// Handle the case where a process's main thread exits.
    pub fn handle_exit(&mut self, pid: i32) {
        self.drop_cached_frames(pid);
        // After the main thread exits, other threads might still be running, so we keep its
        // mmap entries to be able to resolve later samples.
    }

    /// Drop a PID's cached frames.
    fn drop_cached_frames(&mut self, pid: i32) {
        if let Some(frames) = self.frame_cache.remove(&pid) {
            self.num_cached_frames -= frames.len();
        }
    }

    /// Store a pair of ELF file path and its Build-ID, to help search for the original build
    /// of the ELF file.
    pub fn add_build_id(&mut self, elf_file_path: &str, build_id: &[u8]) {
        self.elf_build_ids.add_build_id(elf_file_path, build_id)
    }

    /// Resolve an instruction address of a PID into its frame name.
    pub fn resolve(&mut self, pid: i32, addr: u64) -> Rc<str> {
        let pid = if addr >= self.kernel_space_start_address {
            -1
        } else {
            pid
        };

        if let Some(frame) = self
            .frame_cache
            .get(&pid)
            .and_then(|frames| frames.get(&addr))
        {
            return frame.clone();
        }

        let frame_name_string = self.resolve_addr(pid, addr).into_frame_string();
        // Use a shared copy for all frame names.
        let frame_name = match self.frame_names.get(frame_name_string.as_str()) {
            Some(frame) => frame.clone(),
            None => {
                let frame = Rc::<str>::from(frame_name_string);
                self.frame_names.insert(frame.clone());
                frame
            }
        };
        if self.num_cached_frames >= MAX_CACHED_FRAMES {
            self.frame_cache.clear();
            self.num_cached_frames = 0;
        }
        self.frame_cache
            .entry(pid)
            .or_default()
            .insert(addr, frame_name.clone());
        self.num_cached_frames += 1;

        frame_name
    }

    /// Resolve an instruction address of a PID into a symbol.
    fn resolve_addr(&mut self, pid: i32, addr: u64) -> Symbol {
        if addr >= self.kernel_space_start_address {
            self.resolve_kernel_addr(addr)
        } else {
            self.resolve_userspace_addr(pid, addr)
        }
    }

    /// Resolve a kernel instruction address through the following steps:
    /// 1. Attempt to resolve the address directly using the Kernel symbol table (built from /proc/kallsyms).
    /// 2. If the resolution failed, try to translate the address into file offset and ELF file
    ///    through Kernel MMAP entries, and then resolve it using ELF symbol table.
    fn resolve_kernel_addr(&mut self, addr: u64) -> Symbol {
        if let Some(symbol_name) = self.kernel_symbols.resolve(addr) {
            return Symbol {
                name: symbol_name,
                resolved: true,
                source: None,
                frame_type: FrameType::Kernel,
            };
        }

        self.resolve_by_elf_symbols(-1, addr)
    }

    /// Resolve an userspace instruction address through the following steps:
    /// 1. Translating the address into file offset and ELF file through MMAP entries.
    /// 2. Resolve the file offset into symbol through the symbol table built from the ELF file.
    /// 3. If the MMAP translation or ELF symbol resolution failed, resolve the address
    ///    directly using the JIT symbol table.
    fn resolve_userspace_addr(&mut self, pid: i32, addr: u64) -> Symbol {
        let elf_symbol = self.resolve_by_elf_symbols(pid, addr);

        if elf_symbol.resolved {
            return elf_symbol;
        }

        let jit_symbol = self.resolve_by_jit_symbols(pid, addr);

        if jit_symbol.resolved {
            jit_symbol
        } else {
            // If the symbol also cannot be resolved through JIT, return
            // the ELF resolution result, which might contain ELF file info
            // if MMAP entry exists for the address.
            elf_symbol
        }
    }

    fn resolve_by_jit_symbols(&mut self, pid: i32, addr: u64) -> Symbol {
        // Still insert a dummy symbol table in case it could not be built, so that
        // the resolver does not attempt to keep rebuilding the symbol table.
        let symbol_name = self
            .jit_symbol_tables
            .entry(pid)
            .or_insert_with(|| JitSymbols::from_perf_map(pid).unwrap_or_default())
            .resolve(addr);

        let (name, resolved, source, frame_type) = match symbol_name {
            Some(symbol_name) => (symbol_name, true, None, FrameType::Jit),
            None => (String::default(), false, None, FrameType::default()),
        };

        Symbol {
            name,
            resolved,
            source,
            frame_type,
        }
    }

    fn resolve_by_elf_symbols(&mut self, pid: i32, addr: u64) -> Symbol {
        let mmap_entry = if pid < 0 {
            self.mmap_resolver.resolve_kernel_addr(addr)
        } else {
            self.mmap_resolver.resolve_addr(pid, addr)
        };

        let (file_offset, elf_file_path) = match mmap_entry {
            Some(mmap_entry) => mmap_entry,
            None => {
                let source = if pid < 0 {
                    Some(("kallsyms".to_string(), addr))
                } else {
                    None
                };
                let frame_type = if pid < 0 {
                    FrameType::Kernel
                } else {
                    FrameType::default()
                };
                return Symbol {
                    name: String::new(),
                    resolved: false,
                    source,
                    frame_type,
                };
            }
        };
        self.resolve_file_offset(pid, elf_file_path, file_offset)
    }

    /// Resolve a file offset in an ELF file to its symbol.
    fn resolve_file_offset(&mut self, pid: i32, elf_file_path: String, file_offset: u64) -> Symbol {
        let frame_type = if elf_file_path == VDSO_ELF_FILE_PATH {
            FrameType::Vdso
        } else if pid < 0 {
            FrameType::Kernel
        } else {
            FrameType::default()
        };

        self.lazy_load_elf_file(pid, &elf_file_path);

        let symbol_name = self
            .elf_symbol_tables
            .get(&elf_file_path)
            .and_then(|elf_symbol_table| elf_symbol_table.resolve(file_offset));
        let resolved = symbol_name.is_some();

        Symbol {
            name: symbol_name.unwrap_or_default(),
            resolved,
            source: Some((elf_file_path, file_offset)),
            frame_type,
        }
    }

    /// Resolve a file offset in an ELF file to its source file and line.
    pub fn resolve_location(
        &mut self,
        pid: i32,
        elf_file_path: &str,
        file_offset: u64,
    ) -> Option<SourceLocation> {
        self.lazy_load_elf_file(pid, elf_file_path);

        self.elf_symbol_tables
            .get(elf_file_path)?
            .resolve_location(file_offset)
    }

    /// Attempt to load the data of an ELF file and use it to build the ELF symbol table.
    fn lazy_load_elf_file(&mut self, pid: i32, elf_file_path: &str) {
        if self.elf_symbol_tables.contains_key(elf_file_path) {
            return;
        }

        let load_elf_file_data = || -> Option<Vec<u8>> {
            // First try to find the original build of the ELF file using the Build-ID - they ensure
            // that the instruction address, MMAP entries, and symbol tables all refer to the same ELF file.
            if let Some(original_elf_file_path) =
                self.elf_build_ids.find_original_elf_file(elf_file_path)
            {
                if let Ok(data) = fs::read(&original_elf_file_path) {
                    return Some(data);
                }
            }
            // If dealing with VDSO symbols, load them from APerf's memory - all processes
            // running on the same Kernel share the same VDSO symbol table.
            if elf_file_path == VDSO_ELF_FILE_PATH {
                return read_vdso_elf_data();
            }
            // If failed to find the original ELF file using the Build-ID, attempt to read
            // the ELF file path directly, if its Build-ID still matches.
            if let Ok(data) = fs::read(elf_file_path) {
                if self.elf_build_ids.matches_build_id(elf_file_path, &data) {
                    return Some(data);
                }
            }
            // Fall back to the process's FS mount exposed by the kernel /proc/<pid>/root/<path>
            // Caveats: the process needs to be owned by the same user who ran APerf, or sudo is
            // required. Also, the path will not exist anymore if the process has exited.
            if pid > 0 {
                let process_fs_path = format!("/proc/{}/root{}", pid, elf_file_path);
                // If this path can be read, by this point we've tried all possibilities of finding
                // the elf file for the pid. If the build id still does not match, there's no point
                // continuing to check its siblings below, as at best we'll just read again one of
                // the files found above.
                if let Ok(data) = fs::read(&process_fs_path) {
                    return self
                        .elf_build_ids
                        .matches_build_id(elf_file_path, &data)
                        .then_some(data);
                }

                // In case the process has exited, retrieve the list of PIDs that have MMAP-ed
                // this file path and access through their file system, in case one of them is
                // still running.
                for sibling_pid in self.get_file_path_pids(elf_file_path) {
                    if sibling_pid != pid {
                        let sibling_process_fs_path =
                            format!("/proc/{}/root{}", sibling_pid, elf_file_path);
                        if let Ok(data) = fs::read(&sibling_process_fs_path) {
                            return self
                                .elf_build_ids
                                .matches_build_id(elf_file_path, &data)
                                .then_some(data);
                        }
                    }
                }
            }
            // Could not find or open the ELF file.
            None
        };

        if let Some(elf_data) = load_elf_file_data() {
            self.elf_symbol_tables.insert(
                elf_file_path.to_string(),
                ElfSymbols::from_elf_data(
                    &elf_data,
                    self.support_leaf_caller_recovery,
                    self.support_source_lines,
                    Path::new(DEBUG_FILE_DIR),
                )
                .unwrap_or_else(|error| {
                    debug!(
                        "Failed to build ELF symbol table for file {elf_file_path}: {:?}",
                        error
                    );
                    // Still insert a dummy symbol table in case it could not be built, so that
                    // the resolver does not attempt to keep rebuilding the symbol table.
                    ElfSymbols::default()
                }),
            );
        } else {
            // Same reasoning as above - we only attempt to build the tables once.
            self.elf_symbol_tables
                .insert(elf_file_path.to_string(), ElfSymbols::default());
        }
    }

    pub fn recover_leaf_frame_caller(
        &mut self,
        pid: i32,
        leaf_addr: u64,
        lr: u64,
        fp: Option<u64>,
        sp: Option<u64>,
    ) -> Option<u64> {
        let (leaf_file_offset, elf_file_path) =
            match self.mmap_resolver.resolve_addr(pid, leaf_addr) {
                Some(resolved_mmap) => resolved_mmap,
                None => return None,
            };

        self.lazy_load_elf_file(pid, &elf_file_path);

        self.elf_symbol_tables
            .get(&elf_file_path)
            .and_then(|elf_symbol_table| {
                elf_symbol_table.recover_leaf_frame_caller(leaf_file_offset, lr, fp, sp)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_resolve_drops_cached_frames_when_mappings_change() {
        let mut symbol_resolver = SymbolResolver {
            kernel_space_start_address: 0xffff_0000_0000_0000,
            ..Default::default()
        };
        assert_eq!(&*symbol_resolver.resolve(7, 0x1000), "[unknown]");

        // The new mapping of the address replaces the cached frame
        symbol_resolver.add_mmap(7, 0x1000, 0x1000, 0, "/missing/lib.so".to_string());
        assert_eq!(
            &*symbol_resolver.resolve(7, 0x1000),
            "[unknown][/missing/lib.so]"
        );
        symbol_resolver.handle_exec(7);
        assert_eq!(&*symbol_resolver.resolve(7, 0x1000), "[unknown]");

        // A forked process gets its parent's mappings in place of its cached frames
        symbol_resolver.add_mmap(3, 0x1000, 0x1000, 0, "/missing/parent.so".to_string());
        symbol_resolver.handle_forked_process_mmap(3, 7);
        assert_eq!(
            &*symbol_resolver.resolve(7, 0x1000),
            "[unknown][/missing/parent.so]"
        );
        symbol_resolver.handle_exit(7);
        assert!(!symbol_resolver.frame_cache.contains_key(&7));

        // Every process shares the frames of Kernel addresses, and identical names one copy
        let kernel_frame = symbol_resolver.resolve(7, 0xffff_0000_0000_1000);
        assert!(Rc::ptr_eq(
            &kernel_frame,
            &symbol_resolver.resolve(8, 0xffff_0000_0000_1000)
        ));
        assert!(!symbol_resolver.frame_cache.contains_key(&8));
        assert!(Rc::ptr_eq(
            &symbol_resolver.resolve(8, 0x2000),
            &symbol_resolver.resolve(9, 0x3000)
        ));
    }

    #[test]
    fn test_resolve_clears_full_frame_cache() {
        let mut symbol_resolver = SymbolResolver {
            kernel_space_start_address: 0xffff_0000_0000_0000,
            ..Default::default()
        };
        // Only new frames count
        symbol_resolver.resolve(7, 0x1000);
        symbol_resolver.resolve(7, 0x1000);
        assert_eq!(symbol_resolver.num_cached_frames, 1);

        // Dropped frames no longer count
        symbol_resolver.resolve(8, 0x2000);
        symbol_resolver.handle_exit(8);
        assert_eq!(symbol_resolver.num_cached_frames, 1);

        // A new frame clears the full cache before it is added
        symbol_resolver.num_cached_frames = MAX_CACHED_FRAMES;
        symbol_resolver.resolve(8, 0x2000);
        assert!(!symbol_resolver.frame_cache.contains_key(&7));
        assert_eq!(symbol_resolver.frame_cache[&8].len(), 1);
        assert_eq!(symbol_resolver.num_cached_frames, 1);
    }
}
