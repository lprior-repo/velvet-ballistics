use super::{PACKAGE, Report};
use serde_json::{Value, json};
use std::process::Command;

pub(super) fn run(name: &str, command: &mut Command) -> Report {
    let output = command.output().map_err(|e| format!("{name}: {e}"))?;
    let mut result = json!({
        "name": name,
        "status": if output.status.success() { "pass" } else { "fail" },
        "exit_code": output.status.code(),
    });
    if let Some(fields) = result.as_object_mut() {
        for (key, bytes) in [("stdout", output.stdout), ("stderr", output.stderr)] {
            if !bytes.is_empty() {
                fields.insert(
                    key.into(),
                    Value::String(String::from_utf8_lossy(&bytes).into_owned()),
                );
            }
        }
    }
    Ok(result)
}

fn scoped(name: &str, scope: &str) -> Report {
    let mut cargo = Command::new("cargo");
    match name {
        "fmt" => cargo.args(["fmt", "-p", scope, "--", "--check"]),
        "clippy" => cargo.args([
            "clippy",
            "-p",
            scope,
            "--lib",
            "--bins",
            "--examples",
            "--all-features",
            "--",
            "-Dwarnings",
            "-Dclippy::print_stdout",
            "-Dclippy::print_stderr",
        ]),
        "nextest" => cargo.args([
            "nextest",
            "run",
            "-p",
            scope,
            "--all-features",
            "--no-tests=fail",
        ]),
        "hotpath-scan" | "forbidden-scan" => cargo.args([
            "run",
            "--locked",
            "--quiet",
            "-p",
            PACKAGE,
            "--bin",
            "quality-invariants",
            "--",
            name,
            "--crate",
            scope,
        ]),
        _ => return Err(format!("unrecognized fast check {name}")),
    };
    run(name, &mut cargo)
}

pub(super) fn fast(scope: &str) -> Report {
    if scope.is_empty()
        || scope.starts_with('-')
        || !scope
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return Err("expected a single Cargo package name".into());
    }
    let mut failed = None;
    let mut commands = Vec::new();
    for name in ["fmt", "clippy", "nextest", "forbidden-scan", "hotpath-scan"] {
        if let Some(reason) = failed {
            commands.push(json!({"name":name,"status":"not_run","reason":reason}));
            continue;
        }
        let result = scoped(name, scope)?;
        if result.get("status").and_then(Value::as_str) != Some("pass") {
            failed = Some(name);
        }
        commands.push(result);
    }
    Ok(
        json!({"kind":"AiCheckReport", "scope":scope, "commands":commands,
        "status":if failed.is_some() {"fail"} else {"pass"}, "first_failure":failed}),
    )
}

pub(super) fn certificates() -> Report {
    run(
        "cert-check",
        Command::new("cargo").args([
            "nextest",
            "run",
            "-p",
            PACKAGE,
            "--no-tests=fail",
            "--test",
            "vb_ssei_verification_admission_acceptance",
            "--test",
            "vb_qi37_4_2_strict_runtime_admission",
        ]),
    )
}

pub(super) fn api() -> Report {
    run(
        "api-diff",
        Command::new("bash").arg("scripts/check-public-api-diff.sh"),
    )
}

pub(super) fn loom(model: &str) -> Report {
    if !matches!(
        model,
        "bounded_queue"
            | "timer_fired_cancel"
            | "shutdown_drain"
            | "action_completion_cancel"
            | "journal_writer_queue"
            | "idempotency_retry_eviction"
            | "shutdown_admission"
            | "queue_full_migration"
    ) {
        return Err(format!("unregistered Loom model: {model}"));
    }
    run(
        model,
        Command::new("cargo")
            .env("RUSTFLAGS", "-Dwarnings --cfg loom")
            .env_remove("RUSTC_WRAPPER")
            .args([
                "nextest",
                "run",
                "--no-tests=fail",
                "-p",
                "vb_runtime",
                "--lib",
                "--all-features",
                "-E",
                &format!("test(models::loom::{model}::)"),
            ]),
    )
}

pub(super) fn kani(harness: &str) -> Report {
    let (package, proofs): (&str, &[&str]) = match harness {
        "step_budget" => (
            "vb_core",
            &[
                "vbjpq733_step_budget_zero_returns_false",
                "vbjpq733_step_budget_positive_decrements",
            ],
        ),
        "taint_join" => (
            "vb_core",
            &[
                "kani_taint_propagation::kani_join_taint_associative",
                "kani_taint_propagation::kani_join_taint_commutative",
            ],
        ),
        "ipc_header_bounds" => ("vb_ipc", &["kani_ipc_header_rejects_oversize::"]),
        "resource_bound" => ("vb_core", &["kani_harness_try_add_budget_no_overflow"]),
        _ => return Err(format!("unregistered Kani harness: {harness}")),
    };
    let mut cargo = Command::new("cargo");
    cargo
        .env("CARGO_TARGET_DIR", format!("target/quality-kani-{package}"))
        .env_remove("RUSTC_WRAPPER")
        .args(["kani", "--lib", "-p", package, "--output-format=terse"]);
    for proof in proofs {
        cargo.args(["--harness", proof]);
    }
    run(harness, &mut cargo)
}
