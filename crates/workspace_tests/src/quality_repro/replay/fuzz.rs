use super::{
    BUILD_SUBDIR, FUZZ_DIR, WORK_DIR, log_path,
    process::{Attempt, Captured, run_bounded, run_bounded_with_env, tail},
};
use std::{
    ffi::{OsStr, OsString},
    fs,
    path::Path,
};
const CARGO: &str = "cargo";
const FUZZ_TARGET_TRIPLE: &str = "x86_64-unknown-linux-gnu";
const FUZZ_PROFILE: &str = "release";
pub(super) fn replay_fuzz(
    root: &Path,
    target: &str,
    input: &Path,
    signature: &str,
) -> Result<Attempt, String> {
    let binary = build_fuzz(root, target)?;
    replay_fuzz_binary(root, &binary, input, signature)
}

pub(super) fn replay_fuzz_binary(
    root: &Path,
    binary: &Path,
    input: &Path,
    signature: &str,
) -> Result<Attempt, String> {
    let program = binary
        .to_str()
        .ok_or_else(|| format!("fuzz binary {} is not valid UTF-8", binary.display()))?;
    let mut prefix = OsString::from("-artifact_prefix=");
    prefix.push(root.join(WORK_DIR).as_os_str());
    prefix.push(std::path::MAIN_SEPARATOR_STR);
    let captured = run_bounded_with_env(
        program,
        [input.as_os_str(), prefix.as_os_str()],
        &root.join(FUZZ_DIR),
        &log_path(root, "replay-fuzz")?,
        &sanitizer_environment(),
    )?;
    Ok(Attempt::from(captured, signature))
}

pub(super) fn build_fuzz(root: &Path, target: &str) -> Result<std::path::PathBuf, String> {
    let build_dir = root.join(WORK_DIR).join(BUILD_SUBDIR);
    let captured = run_bounded(
        CARGO,
        [
            OsStr::new("fuzz"),
            OsStr::new("build"),
            OsStr::new(target),
            OsStr::new("--target-dir"),
            build_dir.as_os_str(),
            OsStr::new("--target"),
            OsStr::new(FUZZ_TARGET_TRIPLE),
        ],
        &root.join(FUZZ_DIR),
        &log_path(root, "build-fuzz")?,
    )?;
    if captured.timed_out || !captured.exit_code.is_some_and(|code| code == 0) {
        return Err(format!(
            "cargo fuzz build failed for `{target}`: {}",
            tail(&captured.output)
        ));
    }
    let binary = build_dir
        .join(FUZZ_TARGET_TRIPLE)
        .join(FUZZ_PROFILE)
        .join(target);
    if !binary.is_file() {
        return Err(format!(
            "fuzz binary {} is missing after build",
            binary.display()
        ));
    }
    Ok(binary)
}

pub(super) fn tmin_fuzz(
    root: &Path,
    target: &str,
    artifact: &Path,
    build_dir: &Path,
    staged: &Path,
) -> Result<Captured, String> {
    let mut exact = OsString::from("-exact_artifact_path=");
    exact.push(staged.as_os_str());
    let mut prefix = OsString::from("-artifact_prefix=");
    prefix.push(root.join(WORK_DIR).as_os_str());
    prefix.push(std::path::MAIN_SEPARATOR_STR);
    run_bounded(
        CARGO,
        [
            OsStr::new("fuzz"),
            OsStr::new("tmin"),
            OsStr::new("--target-dir"),
            build_dir.as_os_str(),
            OsStr::new("--target"),
            OsStr::new(FUZZ_TARGET_TRIPLE),
            OsStr::new(target),
            artifact.as_os_str(),
            OsStr::new("--"),
            exact.as_os_str(),
            prefix.as_os_str(),
        ],
        &root.join(FUZZ_DIR),
        &log_path(root, "tmin")?,
    )
}

fn sanitizer_environment() -> Vec<(&'static str, OsString)> {
    let mut options = std::env::var("ASAN_OPTIONS").unwrap_or_default();
    if !options.is_empty() {
        options.push(':');
    }
    options.push_str("detect_odr_violation=0");
    vec![("ASAN_OPTIONS", options.into())]
}

pub(super) fn ensure_target(root: &Path, target: &str) -> Result<(), String> {
    let manifest = root.join(FUZZ_DIR).join("Cargo.toml");
    let text =
        fs::read_to_string(&manifest).map_err(|err| format!("{}: {err}", manifest.display()))?;
    if declared_bins(&text).any(|name| name == target) {
        Ok(())
    } else {
        Err(format!(
            "fuzz target `{target}` is not declared in fuzz/Cargo.toml"
        ))
    }
}

fn declared_bins(manifest: &str) -> impl Iterator<Item = &str> {
    let mut in_bin = false;
    manifest.lines().map(str::trim).filter_map(move |line| {
        if line.starts_with('[') {
            in_bin = line == "[[bin]]";
            return None;
        }
        if !in_bin {
            return None;
        }
        line.strip_prefix("name")
            .and_then(|rest| rest.trim_start().strip_prefix('='))
            .and_then(|value| value.trim().strip_prefix('"')?.strip_suffix('"'))
    })
}
