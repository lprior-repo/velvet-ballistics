use super::scan::functions;
use std::collections::BTreeSet;
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Class {
    /// A model describes these functions and a replay runs some of them.
    Bound,
    /// A row names a model and a replay, and nobody has measured yet which of these
    /// functions the replay runs. They count as uncovered until then.
    Unmeasured,
    /// No state of a run changes here; the reason says why.
    Excluded,
    /// State changes here and nothing checks it against a model.
    Uncovered,
}

pub(super) struct Row {
    pub(super) key: String,
    pub(super) class: Class,
    pub(super) tla: String,
    pub(super) test: String,
    pub(super) reason: String,
    pub(super) count: usize,
    pub(super) digest: String,
}

impl Row {
    pub(super) fn bound(&self) -> bool {
        self.class == Class::Bound
    }

    /// Whether the row names a model and a replay.
    pub(super) fn claims_a_replay(&self) -> bool {
        matches!(self.class, Class::Bound | Class::Unmeasured)
    }

    pub(super) fn is_unmeasured(&self) -> bool {
        self.class == Class::Unmeasured
    }

    pub(super) fn is_excluded(&self) -> bool {
        self.class == Class::Excluded
    }
}

pub(super) fn parse(text: &str) -> Result<Vec<Row>, String> {
    let mut rows = Vec::new();
    let mut keys = BTreeSet::new();
    for (number, line) in text.lines().enumerate() {
        let fields: Vec<&str> = line.split('\t').collect();
        let [key, class, tla, test, reason, count, digest] = fields[..] else {
            return Err(format!(
                "census row {} needs seven fields",
                number.saturating_add(1)
            ));
        };
        let class = match class {
            "bound" => Class::Bound,
            "unmeasured" => Class::Unmeasured,
            "excluded" => Class::Excluded,
            "uncovered" => Class::Uncovered,
            other => return Err(format!("census row {key} has unknown class {other}")),
        };
        if !keys.insert(key.to_owned()) {
            return Err(format!("census row {key} is repeated"));
        }
        rows.push(Row {
            key: key.to_owned(),
            class,
            tla: tla.to_owned(),
            test: test.to_owned(),
            reason: reason.to_owned(),
            count: count
                .parse()
                .map_err(|_| format!("census row {key} has a bad count"))?,
            digest: digest.to_owned(),
        });
    }
    Ok(rows)
}

pub(super) fn validate(root: &Path, rows: &[Row], required: &str) -> Result<(), String> {
    for row in rows {
        if row.claims_a_replay() {
            let known = ["specs/tla", "specs"]
                .iter()
                .any(|dir| root.join(dir).join(format!("{}.tla", row.tla)).is_file());
            if !known {
                return Err(format!(
                    "census row {} names unknown model {}",
                    row.key, row.tla
                ));
            }
            if !required.lines().any(|name| name == row.test) {
                return Err(format!(
                    "census row {} names {} which is not a required replay",
                    row.key, row.test
                ));
            }
        } else if row.reason == "-" || row.reason.is_empty() || row.tla != "-" || row.test != "-" {
            return Err(format!(
                "census row {} without a model needs only a reason",
                row.key
            ));
        }
    }
    Ok(())
}

fn covers(key: &str, id: &str, name: &str) -> bool {
    if let Some(named) = key.strip_prefix("name:") {
        named == name
    } else if key.ends_with(".rs") {
        id.strip_prefix(key)
            .is_some_and(|rest| rest.starts_with("::"))
    } else {
        id.starts_with(key)
    }
}

pub(super) fn assign<'a>(
    rows: &[Row],
    ids: &'a [(String, String)],
) -> Result<Vec<Vec<&'a str>>, String> {
    let mut assigned: Vec<Vec<&str>> = vec![Vec::new(); rows.len()];
    let mut unbound = Vec::new();
    for (id, name) in ids {
        let named = rows
            .iter()
            .position(|row| row.key.starts_with("name:") && covers(&row.key, id, name));
        let owner = named.or_else(|| {
            rows.iter()
                .enumerate()
                .filter(|(_, row)| !row.key.starts_with("name:") && covers(&row.key, id, name))
                .max_by_key(|(_, row)| row.key.len())
                .map(|(index, _)| index)
        });
        match owner {
            Some(index) => assigned
                .get_mut(index)
                .ok_or("census assignment index is out of range")?
                .push(id),
            None => unbound.push(id.as_str()),
        }
    }
    if unbound.is_empty() {
        Ok(assigned)
    } else {
        Err(format!(
            "{} production state mutators have no census binding; first: {}",
            unbound.len(),
            unbound.join(", ")
        ))
    }
}

pub(super) fn fingerprint(ids: &[&str]) -> String {
    let mut hash = blake3::Hasher::new();
    for id in ids {
        hash.update(id.as_bytes()).update(&[0]);
    }
    hash.finalize().to_hex().chars().take(16).collect()
}

pub(super) fn verify(rows: &[Row], assigned: &[Vec<&str>]) -> Result<(), String> {
    for (row, ids) in rows.iter().zip(assigned) {
        if ids.is_empty() {
            return Err(format!(
                "census row {} matches no production mutator",
                row.key
            ));
        }
        if ids.len() != row.count || fingerprint(ids) != row.digest {
            return Err(format!(
                "census row {} drifted: manifest has {} mutators {}, production has {} mutators {}",
                row.key,
                row.count,
                row.digest,
                ids.len(),
                fingerprint(ids)
            ));
        }
    }
    Ok(())
}

pub(super) fn mutators(root: &Path) -> Result<Vec<(String, String)>, String> {
    let mut ids: Vec<(String, String)> = functions(root)?
        .into_iter()
        .filter(|function| function.mutator)
        .map(|function| (function.id, function.name))
        .collect();
    ids.sort();
    let mut seen: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    for (id, _) in &mut ids {
        let count = seen.entry(id.clone()).or_insert(0);
        *count = count.saturating_add(1);
        if *count > 1 {
            id.push_str(&format!("#{count}"));
        }
    }
    Ok(ids)
}

pub(super) fn render(rows: &[Row], assigned: &[Vec<&str>]) -> String {
    let mut text = String::new();
    for (row, ids) in rows.iter().zip(assigned) {
        let (class, tla, test, reason) = if row.claims_a_replay() {
            let class = if row.bound() { "bound" } else { "unmeasured" };
            (class, row.tla.as_str(), row.test.as_str(), "-")
        } else {
            (
                if row.is_excluded() {
                    "excluded"
                } else {
                    "uncovered"
                },
                "-",
                "-",
                row.reason.as_str(),
            )
        };
        text.push_str(&format!(
            "{}\t{class}\t{tla}\t{test}\t{reason}\t{}\t{}\n",
            row.key,
            ids.len(),
            fingerprint(ids)
        ));
    }
    text
}
