pub mod irq_time;
pub mod preconditions;

use anyhow::{anyhow, bail, Context, Result};
use aya::maps::{Map, MapData, MapError, PerCpuArray};
use aya::programs::{BtfTracePoint, FEntry, FExit, Iter, KProbe, Program};
use aya::{Btf, Ebpf, EbpfLoader};
use log::{debug, warn};
use std::cell::RefCell;
use std::collections::HashMap;
use std::fs::File;
use std::sync::OnceLock;

/// An eBPF program's APERF_RUN_NS map (`programs/aperf_run_time.h`), where its functions add the
/// ns they run, per CPU.
struct AperfRunNsMap {
    program_name: String,
    map: PerCpuArray<MapData, u64>,
    /// The sum over CPUs at the last successful read, to ensure the sums never go down,
    /// even when map read failed.
    last_ns: u64,
}

thread_local! {
    /// The AperfRunNsMap of every created eBPF program.
    static APERF_RUN_NS_MAPS: RefCell<Vec<AperfRunNsMap>> = const { RefCell::new(Vec::new()) };
}

/// Get the run time in ns of every eBPF program by program name, summed over CPUs and programs
/// under the same name.
pub fn program_run_time_ns() -> HashMap<String, u64> {
    APERF_RUN_NS_MAPS.with_borrow_mut(|run_ns_maps| {
        let mut run_time_ns = HashMap::new();
        for run_ns_map in run_ns_maps.iter_mut() {
            match run_ns_map.map.get(&0, 0) {
                Ok(values) => run_ns_map.last_ns = values.iter().sum(),
                Err(e) => warn!(
                    "Cannot read the BPF run time of {}: {e}",
                    run_ns_map.program_name
                ),
            }
            *run_time_ns
                .entry(run_ns_map.program_name.clone())
                .or_default() += run_ns_map.last_ns;
        }
        run_time_ns
    })
}

/// In build.rs, we collect all program names from ebpf/programs/<program_name>.bpf.c and invoke
/// the macro to map them to compiled bytes (through creating an intermediate ebpf_program_objects.rs
/// file and including it below).
macro_rules! embed_ebpf_programs {
    ($($program_name:literal),+) => {
        fn ebpf_program_object(program_name: &str) -> Option<&'static [u8]> {
            match program_name {
                $($program_name => Some(::aya::include_bytes_aligned!(concat!(
                    env!("OUT_DIR"),
                    "/",
                    $program_name,
                    ".bpf.o"
                ))),)+
                _ => None,
            }
        }
    };
}
include!(concat!(env!("OUT_DIR"), "/ebpf_program_objects.rs"));

macro_rules! global_values {
    ($($variant:ident($ty:ty)),+) => {
        #[derive(Debug, Clone, Copy)]
        pub enum GlobalValue {
            $($variant($ty),)+
        }

        $(impl From<$ty> for GlobalValue {
            fn from(value: $ty) -> Self {
                Self::$variant(value)
            }
        })+

        impl GlobalValue {
            /// Set the global variable to this value, and `create` fails if the variable name
            /// does not exist or its size differs from the value.
            fn override_global<'a>(&'a self, loader: &mut EbpfLoader<'a>, name: &'a str) {
                match self {
                    $(Self::$variant(value) => loader.override_global(name, value, true),)+
                };
            }
        }
    };
}
// Register all possible types of global values here.
global_values!(U32(u32), U64(u64));

/// The wrapper around aya's Ebpf struct. It should be the only way APerf data creates,
/// loads, and starts eBPF programs.
#[derive(Debug)]
pub struct EbpfProgram {
    program_name: String,
    ebpf: Option<Ebpf>,
    /// The global overrides as (name, value), applied by `create`.
    globals: Vec<(String, GlobalValue)>,
    /// The kernel function of each loaded kprobe function, which kprobes take at attach.
    kprobe_kernel_fns: HashMap<String, String>,
}

impl EbpfProgram {
    /// Build an eBPF program from ebpf/programs/<program_name>.bpf.c.
    pub fn from_file(program_name: &str) -> Self {
        Self {
            program_name: program_name.to_string(),
            globals: Vec::new(),
            ebpf: None,
            kprobe_kernel_fns: HashMap::new(),
        }
    }

    /// Set the `const volatile` global under name to value. Call before `create`.
    pub fn override_global(mut self, name: &str, value: impl Into<GlobalValue>) -> Self {
        debug_assert!(self.ebpf.is_none(), "{name} overridden after create");
        self.globals.push((name.to_string(), value.into()));
        self
    }

    /// Create the aya Ebpf struct, which
    /// - parses the .o ELF file and finds all functions
    /// - applies the globals
    /// - fixes field positions using BTF
    /// - creates the maps in the kernel
    /// - registers the bpf run time if applies
    pub fn create(mut self) -> Result<Self> {
        let object = ebpf_program_object(&self.program_name).ok_or_else(|| {
            anyhow!(
                "no eBPF program file ebpf/programs/{}.bpf.c",
                self.program_name
            )
        })?;

        let mut loader = EbpfLoader::new();

        for (name, value) in &self.globals {
            value.override_global(&mut loader, name);
        }

        let ebpf = loader
            .load(object)
            .with_context(|| format!("cannot open eBPF object {}", self.program_name))?;
        self.ebpf = Some(ebpf);
        self.register_run_time();

        Ok(self)
    }

    // Each of the below function loads hands the function bytecode to the kernel verifier and
    // gets an fd back. A loaded function does not run yet.

    pub fn load_btf_tracepoint_function(
        &mut self,
        function_name: &str,
        tracepoint: &str,
    ) -> Result<()> {
        let btf = Self::kernel_btf()?;
        let function: &mut BtfTracePoint = self.function(function_name)?.try_into()?;
        function
            .load(tracepoint, btf)
            .with_context(|| format!("cannot load {function_name} on tracepoint {tracepoint}"))
    }

    pub fn load_fentry_function(&mut self, function_name: &str, kernel_fn: &str) -> Result<()> {
        let btf = Self::kernel_btf()?;
        let function: &mut FEntry = self.function(function_name)?.try_into()?;
        function
            .load(kernel_fn, btf)
            .with_context(|| format!("cannot load {function_name} on {kernel_fn}"))
    }

    pub fn load_fexit_function(&mut self, function_name: &str, kernel_fn: &str) -> Result<()> {
        let btf = Self::kernel_btf()?;
        let function: &mut FExit = self.function(function_name)?.try_into()?;
        function
            .load(kernel_fn, btf)
            .with_context(|| format!("cannot load {function_name} on {kernel_fn}"))
    }

    pub fn load_kprobe_function(&mut self, function_name: &str, kernel_fn: &str) -> Result<()> {
        let function: &mut KProbe = self.function(function_name)?.try_into()?;
        function
            .load()
            .with_context(|| format!("cannot load {function_name}"))?;
        // Kprobes take their kernel function at attach, so save it for later.
        self.kprobe_kernel_fns
            .insert(function_name.to_string(), kernel_fn.to_string());
        Ok(())
    }

    pub fn load_iter_function(&mut self, function_name: &str, iter_target: &str) -> Result<()> {
        let btf = Self::kernel_btf()?;
        let function: &mut Iter = self.function(function_name)?.try_into()?;
        function
            .load(iter_target, btf)
            .with_context(|| format!("cannot load {function_name} as a {iter_target} iterator"))
    }

    /// Attach the loaded function, which connects it to an event. The connection returns a link fd,
    /// and the function runs until the connection is closed (through unload_function or dropping the struct).
    pub fn attach_function(&mut self, function_name: &str) -> Result<()> {
        let kprobe_kernel_fn = self.kprobe_kernel_fns.get(function_name).cloned();
        let attached = match self.function(function_name)? {
            Program::BtfTracePoint(function) => function.attach().map(|_| ()),
            Program::FEntry(function) => function.attach().map(|_| ()),
            Program::FExit(function) => function.attach().map(|_| ()),
            Program::KProbe(function) => match kprobe_kernel_fn {
                Some(kernel_fn) => function.attach(kernel_fn, 0).map(|_| ()),
                None => bail!("{function_name} was not loaded"),
            },
            // Iterator program is attached by each get_iter call.
            Program::Iter(_) => Ok(()),
            _ => bail!("{function_name} is of a program type APerf does not use"),
        };
        attached.with_context(|| format!("cannot attach {function_name}"))
    }

    /// Detach and unload a function, while the maps stay readable.
    pub fn unload_function(&mut self, function_name: &str) -> Result<()> {
        let unloaded = match self.function(function_name)? {
            Program::BtfTracePoint(function) => function.unload(),
            Program::FEntry(function) => function.unload(),
            Program::FExit(function) => function.unload(),
            Program::KProbe(function) => function.unload(),
            Program::Iter(function) => function.unload(),
            _ => bail!("{function_name} is of a program type APerf does not use"),
        };
        unloaded.with_context(|| format!("cannot unload {function_name}"))
    }

    // The below map getters retrieve a map defined in the eBPF program and convert it into type M.

    pub fn get_map<'a, M>(&'a self, map_name: &str) -> Result<M>
    where
        M: TryFrom<&'a Map, Error = MapError>,
    {
        let map = self.ebpf.as_ref().and_then(|ebpf| ebpf.map(map_name));
        let map =
            map.ok_or_else(|| anyhow!("no map {map_name} in eBPF object {}", self.program_name))?;
        M::try_from(map).with_context(|| format!("map {map_name} is not of the requested type"))
    }

    pub fn get_map_mut<'a, M>(&'a mut self, map_name: &str) -> Result<M>
    where
        M: TryFrom<&'a mut Map, Error = MapError>,
    {
        let map = self.ebpf.as_mut().and_then(|ebpf| ebpf.map_mut(map_name));
        let map =
            map.ok_or_else(|| anyhow!("no map {map_name} in eBPF object {}", self.program_name))?;
        M::try_from(map).with_context(|| format!("map {map_name} is not of the requested type"))
    }

    /// A file whose reads run the loaded iterator function on each object it iterates and
    /// return what it writes. Each call starts a new pass.
    pub fn get_iter(&mut self, function_name: &str) -> Result<File> {
        let function: &mut Iter = self.function(function_name)?.try_into()?;
        let link = function
            .attach()
            .with_context(|| format!("cannot attach {function_name}"))?;
        let iter = function.take_link(link)?.into_file();
        iter.with_context(|| format!("cannot create an iterator of {function_name}"))
    }

    /// Get the function defined in the eBPF program.
    fn function(&mut self, function_name: &str) -> Result<&mut Program> {
        let function = self
            .ebpf
            .as_mut()
            .and_then(|ebpf| ebpf.program_mut(function_name));
        function.ok_or_else(|| {
            anyhow!(
                "no function {function_name} in eBPF object {}",
                self.program_name
            )
        })
    }

    /// The running kernel's BTF, parsed once.
    fn kernel_btf() -> Result<&'static Btf> {
        static KERNEL_BTF: OnceLock<Result<Btf, String>> = OnceLock::new();
        KERNEL_BTF
            .get_or_init(|| Btf::from_sys_fs().map_err(|e| e.to_string()))
            .as_ref()
            .map_err(|e| anyhow!("kernel BTF unavailable: {e}"))
    }

    /// Register this program's APERF_RUN_NS map to record its run time and report in aperf stats.
    fn register_run_time(&mut self) {
        let Some(map) = self
            .ebpf
            .as_mut()
            .and_then(|ebpf| ebpf.take_map("APERF_RUN_NS"))
        else {
            return;
        };
        match PerCpuArray::try_from(map) {
            Ok(map) => APERF_RUN_NS_MAPS.with_borrow_mut(|run_ns_maps| {
                run_ns_maps.push(AperfRunNsMap {
                    program_name: self.program_name.clone(),
                    map,
                    last_ns: 0,
                })
            }),
            Err(e) => debug!("Not counting the run time of {}: {e:#}", self.program_name),
        }
    }
}
