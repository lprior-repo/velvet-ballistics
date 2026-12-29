//! The required simulations that no group of the campaign names. The groups are
//! written by hand, the list grows with every model: without this step a new
//! model either stops the campaign or waits until somebody edits the groups.

use super::{Campaign, REQUIRED, WORKSPACE, root};
use std::{
    collections::BTreeSet,
    process::{Command, Stdio},
};

const TARGETS: [(&str, &str); 8] = [
    ("vb_core", "--lib"),
    ("vb_storage", "--lib"),
    ("vb_runtime", "--lib"),
    ("vb_ipc", "--lib"),
    (WORKSPACE, "--test=vb_7x0ol_probe_registered_executor"),
    ("vb_storage", "--test=terminal_checkpoint_batch"),
    (WORKSPACE, "--test=collect_checkpoint_replay"),
    (WORKSPACE, "--test=runtime_fjall_pending_action_recovery"),
];

/// Names that are required, did not pass yet and exist in this test program.
pub(super) fn owed<'a>(required: &'a str, passed: &BTreeSet<String>, listed: &str) -> Vec<&'a str> {
    let here: BTreeSet<&str> = listed
        .lines()
        .filter_map(|line| line.strip_suffix(": test"))
        .collect();
    required
        .lines()
        .filter(|name| !passed.contains(*name) && here.contains(name))
        .collect()
}

fn listed(package: &str, target: &str) -> Result<String, String> {
    let out = Command::new("cargo")
        .current_dir(root())
        .args(["test", "--locked", "-p", package, target])
        .args(["--", "--list"])
        .stderr(Stdio::inherit())
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!("cargo test {package} --list exited {}", out.status));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

impl Campaign {
    pub(super) fn remainder(&mut self) -> Result<(), String> {
        for (package, target) in TARGETS {
            let listed = listed(package, target)?;
            let mut flags = owed(REQUIRED, &self.passed.0, &listed);
            if !flags.is_empty() {
                flags.push("--exact");
                self.test(package, &[target], &flags)?;
            }
        }
        Ok(())
    }
}

#[test]
fn checkpoint_replays_have_distinct_integration_targets() {
    for (package, target, selector) in [
        (
            "vb_storage",
            "--test=terminal_checkpoint_batch",
            "terminal_checkpoint_batch_replays_tlc_cuts",
        ),
        (
            WORKSPACE,
            "--test=collect_checkpoint_replay",
            "collect_checkpoint_replays_only_the_unconsumed_slot_evidence",
        ),
        (
            WORKSPACE,
            "--test=runtime_fjall_pending_action_recovery",
            "pending_output_replays_tlc_recovery",
        ),
    ] {
        assert!(TARGETS.contains(&(package, target)));
        let lookalike = format!("{selector}_extra: test\n");
        assert!(owed(selector, &BTreeSet::new(), &lookalike).is_empty());
        let listed = format!("{lookalike}{selector}: test\n");
        assert_eq!(owed(selector, &BTreeSet::new(), &listed), [selector]);
    }
}

#[test]
fn only_required_names_that_are_here_and_have_not_passed_are_owed() {
    let passed = BTreeSet::from(["a::done".to_owned()]);
    let listed = "a::done: test\na::new: test\na::new_too: test\na::bench: benchmark\n";
    assert_eq!(
        owed("a::done\na::new\na::bench\nb::elsewhere", &passed, listed),
        ["a::new"]
    );
}
