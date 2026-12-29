use super::{CodeCategory, CodeEntry};

mod authoring;
mod boundary;
mod core;
mod execution;

const fn active_code_entry(
    symbolic: &'static str,
    numeric: u16,
    category: CodeCategory,
) -> CodeEntry {
    CodeEntry {
        symbolic,
        numeric,
        category,
        deprecated: false,
    }
}

// Keep the original iteration order, including late allocations in earlier ranges.
const SECTIONS: &[&[CodeEntry]] = &[
    authoring::ENTRIES,
    execution::ENTRIES,
    boundary::ENTRIES,
    core::ENTRIES,
];

const fn entry_count(mut sections: &[&[CodeEntry]]) -> usize {
    let mut count = 0usize;
    while let Some((section, rest)) = sections.split_first() {
        count = count.saturating_add(section.len());
        sections = rest;
    }
    count
}

// Assemble once at compile time. Callers still see one contiguous constant slice.
const COUNT: usize = entry_count(SECTIONS);
pub(super) const ENTRIES: &[CodeEntry] = &{
    let mut entries = [authoring::DUPLICATE_KEY; COUNT];
    let mut remaining = entries.as_mut_slice();
    let mut sections = SECTIONS;
    while let Some((section, rest)) = sections.split_first() {
        let (target, tail) = remaining.split_at_mut(section.len());
        target.copy_from_slice(section);
        remaining = tail;
        sections = rest;
    }
    entries
};

pub(super) const fn numeric_entry(numeric: u16) -> Option<&'static CodeEntry> {
    let mut entries = super::CODE_REGISTRY;
    while let [entry, rest @ ..] = entries {
        if entry.numeric == numeric {
            return Some(entry);
        }
        entries = rest;
    }
    None
}
