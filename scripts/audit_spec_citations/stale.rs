//! Citations that are known to be wrong. The list may only shrink: a wrong citation that is
//! not in it fails the audit, and so does a row that is no longer wrong.
use std::collections::BTreeSet;
use std::path::Path;

const LEDGER: &str = "scripts/spec-citations-stale.txt";

/// `failure` without the line of the citation, which moves with every edit, and the reason.
pub fn key(failure: &str) -> String {
    let (file, rest) = failure.split_once(": line ").unwrap_or((failure, ""));
    let rest = rest.split_once(": ").map_or(rest, |(_, rest)| rest);
    let reasons = [" span contains none", " out of range"];
    let cited = reasons
        .iter()
        .find_map(|reason| rest.split_once(reason))
        .map_or(rest, |(cited, _)| cited);
    let portable = cited
        .split_once("/registry/src/")
        .and_then(|(_, rest)| rest.split_once('/'));
    let cited = portable.map_or(cited, |(_, crate_path)| crate_path);
    format!("{file}|{cited}")
}

pub fn read(root: &Path) -> Result<BTreeSet<String>, String> {
    let path = root.join(LEDGER);
    if !path.exists() {
        return Ok(BTreeSet::new());
    }
    let text = std::fs::read_to_string(&path).map_err(|error| format!("{LEDGER}: {error}"))?;
    let rows = text
        .lines()
        .map(str::trim)
        .filter(|row| !row.is_empty() && !row.starts_with('#'));
    Ok(rows.map(str::to_owned).collect())
}

/// The failures the ledger does not know, and one failure for each row that has none left.
pub fn unexpected(failures: Vec<String>, ledger: &BTreeSet<String>) -> Vec<String> {
    let found = failures
        .iter()
        .map(|failure| key(failure))
        .collect::<BTreeSet<_>>();
    let corrected = ledger.difference(&found).map(|row| {
        format!("{LEDGER}: remove the row of a citation that is not wrong any more: {row}")
    });
    failures
        .into_iter()
        .filter(|failure| !ledger.contains(&key(failure)))
        .chain(corrected)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{key, unexpected};
    use std::collections::BTreeSet;

    const FAILURE: &str = "a.rs: line 7: crates/x.rs:3-4 span contains none of context idents: it";

    #[test]
    fn a_listed_failure_passes_wherever_the_citation_moves() {
        let ledger = BTreeSet::from(["a.rs|crates/x.rs:3-4".to_owned()]);
        assert_eq!(key(FAILURE), "a.rs|crates/x.rs:3-4");
        let registry =
            "a.rs: line 1: /home/x/.cargo/registry/src/index-1/f-3.1/lib.rs:1-1 out of range (x)";
        assert_eq!(key(registry), "a.rs|f-3.1/lib.rs:1-1");
        assert_eq!(
            unexpected(vec![FAILURE.replace("line 7", "line 9")], &ledger),
            Vec::<String>::new()
        );
    }

    #[test]
    fn a_new_failure_and_a_corrected_row_both_fail() {
        let ledger = BTreeSet::from(["a.rs|crates/x.rs:3-5".to_owned()]);
        let failed = unexpected(vec![FAILURE.to_owned()], &ledger);
        assert_eq!(failed.len(), 2);
        assert_eq!(failed.first().map(String::as_str), Some(FAILURE));
        assert!(
            failed
                .get(1)
                .is_some_and(|text| text.contains("crates/x.rs:3-5"))
        );
    }
}
