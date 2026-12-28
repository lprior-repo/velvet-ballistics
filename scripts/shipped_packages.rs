//! The packages that cargo builds into a crate, asked of `cargo tree`. No manifest is read
//! here, so it does not matter how a dependency is written or through which crate it comes.
use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

/// Release targets. A dependency under `cfg(unix)` or `cfg(windows)` is in one of them.
const TARGETS: &[&str] = &[
    "x86_64-unknown-linux-gnu",
    "aarch64-unknown-linux-gnu",
    "aarch64-apple-darwin",
    "x86_64-pc-windows-msvc",
];

/// What a normal build of the crate contains, with every feature on.
pub(crate) fn shipped(root: &Path, crate_name: &str) -> Result<BTreeSet<String>, String> {
    tree(root, crate_name, "normal,build", None)
}

/// The same with the dependencies of its tests and of its Kani harnesses.
pub(crate) fn with_tests_and_proofs(
    root: &Path,
    crate_name: &str,
) -> Result<BTreeSet<String>, String> {
    tree(root, crate_name, "normal,build,dev", Some("--cfg kani"))
}

fn tree(
    root: &Path,
    crate_name: &str,
    edges: &str,
    flags: Option<&str>,
) -> Result<BTreeSet<String>, String> {
    let mut command = Command::new("cargo");
    command.current_dir(root).args(["tree", "--all-features"]);
    command.args(["--prefix", "none", "--format", "{p}"]);
    command.args(["--edges", edges, "--package", crate_name]);
    if root.join("Cargo.lock").is_file() {
        command.arg("--locked");
    }
    for target in TARGETS {
        command.args(["--target", target]);
    }
    if let Some(flags) = flags {
        command
            .env("RUSTFLAGS", flags)
            .env_remove("CARGO_ENCODED_RUSTFLAGS");
    }
    let output = command
        .output()
        .map_err(|error| format!("cargo tree of {crate_name} did not start: {error}"))?;
    if !output.status.success() {
        let reason = String::from_utf8_lossy(&output.stderr).into_owned();
        return Err(format!("cargo tree of {crate_name} failed: {reason}"));
    }
    let listed = String::from_utf8_lossy(&output.stdout).into_owned();
    let names = listed.lines().flat_map(names).collect::<BTreeSet<_>>();
    if names.contains(crate_name) {
        Ok(names)
    } else {
        Err(format!("cargo tree does not list {crate_name} itself"))
    }
}

/// `name v1.0.0 (/path/to/directory)`: the package, and the directory it was renamed in.
fn names(line: &str) -> Vec<String> {
    let package = line.split(' ').next();
    let path = line
        .split_once(" (")
        .and_then(|(_, path)| path.split(')').next());
    let directory = path.and_then(|path| path.rsplit('/').next());
    let names = package.into_iter().chain(directory);
    names
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Whether a cargo configuration sets `cfg(kani)`, which would ship the Kani dependencies.
pub(crate) fn sets_kani(config: &str) -> bool {
    let code = config
        .lines()
        .map(|line| line.split('#').next().unwrap_or_default())
        .flat_map(str::chars)
        .filter(|ch| !ch.is_whitespace() && !matches!(ch, '"' | '\'' | ','))
        .collect::<String>();
    code.contains("--cfgkani") || code.contains("--cfg=kani")
}
