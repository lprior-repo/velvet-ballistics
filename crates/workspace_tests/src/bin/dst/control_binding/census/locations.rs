use super::scan;
use std::collections::BTreeMap;
use syn::visit::Visit;

// Even definitions excluded from the production census can share an FN line.
#[derive(Default)]
struct SignatureCounts(BTreeMap<usize, usize>);

impl<'ast> Visit<'ast> for SignatureCounts {
    fn visit_signature(&mut self, sig: &'ast syn::Signature) {
        // Only a count of one is eligible; any collision stays ambiguous.
        let count = self.0.entry(sig.fn_token.span.start().line).or_default();
        *count = count.saturating_add(1);
        syn::visit::visit_signature(self, sig);
    }
}

pub(super) struct OriginalFile {
    functions: Vec<scan::Function>,
    counts: SignatureCounts,
    last_line: usize,
}

pub(super) fn index(source: &str, prefix: &str) -> Result<OriginalFile, String> {
    let file = syn::parse_file(source).map_err(|e| format!("{prefix}: {e}"))?;
    if super::super::source::excluded(&file.attrs) {
        return Err(format!("excluded census file: {prefix}"));
    }
    let mut counts = SignatureCounts::default();
    counts.visit_file(&file);
    let mut functions = Vec::new();
    scan::items(&mut functions, prefix, "", &file.items)?;
    Ok(OriginalFile {
        functions,
        counts,
        last_line: source.lines().count(),
    })
}

pub(super) fn original_lines(
    file: &OriginalFile,
    ids: &[&str],
) -> Result<BTreeMap<String, usize>, String> {
    let mut lines = BTreeMap::new();
    for &id in ids {
        let mut matches = file.functions.iter().filter(|f| f.id == id);
        let function = matches
            .next()
            .ok_or_else(|| format!("missing production definition: {id}"))?;
        let line = function.line;
        if matches.next().is_some()
            || !(1..=file.last_line).contains(&line)
            || file.counts.0.get(&line) != Some(&1)
            || lines.insert(id.to_owned(), line).is_some()
        {
            return Err(format!("ambiguous or invalid census location: {id}"));
        }
    }
    Ok(lines)
}

#[cfg(test)]
mod tests {
    fn original_lines(
        source: &str,
        ids: &[&str],
    ) -> Result<std::collections::BTreeMap<String, usize>, String> {
        let (prefix, _) = ids
            .first()
            .and_then(|id| id.split_once("::"))
            .ok_or("missing prefix")?;
        super::original_lines(&super::index(source, prefix)?, ids)
    }

    #[test]
    fn rejects_missing_wrong_owner_duplicate_and_excluded() {
        for source in [
            "",
            "impl Real {fn write() {} #[cfg(kani)] fn write() {}}",
            "#![cfg(kani)] impl Real {fn write() {}}",
            "impl Real {fn write() {fn write() {}}}",
            "impl Other {fn write() {}}",
            "impl Real {#[cfg(kani)] fn write() {}}",
            "impl Real {fn write() {} fn write() {}}",
            "impl Real {fn write() {}} impl Other {fn write() {}}",
            "impl Real {",
        ] {
            assert!(
                original_lines(source, &["c/a.rs::Real::write"]).is_err(),
                "{source}"
            );
        }
    }
    #[test]
    fn exact_atomic_requests() -> Result<(), String> {
        let id = "c/a.rs::nested::Real::write";
        let src = "mod nested {impl Real {
#[cfg(kani)] fn write() {}
#[cfg(not(kani))]
fn write() {}
}}
fn unrelated() {}";
        let lines = original_lines(src, &[id])?;
        if lines.len() != 1 || lines.get(id) != Some(&4) {
            return Err(format!("expected only {id} at line 4, got {lines:?}"));
        }
        for other in [id, "c/a.rs::missing", "c/b.rs::unrelated"] {
            if original_lines(src, &[id, other]).is_ok() {
                return Err(format!("accepted invalid companion ID {other}"));
            }
        }
        Ok(())
    }
    #[test]
    fn journal_cursor_production_definitions_follow_edits() -> Result<(), String> {
        check_file(
            "journal/chunk_001c.rs",
            "VolatileRuntimeJournal",
            &["append", "append_sequenced_batch", "probe"],
        )?;
        check_file(
            "shard/impl_parts/chunk_001/journal_append.rs",
            "Shard",
            &[
                "append_journal_event",
                "append_journal_event_batch",
                "append_admission_journal_event_batch",
                "append_journal_events_atomically",
            ],
        )
    }

    fn check_file(path: &str, owner: &str, names: &[&str]) -> Result<(), String> {
        let src = std::fs::read_to_string(format!(
            "{}/../vb_runtime/src/{path}",
            env!("CARGO_MANIFEST_DIR")
        ))
        .map_err(|e| e.to_string())?;
        let keys: Vec<_> = names
            .iter()
            .map(|n| format!("vb_runtime/{path}::{owner}::{n}"))
            .collect();
        let ids: Vec<_> = keys.iter().map(String::as_str).collect();
        let lines = original_lines(&src, &ids)?;
        let moved = original_lines(&format!("// moved\n{src}"), &ids)?;
        for (id, name) in ids.iter().zip(names) {
            let line = *lines.get(*id).ok_or("missing definition")?;
            let index = line.checked_sub(1).ok_or("invalid zero line")?;
            let definition = src.lines().nth(index).ok_or("invalid span")?;
            if !definition.contains(&format!("fn {name}("))
                && !definition.contains(&format!("fn {name}<"))
            {
                return Err(format!("wrong definition for {id} at {line}: {definition}"));
            }
            let before = src.lines().take(index).collect::<Vec<_>>();
            let expected_owner = if owner == "Shard" {
                before.last().map(|s| s.trim()) == Some("#[cfg(not(kani))]")
            } else {
                before
                    .iter()
                    .rev()
                    .find(|s| s.starts_with("impl "))
                    .copied()
                    == Some("impl RuntimeJournal for VolatileRuntimeJournal {")
            };
            if !expected_owner {
                return Err(format!("wrong owner for {id} at {line}"));
            }
            let shifted = line.checked_add(1).ok_or("span overflow")?;
            if moved.get(*id) != Some(&shifted) {
                return Err(format!("{id} did not move to {shifted}"));
            }
        }
        Ok(())
    }
}
