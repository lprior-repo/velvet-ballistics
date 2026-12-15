use super::{
    DocKind, Document, MAX_NAME_BYTES, PROPERTY_BUILD_SUBDIR, REPRO_DIR, SCHEMA_VERSION, Source,
    TargetKind, Verdict, WORK_DIR, finish, log_path, valid_name,
    process::{Attempt, log_contains, minimal_case, run_bounded_with_env},
    write_repro,
};
use serde_json::json;
use std::{ffi::OsString, path::Path};

const REPRO_NAME_BUDGET: usize = MAX_NAME_BYTES.saturating_sub(".yaml".len());

pub(super) fn run(
    root: &Path,
    signature: &str,
    package: &str,
    target: &str,
    kind: TargetKind,
    test: &str,
    seed: u64,
    case: Option<&str>,
) -> Result<Verdict, String> {
    let log = log_path(root, "replay-property")?;
    let attempt = replay(root, signature, package, target, kind, test, seed, &log)?;
    if let Some(recorded) = case.filter(|_| attempt.reproduced) {
        let replayed = minimal_case(&log, test)?;
        if replayed != recorded {
            return Ok(finish(
                false,
                json!({
                    "command": "run",
                    "stage": "case-replay",
                    "source": "property-test",
                    "package": package,
                    "target": target,
                    "test": test,
                    "seed": seed,
                    "signature": signature,
                    "recorded_case": recorded,
                    "replayed_case": replayed,
                    "replay": attempt.json(),
                }),
            ));
        }
    }
    Ok(finish(
        attempt.reproduced,
        json!({
            "command": "run",
            "source": "property-test",
            "package": package,
            "target": target,
            "test": test,
            "seed": seed,
            "signature": signature,
            "replay": attempt.json(),
        }),
    ))
}

pub(super) fn shrink(
    root: &Path,
    signature: &str,
    package: &str,
    target: &str,
    kind: TargetKind,
    test: &str,
    seed: u64,
) -> Result<Verdict, String> {
    let name = repro_name(package, target, kind, test, seed)?;
    let published = root.join(REPRO_DIR).join(format!("{name}.yaml"));
    if published.exists() {
        return Err(format!("repro already published: {REPRO_DIR}/{name}.yaml"));
    }
    let log = log_path(root, "replay-property")?;
    let original = replay(root, signature, package, target, kind, test, seed, &log)?;
    if !original.reproduced {
        return Ok(finish(
            false,
            json!({
                "command": "shrink",
                "stage": "original-replay",
                "source": "property-test",
                "package": package,
                "target": target,
                "test": test,
                "seed": seed,
                "signature": signature,
                "replay": original.json(),
            }),
        ));
    }
    let case = minimal_case(&log, test)?;
    let doc = Document {
        kind: DocKind::Repro,
        schema_version: SCHEMA_VERSION,
        source: Source::PropertyTest,
        signature: signature.to_owned(),
        package: Some(package.to_owned()),
        target: Some(target.to_owned()),
        test: Some(test.to_owned()),
        artifact: None,
        input: None,
        run_id: None,
        db: None,
        events: None,
        seed: Some(seed),
        case: Some(case.clone()),
    };
    let repro = write_repro(root, &name, &doc)?;
    Ok(finish(
        true,
        json!({
            "command": "shrink",
            "source": "property-test",
            "package": package,
            "target": target,
            "test": test,
            "seed": seed,
            "signature": signature,
            "case": case,
            "repro": repro,
            "replay": original.json(),
        }),
    ))
}

fn replay(
    root: &Path,
    signature: &str,
    package: &str,
    target: &str,
    kind: TargetKind,
    test: &str,
    seed: u64,
    log: &Path,
) -> Result<Attempt, String> {
    let build_dir = root.join(WORK_DIR).join(PROPERTY_BUILD_SUBDIR);
    let mut args: Vec<&str> = vec!["test", "--locked", "--package", package];
    match kind {
        TargetKind::Lib => args.push("--lib"),
        TargetKind::Test => {
            args.push("--test");
            args.push(target);
        }
    }
    args.push("--");
    args.push(test);
    args.push("--exact");
    let captured = run_bounded_with_env(
        "cargo",
        args,
        root,
        log,
        &[
            ("PROPTEST_RNG_SEED", OsString::from(seed.to_string())),
            ("PROPTEST_DISABLE_FAILURE_PERSISTENCE", OsString::from("1")),
            ("QUALITY_REPRO_MODE", OsString::from("recorded")),
            ("QUALITY_REPRO_REPLAY", OsString::from("1")),
            (
                "CARGO_TARGET_DIR",
                OsString::from(build_dir.to_string_lossy().into_owned()),
            ),
        ],
    )?;
    let exact_failure =
        !captured.timed_out && log_contains(log, &format!("test {test} ... FAILED"))?;
    let mut attempt = Attempt::from_diagnostic(captured, log, test, signature)?;
    attempt.reproduced = exact_failure && attempt.reproduced;
    Ok(attempt)
}

fn repro_name(
    package: &str,
    target: &str,
    kind: TargetKind,
    test: &str,
    seed: u64,
) -> Result<String, String> {
    let kind_token = match kind {
        TargetKind::Lib => "lib",
        TargetKind::Test => "test",
    };
    let sanitized = sanitize_identity(test);
    let identity = format!("{package}\0{target}\0{kind_token}\0{test}\0{seed}");
    let digest = hash_suffix(&identity);
    let base = format!("property-{package}-{target}-{kind_token}-{sanitized}_{seed}");
    let full = format!("{base}_{digest}");
    if full.len() <= REPRO_NAME_BUDGET && valid_name(&full) {
        return Ok(full);
    }
    let prefix_len = REPRO_NAME_BUDGET.saturating_sub(1).saturating_sub(digest.len());
    let prefix: String = base.chars().take(prefix_len).collect();
    let candidate = format!("{prefix}_{digest}");
    if candidate.len() > REPRO_NAME_BUDGET || !valid_name(&candidate) {
        return Err(format!(
            "repro name for property test `{test}` exceeds {REPRO_NAME_BUDGET} bytes"
        ));
    }
    Ok(candidate)
}

fn sanitize_identity(name: &str) -> String {
    name.chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.') {
                ch
            } else {
                '_'
            }
        })
        .collect()
}

fn hash_suffix(text: &str) -> String {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}