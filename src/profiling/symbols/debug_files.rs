//! Separate debug files for stripped binaries: looked up by build-id in /usr/lib/debug/.build-id.

use log::debug;
use object::{Object, ReadCache};
use std::fs::File;
use std::path::Path;

/// Finds the binary's separate debug file by build-id. The file must be at
/// `<debug_file_dir>/.build-id/<first byte>/<other bytes>.debug` and must carry the binary's
/// build-id. Returns the debug file in a `ReadCache` so only the parts later parsed from it are
/// read (not the whole file).
pub fn find_debug_file(build_id: &[u8], debug_file_dir: &Path) -> Option<ReadCache<File>> {
    let (first, rest) = build_id.split_first()?;
    let rest: String = rest.iter().map(|byte| format!("{byte:02x}")).collect();
    let path = debug_file_dir
        .join(".build-id")
        .join(format!("{first:02x}"))
        .join(format!("{rest}.debug"));
    let debug_file = ReadCache::new(File::open(&path).ok()?);
    let debug_build_id = object::File::parse(&debug_file)
        .ok()
        .and_then(|debug_elf| debug_elf.build_id().ok().flatten());
    if debug_build_id != Some(build_id) {
        debug!(
            "Ignoring debug file {}: its build-id does not match",
            path.display()
        );
        return None;
    }
    Some(debug_file)
}
