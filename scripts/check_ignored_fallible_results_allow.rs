use std::collections::BTreeSet;

pub(crate) fn allowed(text: &str) -> Result<BTreeSet<(String, String)>, String> {
    let rows = text
        .lines()
        .map(str::trim)
        .filter(|row| !row.is_empty() && !row.starts_with('#'));
    rows.map(|row| {
        let columns = row.split('|').collect::<Vec<_>>();
        let [path, class, owner, expiry, follow_up, reason] = columns.as_slice() else {
            return Err(format!("MalformedException: {row}"));
        };
        let fields = [
            (owner, "owner="),
            (expiry, "expiry="),
            (follow_up, "follow_up="),
            (reason, "reason="),
        ];
        let complete = fields.iter().all(|(field, name)| {
            field
                .strip_prefix(name)
                .is_some_and(|value| !value.is_empty())
        });
        let exact = path.starts_with("crates/") && path.ends_with(".rs") && !path.contains('*');
        if !complete || !exact || !class.starts_with("DISCARD-") {
            return Err(format!("OverbroadOrMalformedException: {row}"));
        }
        Ok(((*path).to_owned(), (*class).to_owned()))
    })
    .collect()
}

/// Splits findings by the allow list. A row that allows nothing is a violation too.
pub(crate) fn judge(
    rows: &[[String; 4]],
    allowed: &BTreeSet<(String, String)>,
) -> (Vec<String>, Vec<String>) {
    let mut used = BTreeSet::new();
    let (mut justified, mut violations) = (Vec::new(), Vec::new());
    for [path, class, line, text] in rows {
        let key = (path.clone(), class.clone());
        if allowed.contains(&key) {
            justified.push(format!("JustifiedException|{class}|{path}|line={line}"));
            used.insert(key);
        } else {
            violations.push(format!("ViolationFound|{class}|{path}|line={line}|{text}"));
        }
    }
    let unused = allowed.difference(&used);
    violations.extend(
        unused.map(|(path, class)| format!("ViolationFound|UNUSED-EXCEPTION|{path}|{class}")),
    );
    (justified, violations)
}
