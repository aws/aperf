// Wrappers callable from C that let Hotline use `MmapResolver` for its per-process MMAP tables.
//
// Safety, for every unsafe function below: `mmaps` must come from `hotline_mmaps_new`, and no
// other `hotline_mmaps_*` call may use it at the same time.

use crate::profiling::symbols::mmap_resolver::MmapResolver;

/// Mirrors `finode_t` in src/profiling/hotline/finode_map.h; keep the fields in sync.
#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Finode {
    maj: u32,
    min: u32,
    ino: u64,
    ino_generation: u64,
}

/// Called once by Hotline. The resolver is never freed; it lives until the Hotline process exits.
#[no_mangle]
pub extern "C" fn hotline_mmaps_new() -> *mut MmapResolver<Finode> {
    Box::into_raw(Box::default())
}

#[no_mangle]
#[allow(clippy::missing_safety_doc)]
pub unsafe extern "C" fn hotline_mmaps_on_mmap(
    mmaps: *mut MmapResolver<Finode>,
    pid: i32,
    start: u64,
    len: u64,
    pgoff: u64,
    finode: Finode,
) {
    (*mmaps).handle_mmap(pid, start, len, pgoff, finode);
}

#[no_mangle]
#[allow(clippy::missing_safety_doc)]
pub unsafe extern "C" fn hotline_mmaps_on_fork(
    mmaps: *mut MmapResolver<Finode>,
    pid: i32,
    ppid: i32,
) {
    (*mmaps).handle_fork(ppid, pid);
}

#[no_mangle]
#[allow(clippy::missing_safety_doc)]
pub unsafe extern "C" fn hotline_mmaps_on_exec(mmaps: *mut MmapResolver<Finode>, pid: i32) {
    (*mmaps).handle_exec(pid);
}

#[no_mangle]
#[allow(clippy::missing_safety_doc)]
pub unsafe extern "C" fn hotline_mmaps_on_exit(
    mmaps: *mut MmapResolver<Finode>,
    pid: i32,
    tid: i32,
) {
    (*mmaps).handle_exit(pid, tid);
}

/// # Safety
/// `finode` and `offset` must be valid for writes.
#[no_mangle]
pub unsafe extern "C" fn hotline_mmaps_resolve(
    mmaps: *const MmapResolver<Finode>,
    pid: i32,
    va: u64,
    finode: *mut Finode,
    offset: *mut u64,
) -> bool {
    match (*mmaps).resolve_addr(pid, va) {
        Some((file_offset, file_id)) => {
            *finode = file_id;
            *offset = file_offset;
            true
        }
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn finode(ino: u64) -> Finode {
        Finode {
            ino,
            ..Default::default()
        }
    }

    unsafe fn resolve(
        mmaps: *const MmapResolver<Finode>,
        pid: i32,
        va: u64,
    ) -> Option<(Finode, u64)> {
        let sentinel = (finode(u64::MAX), u64::MAX);
        let (mut file_id, mut offset) = sentinel;
        if hotline_mmaps_resolve(mmaps, pid, va, &mut file_id, &mut offset) {
            Some((file_id, offset))
        } else {
            assert_eq!((file_id, offset), sentinel);
            None
        }
    }

    #[test]
    fn fork_exec_and_exit_records() {
        unsafe {
            let mmaps = hotline_mmaps_new();
            hotline_mmaps_on_mmap(mmaps, 1, 0x1000, 0x1000, 0, finode(1));

            // FORK of a new thread: no change.
            hotline_mmaps_on_fork(mmaps, 1, 1);
            assert_eq!(resolve(mmaps, 1, 0x1800), Some((finode(1), 0x800)));

            // FORK of a new process: inherits the parent's table.
            hotline_mmaps_on_fork(mmaps, 2, 1);
            assert_eq!(resolve(mmaps, 2, 0x1800), Some((finode(1), 0x800)));

            // FORK onto a pid with a stale table (pid reuse): the parent's table replaces it.
            hotline_mmaps_on_mmap(mmaps, 3, 0x5000, 0x1000, 0, finode(3));
            hotline_mmaps_on_fork(mmaps, 3, 1);
            assert_eq!(resolve(mmaps, 3, 0x1800), Some((finode(1), 0x800)));
            assert_eq!(resolve(mmaps, 3, 0x5800), None);

            // Exec: drops the table, the parent's table is unaffected.
            hotline_mmaps_on_exec(mmaps, 3);
            assert_eq!(resolve(mmaps, 3, 0x1800), None);
            assert_eq!(resolve(mmaps, 1, 0x1800), Some((finode(1), 0x800)));

            // EXIT of a non-main thread: keeps the table.
            hotline_mmaps_on_exit(mmaps, 2, 5);
            assert_eq!(resolve(mmaps, 2, 0x1800), Some((finode(1), 0x800)));

            // EXIT of the main thread: drops the table, the parent's table is unaffected.
            hotline_mmaps_on_exit(mmaps, 2, 2);
            assert_eq!(resolve(mmaps, 2, 0x1800), None);
            assert_eq!(resolve(mmaps, 1, 0x1800), Some((finode(1), 0x800)));

            drop(Box::from_raw(mmaps));
        }
    }
}
