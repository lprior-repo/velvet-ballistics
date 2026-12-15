//! Linux Cargo runner for the release checklist. Cargo's --all-targets includes
//! test=false binaries. libFuzzer supplies its own main and otherwise runs forever.
#![forbid(unsafe_code)]

use std::env;
use std::fs;
use std::io::{self, Write};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::Command;

fn libfuzzer_entry(source: &str) -> io::Result<bool> {
    let no_main = source.lines().any(|line| line.trim() == "#![no_main]");
    let entry = source
        .lines()
        .any(|line| line.trim_start().starts_with("fuzz_target!("));
    if no_main != entry
        || (entry
            && source
                .lines()
                .any(|line| line.trim_start().starts_with("#[cfg")))
    {
        return Err(io::Error::other("ambiguous libFuzzer entry point"));
    }
    Ok(no_main)
}

// Use the actual crate root in rustc's dependency file. Binary names alone
// cannot distinguish the fuzz targets from similarly named integration tests.
fn crate_root<'a>(deps: &'a str, workspace: &Path) -> io::Result<&'a Path> {
    let inputs = deps
        .lines()
        .next()
        .and_then(|line| line.split_once(": "))
        .map(|(_, inputs)| inputs)
        .ok_or_else(|| io::Error::other("missing rustc dependency list"))?;
    let root = workspace.to_string_lossy().replace(' ', "\\ ") + "/";
    let relative = inputs.strip_prefix(&root).unwrap_or(inputs);
    let name = relative
        .split_ascii_whitespace()
        .next()
        .ok_or_else(|| io::Error::other("missing crate root"))?;
    let path = Path::new(name);
    if path.is_absolute()
        || path.extension().is_none_or(|ext| ext != "rs")
        || path.starts_with("..")
    {
        return Err(io::Error::other(format!("unexpected crate root {name:?}")));
    }
    Ok(path)
}

fn is_fuzzer(exe: &Path, workspace: &Path) -> io::Result<bool> {
    let deps = fs::read_to_string(exe.with_extension("d"))?;
    let path = crate_root(&deps, workspace)?;
    if !path.starts_with("fuzz") {
        if env::current_dir()? == workspace.join("fuzz") {
            return Err(io::Error::other("unrecognized fuzz dependency path"));
        }
        return Ok(false);
    }
    let native = libfuzzer_entry(&fs::read_to_string(workspace.join(path))?)?;
    if native && !path.starts_with("fuzz/fuzz_targets") && !path.starts_with("fuzz/stdin_smoke") {
        return Err(io::Error::other("unexpected native fuzz target location"));
    }
    Ok(native)
}

fn main() -> io::Result<()> {
    let mut args = env::args_os().skip(1);
    let exe = args
        .next()
        .ok_or_else(|| io::Error::other("expected Cargo test executable"))?;
    let cwd = env::current_dir()?;
    let workspace = cwd
        .ancestors()
        .find(|dir| dir.join("fuzz/Cargo.toml").is_file())
        .ok_or_else(|| io::Error::other("run in the Velvet Ballistics workspace"))?;
    let mut command = Command::new(&exe);
    if is_fuzzer(Path::new(&exe), workspace)? {
        if args.next().is_some() {
            return Err(io::Error::other(
                "unexpected arguments for libFuzzer smoke run",
            ));
        }
        command.args(["-seed=1", "-runs=1", "-timeout=30"]);
        writeln!(io::stderr().lock(), "[bounded libFuzzer] {command:?}")?;
    } else {
        command.args(args);
    }
    Err(command.exec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounds_native_fuzzers_in_both_source_directories() {
        for source in [
            include_str!("../fuzz/fuzz_targets/canonical_digest_ask.rs"),
            include_str!("../fuzz/stdin_smoke/boundary_evidence_reference.rs"),
        ] {
            assert!(matches!(libfuzzer_entry(source), Ok(true)));
        }
    }

    #[test]
    fn preserves_the_standard_harness() {
        assert!(matches!(
            libfuzzer_entry(include_str!("../fuzz/stdin_smoke/admission_fuzz.rs")),
            Ok(false)
        ));
    }

    #[test]
    fn identifies_crate_roots_and_rejects_remapped_paths() {
        let root = Path::new("/tmp/sample repo");
        let path = Path::new("fuzz/stdin_smoke/example.rs");
        for deps in [
            "test.d: fuzz/stdin_smoke/example.rs other.rs",
            r"test.d: /tmp/sample\ repo/fuzz/stdin_smoke/example.rs",
        ] {
            assert_eq!(crate_root(deps, root).ok(), Some(path));
        }
        assert!(crate_root("test.d: /remapped/fuzz/target.rs", root).is_err());
        assert!(crate_root("test.d: ", root).is_err());
        assert!(crate_root("", root).is_err());
    }

    #[test]
    fn rejects_partial_entry_points() {
        assert!(libfuzzer_entry("#![no_main]").is_err());
        assert!(libfuzzer_entry("#![no_main]\n#[cfg(test)]\nfuzz_target!(|data| {});").is_err());
        assert!(libfuzzer_entry("fuzz_target!(|data| {});").is_err());
    }
}
