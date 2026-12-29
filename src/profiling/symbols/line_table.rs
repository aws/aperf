use crate::profiling::symbols::SourceLocation;
use anyhow::Result;
use gimli::{AbbreviationsCacheStrategy, EndianRcSlice, LittleEndian, SectionId};
use log::debug;
use object::{Object, ObjectSection, ReadRef};
use std::rc::Rc;

/// Maps addresses to source files and lines, using an ELF file's DWARF.
pub struct LineTable {
    context: addr2line::Context<EndianRcSlice<LittleEndian>>,
}

impl LineTable {
    /// Build the line table from the DWARF of an ELF file.
    pub fn from_elf<'data, R: ReadRef<'data>>(elf_obj: &object::File<'data, R>) -> Result<Self> {
        let mut dwarf = gimli::Dwarf::load(|section_id| -> Result<_> {
            let section = match section_id {
                // addr2line doesn't read these, so skip them to save memory
                SectionId::DebugLoc
                | SectionId::DebugLocLists
                | SectionId::DebugMacinfo
                | SectionId::DebugMacro
                | SectionId::DebugNames
                | SectionId::DebugTypes => None,
                _ => elf_obj.section_by_name(section_id.name()),
            };
            let data = match section {
                Some(section) => Rc::from(section.uncompressed_data()?),
                None => Rc::default(),
            };
            Ok(EndianRcSlice::new(data, LittleEndian))
        })?;
        // Units often share abbreviations, so parse the shared ones only once.
        dwarf.populate_abbreviations_cache(AbbreviationsCacheStrategy::Duplicates);
        let context = addr2line::Context::from_dwarf(dwarf)?;
        Ok(LineTable { context })
    }

    /// Resolve a p_vaddr into its source file and line.
    pub fn resolve(&self, p_vaddr: u64) -> Option<SourceLocation> {
        match self.context.find_location(p_vaddr) {
            Ok(location) => {
                let location = location?;
                Some(SourceLocation {
                    file: location.file?.to_string(),
                    line: location.line.unwrap_or(0),
                })
            }
            Err(error) => {
                debug!("Failed to resolve the source line of {p_vaddr:#x}: {error}");
                None
            }
        }
    }
}
