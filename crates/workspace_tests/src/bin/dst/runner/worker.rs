use super::Passed;
use super::{Campaign, RUNTIME, RUNTIME_ARGS, WORKFLOW, WORKSPACE, audit, revision, root};
use crate::seedplan::{Plan, Shard};
use crate::waitsim;
use std::io::Write;
use std::process::Command;
pub(crate) fn worker(plan: &Plan, index: u64) -> Result<(), String> {
    if index >= plan.workers {
        return Err("worker index outside plan".into());
    }
    let start_revision = revision();
    let mut ran = false;
    for (runtime, stream) in [(true, &plan.runtime), (false, &plan.workflow)] {
        let Some(&Shard { seed, count, .. }) = stream.shards.iter().find(|s| s.worker == index)
        else {
            continue;
        };
        ran = true;
        let mut run = Campaign {
            seed,
            cases: 1,
            workflows: 1,
            passed: Passed::default(),
        };
        writeln!(
            std::io::stdout().lock(),
            "DST revision={start_revision} worker={index} runtime={runtime} seed={seed} count={count}"
        )
        .map_err(|e| e.to_string())?;
        if runtime {
            run.cases = count;
            run.test("vb_runtime", RUNTIME_ARGS, &[])?;
            for name in RUNTIME {
                run.passed.require(name)?;
            }
            audit::require_same_revision(&start_revision, &revision())?;
            let wait_sim = waitsim::step(seed, count, &start_revision)?;
            let mut stderr = std::io::stderr().lock();
            write!(stderr, "{}", wait_sim.log).map_err(|e| e.to_string())?;
            writeln!(stderr, "wait-sim coverage {}", wait_sim.coverage)
                .map_err(|e| e.to_string())?;
        } else {
            run.workflows = count;
            run.test(
                WORKSPACE,
                &["--test", "runtime_strict_resume_crash_prefix"],
                &[WORKFLOW, "--exact"],
            )?;
            run.passed.require(WORKFLOW)?;
        }
        audit::require_same_revision(&start_revision, &revision())?;
    }
    if !ran {
        return Err("worker has no assigned seeds".into());
    }
    Ok(())
}

pub(crate) fn controls() -> Result<(), String> {
    for name in [
        "crash-model",
        "retry-models",
        "retry-fuzz",
        "reservation-model",
        "timer-model",
        "strict-timer-model",
        "wait-recovery-model",
        "runtime-models",
        "control-inventory-model",
        "action-queue-model",
        "veil-frame",
        "kani-frame",
        "flux-guards",
        "recovery-inventory-model",
        "ipc-authority-model",
        "nested-repeat-retry-model",
        "public-release-model",
        "verify-verus",
        "verus-production-binding",
        "queue-verus-mutants",
        "queue-mutants",
        "crash-mutants",
    ] {
        let mut cmd = Command::new("bash");
        cmd.current_dir(root());
        if name == "verify-verus" {
            cmd.arg("scripts/verify-verus.sh")
                .env_remove("VERUS_PROOF_REGISTRY")
                .env("VERUS_EVIDENCE_DIR", "target/dst-verus");
        } else {
            cmd.arg(format!("scripts/check-{name}.sh"));
        }
        if cfg!(target_os = "linux") && name == "crash-mutants" {
            cmd.arg("--wal-sync");
        }
        let status = cmd.status().map_err(|e| e.to_string())?;
        if !status.success() {
            return Err(format!("{name} failed with {status}"));
        }
    }
    Ok(())
}
