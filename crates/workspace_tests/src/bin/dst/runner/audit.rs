use std::collections::BTreeSet;

pub(super) const ALLOWED_IGNORED: &[&str] = &[
    "queue::writer::crash_dst::child_flush",
    "queue::writer::crash_dst::replay_survives_second_crash",
    "queue::writer::crash_dst::torn_tail::every_buffered_tail_prefix_recovers_whole_groups",
];

const REQUIRED_DIGEST: &str = "d20861081153c0b85c6f59f9625b22b0d0e3f8c7e8868d66462a47231303bf0f";

pub(super) const REQUIRED: &str = include_str!("../required.txt");

pub(super) const UNCLEAN_SUFFIX: &str = " (UNCLEAN TREE — not release evidence)";

fn announced(line: &str) -> Option<&str> {
    let (count, unit) = line.strip_prefix("running ")?.split_once(' ')?;
    (unit == "test" || unit == "tests").then_some(count)
}

pub(super) fn selection_problem(log: &str) -> Option<String> {
    let mut selected = false;
    for count in log.lines().filter_map(announced) {
        match count.parse::<u64>() {
            Ok(0) => return Some("the filter selected zero tests".into()),
            Ok(_) => selected = true,
            Err(_) => return Some("invalid test selection count".into()),
        }
    }
    (!selected).then(|| "no test selection was reported".into())
}

fn ignored_name(line: &str) -> Option<&str> {
    let (name, status) = line.strip_prefix("test ")?.split_once(" ... ")?;
    (status == "ignored" || status.starts_with("ignored, ")).then_some(name)
}

pub(super) fn ignored_problem(log: &str, allowed: &[&str]) -> Option<String> {
    log.lines().find_map(|line| {
        let name = ignored_name(line)?;
        (!allowed.contains(&name))
            .then(|| format!("test {name} was reported ignored and is not allow-listed"))
    })
}

pub(super) fn path_matches(reported: &str, required: &str) -> bool {
    !required.is_empty()
        && (reported == required
            || reported
                .strip_suffix(required)
                .is_some_and(|prefix| prefix.ends_with("::")))
}

pub(super) fn manifest_problem(text: &str) -> Option<String> {
    let mut seen = BTreeSet::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            return Some("required.txt contains a blank line".into());
        }
        if !seen.insert(line) {
            return Some(format!("required.txt repeats {line}"));
        }
    }
    let mut digest = blake3::Hasher::new();
    for name in seen {
        digest.update(name.as_bytes());
        digest.update(b"\n");
    }
    let actual = digest.finalize().to_hex();
    (actual.as_str() != REQUIRED_DIGEST)
        .then(|| format!("required.txt differs from the reviewed replay set: {actual}"))
}

pub(super) fn unclean(revision: &str) -> bool {
    revision == "unavailable" || revision.ends_with("-unknown") || revision.ends_with("-dirty")
}

pub(super) fn release_gate(release: bool, revision: &str, allow_dirty: bool) -> Result<(), String> {
    if release && (revision == "unavailable" || revision.ends_with("-unknown")) {
        return Err(format!("cannot identify DST sources: {revision}"));
    }
    if release && revision.ends_with("-dirty") && !allow_dirty {
        return Err(format!(
            "release refuses revision {revision}: not release evidence (set VB_DST_ALLOW_DIRTY=1 to run anyway)"
        ));
    }
    Ok(())
}

pub(super) fn require_same_revision(start: &str, end: &str) -> Result<(), String> {
    if start != end {
        return Err(format!(
            "DST revision changed from {start} to {end} during the campaign"
        ));
    }
    if start == "unavailable" || start.ends_with("-unknown") {
        return Err(format!("cannot identify DST sources: {start}"));
    }
    Ok(())
}

pub(super) fn completion_line(
    release: bool,
    start: &str,
    end: &str,
    allow_dirty: bool,
    passed: usize,
) -> Result<String, String> {
    release_gate(release, start, allow_dirty)?;
    if release {
        require_same_revision(start, end)?;
    }
    let line = format!("DST complete, {passed} distinct passing tests");
    Ok(if unclean(start) || start != end {
        format!("{line}{UNCLEAN_SUFFIX}")
    } else {
        line
    })
}

#[cfg(test)]
mod tests;
