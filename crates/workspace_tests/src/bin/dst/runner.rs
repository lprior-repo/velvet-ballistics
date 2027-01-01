use audit::{ALLOWED_IGNORED, REQUIRED};
use std::io::Write;
use std::{
    collections::BTreeSet,
    path::Path,
    process::{Command, Stdio},
};

const WORKSPACE: &str = "velvet-ballistics-workspace-tests";
const WORKFLOW: &str = "seeded_strict_workflow_replay_matches_uninterrupted";
pub(crate) const RUNTIME: &[&str] = &[
    "every_modelled_history_recovers_the_state_the_live_run_held",
    "seeded_queue_and_warning_schedules",
    "virtual_time_matches_insertion_order_log",
    "seeded_aggregate_admission_history",
];
const RUNTIME_ARGS: &[&str] = &[
    "--test",
    "action_queue_dst",
    "--test",
    "timer_wheel_dst",
    "--test",
    "aggregate_admission_dst",
    "--test",
    "durable_retry_attempt_resume",
];
pub(super) fn root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
}

fn revision() -> String {
    revision_from(root(), |args| {
        Command::new("git")
            .current_dir(root())
            .args(args)
            .output()
            .ok()
            .filter(|x| x.status.success())
            .and_then(|x| String::from_utf8(x.stdout).ok())
    })
}

fn revision_from(root: &Path, git: impl Fn(&[&str]) -> Option<String>) -> String {
    let Some(head) = git(&["rev-parse", "--verify", "HEAD"]) else {
        return "unavailable".into();
    };
    let head = head.trim();
    let status = git(&[
        "status",
        "--porcelain=v1",
        "-z",
        "--no-renames",
        "--untracked-files=all",
        "--",
        ".gitignore",
        ".gitattributes",
        "crates",
        "scripts",
        "Cargo.toml",
        "Cargo.lock",
        "rust-toolchain.toml",
        "rust-toolchain",
        "fuzz",
        ".cargo",
        ".moon",
        "specs",
        "contracts",
        "verification",
    ]);
    match status.as_deref() {
        Some("") => head.to_owned(),
        Some(changes) => match dirty_digest(root, changes) {
            Some(digest) => format!("{head}-{digest}-dirty"),
            None => format!("{head}-unknown"),
        },
        None => format!("{head}-unknown"),
    }
}

fn dirty_digest(root: &Path, changes: &str) -> Option<blake3::Hash> {
    let mut hash = blake3::Hasher::new();
    for entry in changes.strip_suffix('\0')?.split('\0') {
        let name = entry.get(3..)?;
        if name.is_empty() || entry.as_bytes().get(2) != Some(&b' ') {
            return None;
        }
        hash.update(entry.as_bytes()).update(&[0]);
        let path = root.join(name);
        let meta = match path.symlink_metadata() {
            Ok(meta) if meta.is_file() => meta,
            Err(e)
                if e.kind() == std::io::ErrorKind::NotFound
                    && matches!(entry.get(..2), Some("D " | " D")) =>
            {
                hash.update(b"deleted");
                continue;
            }
            _ => return None,
        };
        let mut content = blake3::Hasher::new();
        content
            .update_reader(std::fs::File::open(path).ok()?)
            .ok()?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            hash.update(&meta.permissions().mode().to_le_bytes());
        }
        hash.update(&meta.len().to_le_bytes())
            .update(content.finalize().as_bytes());
    }
    Some(hash.finalize())
}

#[derive(Default)]
pub(crate) struct Passed(BTreeSet<String>);
impl Passed {
    pub(crate) fn record(&mut self, log: &str) {
        for line in log.lines() {
            if let Some(name) = line
                .strip_prefix("test ")
                .and_then(|v| v.strip_suffix(" ... ok"))
            {
                self.0.insert(name.to_string());
            }
        }
    }

    fn require_exact(&self, name: &str) -> Result<(), String> {
        if self.0.contains(name) {
            Ok(())
        } else {
            Err(format!("missing passing simulation {name}"))
        }
    }

    pub(crate) fn require(&self, name: &str) -> Result<(), String> {
        if self
            .0
            .iter()
            .any(|reported| audit::path_matches(reported, name))
        {
            Ok(())
        } else {
            Err(format!("missing passing simulation {name}"))
        }
    }
}

pub(crate) fn base_env(seed: u64, cases: u64, workflows: u64) -> Vec<(&'static str, String)> {
    vec![
        ("VB_DST_SEED", seed.to_string()),
        ("VB_DST_CASES", cases.to_string()),
        ("VB_DST_WORKFLOW_CASES", workflows.to_string()),
        ("PROPTEST_RNG_SEED", seed.to_string()),
        ("PROPTEST_RNG_ALGORITHM", "cc".to_string()),
        ("PROPTEST_CASES", "256".to_string()),
    ]
}

pub(crate) fn run_group(
    package: &str,
    targets: &[&str],
    flags: &[&str],
    env: &[(&str, String)],
) -> Result<String, String> {
    let mut cmd = Command::new("cargo");
    cmd.current_dir(root())
        .env_remove("VB_DST_IPC_REPLAY")
        .env_remove("VB_DST_NETWORK_REPLAY")
        .args(["test", "--locked", "-p", package])
        .args(targets)
        .arg("--")
        .args(flags)
        .args(["--format", "pretty", "--color", "never", "--test-threads=2"])
        .stderr(Stdio::inherit());
    for (key, value) in env {
        cmd.env(key, value);
    }
    let out = cmd.output().map_err(|e| e.to_string())?;
    let log = String::from_utf8_lossy(&out.stdout).into_owned();
    let problem = if out.status.success() {
        audit::selection_problem(&log).or_else(|| audit::ignored_problem(&log, ALLOWED_IGNORED))
    } else {
        Some(format!("exited {}", out.status))
    };
    if let Some(problem) = problem {
        write!(std::io::stderr().lock(), "{log}").map_err(|e| e.to_string())?;
        return Err(format!(
            "cargo test {package} {targets:?} {flags:?}: {problem}"
        ));
    }
    Ok(log)
}

const REPLAY_CONTROLS: &[&str] = &[
    "ipc::recover_requires_its_production_binding",
    "ipc::drive_rejects_reordered_effects_with_unchanged_state",
    "replay_rejects_effect_reordering_with_the_same_final_state",
    "replay_rejects_a_dropped_tla_action_mapping",
];

fn check_replay_controls(log: &str) -> Result<(), String> {
    let mut passed = Passed::default();
    passed.record(log);
    for name in REPLAY_CONTROLS {
        passed.require_exact(name)?;
    }
    Ok(())
}

pub(super) fn replay_controls(env: &[(&str, String)]) -> Result<(), String> {
    let log = run_group(WORKSPACE, &["--test=replay_exact_controls"], &[], env)?;
    write!(std::io::stdout().lock(), "{log}").map_err(|e| e.to_string())?;
    check_replay_controls(&log)
}

struct Campaign {
    seed: u64,
    cases: u64,
    workflows: u64,
    passed: Passed,
}
impl Campaign {
    fn test(&mut self, package: &str, targets: &[&str], flags: &[&str]) -> Result<(), String> {
        let env = base_env(self.seed, self.cases, self.workflows);
        let log = run_group(package, targets, flags, &env)?;
        write!(std::io::stdout().lock(), "{log}").map_err(|e| e.to_string())?;
        if package == "vb_core"
            && targets.contains(&"--test=aggregate_usage_dimensions")
            && !log.contains(
                "test result: ok. 27 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out;",
            )
        {
            return Err("expected all 27 aggregate usage cases to run".into());
        }
        self.passed.record(&log);
        Ok(())
    }
}

mod audit;
mod boundaries;
mod campaign;
mod remainder;
mod replays;
mod worker;

pub(super) use campaign::campaign;
pub(super) use replays::{inventory, replay_ipc, replay_network};
pub(super) use worker::worker;

#[test]
fn missing_ignored_and_lookalike_tests_fail_closed() {
    let mut passed = Passed::default();
    passed.record("test result: ok. 0 passed\ntest sentry ... ignored\ntest sentry_again ... ok");
    assert!(passed.require("sentry").is_err());
    passed.record("test unrelated::sentry ... ok");
    assert!(passed.require_exact("sentry").is_err());
    passed.record("test sentry ... ok");
    assert!(passed.require("sentry").is_ok());
}

#[test]
fn replay_controls_require_all_four_exact_passes() -> Result<(), String> {
    let names = [
        "ipc::recover_requires_its_production_binding",
        "ipc::drive_rejects_reordered_effects_with_unchanged_state",
        "replay_rejects_effect_reordering_with_the_same_final_state",
        "replay_rejects_a_dropped_tla_action_mapping",
    ];
    let log = names.map(|name| format!("test {name} ... ok\n")).concat();
    check_replay_controls(&log)?;
    for name in names {
        let substitute = log.replace(name, &format!("other::{name}"));
        if check_replay_controls(&substitute).is_ok() {
            return Err(format!("accepted a lookalike replay control for {name}"));
        }
    }
    Ok(())
}
