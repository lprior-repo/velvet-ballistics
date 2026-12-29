use super::scan;
use std::collections::BTreeMap;

/// Resolve a single original file, before instrumentation or token rewriting.
/// The caller supplies the file corresponding to the common census prefix.
pub(in super::super) fn original_lines(
    source: &str,
    ids: &[&str],
) -> Result<BTreeMap<String, usize>, String> {
    let (prefix, _) = ids
        .first()
        .and_then(|id| id.split_once("::"))
        .filter(|(p, _)| p.ends_with(".rs"))
        .ok_or("expected census file IDs")?;
    let file = syn::parse_file(source).map_err(|e| format!("{prefix}: {e}"))?;
    let mut functions = Vec::new();
    scan::items(&mut functions, prefix, "", &file.items)?;
    let mut lines = BTreeMap::new();
    for &id in ids {
        let mut matches = functions.iter().filter(|f| f.id == id);
        let function = matches
            .next()
            .ok_or_else(|| format!("missing production definition: {id}"))?;
        let line = function.line;
        if matches.next().is_some()
            || line == 0
            || source.lines().nth(line - 1).is_none()
            || functions.iter().filter(|f| f.line == line).count() != 1
            || lines.insert(id.to_owned(), line).is_some()
        {
            return Err(format!("ambiguous or invalid census location: {id}"));
        }
    }
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::original_lines;
    #[test]
    fn rejects_missing_wrong_owner_duplicate_and_excluded() {
        for source in [
            "",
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
        assert_eq!(lines.len(), 1);
        assert_eq!(lines.get(id), Some(&4));
        for other in [id, "c/a.rs::missing", "c/b.rs::unrelated"] {
            assert!(original_lines(src, &[id, other]).is_err());
        }
        Ok(())
    }
    #[test]
    fn journal_cursor_production_definitions_follow_edits() -> Result<(), String> {
        for (path, owner, names) in [
            (
                "journal/chunk_001c.rs",
                "VolatileRuntimeJournal",
                &["append", "append_sequenced_batch", "probe"][..],
            ),
            (
                "shard/impl_parts/chunk_001/journal_append.rs",
                "Shard",
                &[
                    "append_journal_event",
                    "append_journal_event_batch",
                    "append_admission_journal_event_batch",
                    "append_journal_events_atomically",
                ][..],
            ),
        ] {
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
            let moved = original_lines(
                &format!(
                    "// moved
{src}"
                ),
                &ids,
            )?;
            for (id, name) in ids.iter().zip(names) {
                let start = src
                    .lines()
                    .position(|s| {
                        s.contains(&format!("fn {name}(")) || s.contains(&format!("fn {name}<"))
                    })
                    .ok_or("missing fixture")?;
                assert_eq!(lines.get(*id), Some(&(start + 1)));
                assert_eq!(moved.get(*id), Some(&(start + 2)));
            }
        }
        Ok(())
    }
}
