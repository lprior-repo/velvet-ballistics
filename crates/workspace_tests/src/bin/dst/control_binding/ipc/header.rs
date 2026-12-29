use std::collections::{BTreeMap, BTreeSet};

// An inventory of names alone cannot detect a lost refusal or duplicate input.
fn outcome(faults: u8, flags: u16, mask: u16) -> &'static str {
    match () {
        _ if faults & 1 != 0 => "Magic",
        _ if faults & 2 != 0 => "Version",
        _ if faults & 4 != 0 => "Reserved",
        _ if faults & 8 != 0 => "Length",
        _ if flags & 0xff00 != 0 => "ReservedFlags",
        _ if flags & !mask != 0 => "Flags",
        _ => "Deliver",
    }
}

pub(super) fn check(headers: &str, tags: &BTreeMap<String, u16>) -> Result<(), String> {
    let mut expected = BTreeSet::new();
    let mut wire = BTreeSet::new();
    for (name, &tag) in tags {
        if !wire.insert(tag) {
            return Err(format!("duplicate IPC tag {tag}"));
        }
        let mask = match name.as_str() {
            "SubmitRun" | "SubmitRunInline" | "ListEvents" => 255,
            "InspectRun" => 3,
            "DrainTrace" => 7,
            _ => 0,
        };
        let mut add = |faults, flags| {
            let result = outcome(faults, flags, mask);
            expected.insert(format!("{name}|{tag}|{mask}|{faults}|{flags}|{result}"));
        };
        for flags in [0, 1, 3, 4, 7, 8, 255, 256, 65535] {
            add(0, flags);
        }
        if name == "InspectRun" {
            for faults in 1..=15 {
                for flags in [3, 4, 65535] {
                    add(faults, flags);
                }
            }
        }
    }
    for row in headers.lines() {
        if !expected.remove(row) {
            return Err(format!("unbound or duplicate IPC header: {row}"));
        }
    }
    if let Some(row) = expected.first() {
        return Err(format!("missing IPC header cases: {row}"));
    }
    Ok(())
}

pub(super) fn controls(headers: &str, tags: &BTreeMap<String, u16>) -> Result<(), String> {
    let missing = headers.lines().skip(1).collect::<Vec<_>>().join("\n");
    let repeated = format!("{}\n{headers}", headers.trim_end());
    let changed = headers.replacen(
        "CommandOutcome|21|0|0|1|Flags",
        "CommandOutcome|21|0|0|1|Deliver",
        1,
    );
    for mutant in [missing, repeated, changed] {
        if check(&mutant, tags).is_ok() {
            return Err("IPC header inventory mutation escaped detection".into());
        }
    }
    Ok(())
}
