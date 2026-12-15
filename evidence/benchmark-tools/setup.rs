//! Verify immutable benchmark inputs and identify the host.
use super::*;
use std::os::unix::fs::PermissionsExt;

const NIGHTLY: &str = "nightly-2026-04-28";
const BUILD: &str = "RUSTFLAGS=-Dwarnings CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=2 cargo bench --locked --no-run -p velvet-ballistics-workspace-tests --bench velvet_ballistics --message-format=json";

pub struct Options {
    pub baseline: String,
    pub candidate: String,
    pub output: PathBuf,
    pub prefix: String,
    pub policy: PathBuf,
    pub cpu: u32,
    pub callgrind: bool,
    pub preflight: bool,
}

impl Options {
    pub fn parse() -> Result<Self> {
        let mut args = std::env::args().skip(1);
        let mut options = std::collections::BTreeMap::new();
        let mut callgrind = false;
        let mut preflight = false;
        while let Some(flag) = args.next() {
            if flag == "--callgrind" && !callgrind {
                callgrind = true;
            } else if flag == "--preflight" && !preflight {
                preflight = true;
            } else if matches!(
                flag.as_str(),
                "--baseline"
                    | "--candidate"
                    | "--output"
                    | "--prebuilt-prefix"
                    | "--cpu"
                    | "--policy-binary"
            ) {
                require(
                    options
                        .insert(flag, args.next().ok_or("missing argument")?)
                        .is_none(),
                    "duplicate argument",
                )?;
            } else {
                return Err(format!("unknown argument {flag}").into());
            }
        }
        let mut take = |name: &str| {
            options
                .remove(name)
                .ok_or_else(|| format!("missing {name}"))
        };
        let baseline = take("--baseline")?;
        let candidate = take("--candidate")?;
        for rev in [&baseline, &candidate] {
            require(
                hex(rev, 40)
                    && query(
                        "git",
                        &["rev-parse", "--verify", &format!("{rev}^{{commit}}")],
                    )? == *rev,
                "expected full commit SHA",
            )?;
        }
        require(
            baseline != candidate
                && query("git", &["merge-base", &baseline, &candidate])? == baseline,
            "expected distinct ancestor baseline",
        )?;
        let output = PathBuf::from(take("--output")?);
        let output = output
            .parent()
            .ok_or("missing output parent")?
            .canonicalize()?
            .join(output.file_name().ok_or("missing output name")?);
        require(
            !output.starts_with(std::env::current_dir()?) && !output.exists(),
            "use a new output outside the checkout",
        )?;
        let prefix = take("--prebuilt-prefix")?;
        require(
            Path::new(&prefix).is_absolute(),
            "prebuilt prefix must be absolute",
        )?;
        let policy = PathBuf::from(take("--policy-binary")?).canonicalize()?;
        require(
            policy.is_file() && policy.metadata()?.permissions().mode() & 0o111 != 0,
            "expected executable benchmark-policy",
        )?;
        let cpu: u32 = take("--cpu")?.parse()?;
        require(
            query("taskset", &["-c", &cpu.to_string(), "true"])?.is_empty(),
            "invalid CPU",
        )?;
        if !callgrind {
            require(
                Path::new("/sys/bus/event_source/devices/cpu").exists(),
                "no hardware PMU",
            )?;
        }
        Ok(Self {
            baseline,
            candidate,
            output,
            prefix,
            policy,
            cpu,
            callgrind,
            preflight,
        })
    }

    pub fn governor(&self) -> Result<String> {
        let file = PathBuf::from(format!(
            "/sys/devices/system/cpu/cpu{}/cpufreq/scaling_governor",
            self.cpu
        ));
        if self.callgrind && !file.exists() {
            return Ok("unavailable: host cpufreq interface absent".into());
        }
        let gov = fs::read_to_string(file)?;
        require(gov.trim() == "performance", "expected performance governor")?;
        Ok(gov.trim().into())
    }

    pub fn metadata(&self) -> Result<Value> {
        let cpuinfo = fs::read_to_string("/proc/cpuinfo")?;
        let mut model = None;
        for block in cpuinfo.split("\n\n") {
            let field = |name: &str| {
                block
                    .lines()
                    .filter_map(|s| s.split_once(':'))
                    .find(|(k, _)| k.trim() == name)
                    .map(|(_, v)| v.trim())
            };
            if field("processor") == Some(&self.cpu.to_string()) {
                model = field("model name");
                break;
            }
        }
        let (tool, source, extra) = if self.callgrind {
            (
                "valgrind",
                "Valgrind Callgrind simulated user-mode Ir totals for entire process; no hardware-counter signoff",
                " --callgrind",
            )
        } else {
            (
                "perf",
                "perf stat hardware instructions:u, whole process",
                "",
            )
        };
        let command = format!(
            "bash evidence/benchmark-tools/capture.sh --baseline {} --candidate {} --cpu {} --output /tmp/vb-bench-new --prebuilt-prefix /tmp/vb-bench --policy-binary /tmp/benchmark-policy{extra}",
            self.baseline, self.candidate, self.cpu
        );
        let a = self.receipt("A", &self.baseline)?;
        let b = self.receipt("B", &self.candidate)?;
        for key in ["criterion", "profile", "features"] {
            require(a[key] == b[key], &format!("A/B {key} mismatch"))?;
        }
        Ok(
            json!({"cpu":self.cpu,"cpu_model":model.ok_or("unknown CPU")?,"cpu_governor":self.governor()?,
            "kernel_version":query("uname",&["-r"])?,"rustc":query("rustup",&["run",NIGHTLY,"rustc","--version"])?,
            "instruction_source":source,"instrument_version":query(tool,&["--version"])?,"heaptrack":query("heaptrack",&["--version"])?,
            "protocol":"AB BA AB BA AB BA, same CPU. No discarded rounds.","command": command,"builds":{"A":a,"B":b}}),
        )
    }

    fn receipt(&self, side: &str, rev: &str) -> Result<Value> {
        let binary = PathBuf::from(format!("{}-{side}", self.prefix));
        let log = PathBuf::from(format!("{}{side}.json", self.prefix));
        let digest = sha(&binary)?;
        let expected = fs::read_to_string(format!("{}-{side}.sha256", self.prefix))?;
        require(
            fs::metadata(&binary)?.permissions().mode() & 0o111 != 0
                && expected.split_whitespace().next() == Some(&digest),
            "binary SHA or permissions mismatch",
        )?;
        let mut artifact = None;
        let mut finished = false;
        for line in fs::read_to_string(&log)?.lines() {
            let event: Value = serde_json::from_str(line)?;
            if event["reason"] == "build-finished" {
                finished = event["success"] == true;
            }
            if event["target"]["kind"] == json!(["bench"])
                && event["target"]["name"] == "velvet_ballistics"
                && event["executable"].is_string()
            {
                require(
                    artifact.is_none() && event["fresh"] == false,
                    "expected one freshly built benchmark",
                )?;
                artifact = Some(event);
            }
        }
        require(finished, "incomplete or failed build")?;
        let artifact = artifact.ok_or("missing bench artifact")?;
        let manifest = Path::new(
            artifact["manifest_path"]
                .as_str()
                .ok_or("missing manifest")?,
        )
        .canonicalize()?;
        let tree = manifest.ancestors().nth(3).ok_or("missing tree")?;
        let harness = tree.join("crates/workspace_tests/benches/velvet_ballistics.rs");
        require(
            harness
                == Path::new(
                    artifact["target"]["src_path"]
                        .as_str()
                        .ok_or("missing harness")?,
                )
                .canonicalize()?,
            "wrong harness",
        )?;
        let version = output(Command::new("rustc").arg("--version").current_dir(tree))?;
        require(
            version == query("rustup", &["run", NIGHTLY, "rustc", "--version"])?,
            "wrong compiler",
        )?;
        validate_snapshot(tree, rev)?;
        let lock = tree.join("Cargo.lock");
        let text = fs::read_to_string(&lock)?;
        let mut versions = text
            .split("[[package]]")
            .filter(|block| block.lines().any(|l| l == "name = \"criterion\""))
            .filter_map(|block| {
                block
                    .lines()
                    .find_map(|l| l.strip_prefix("version = \"")?.strip_suffix('"'))
            });
        let criterion = versions.next().ok_or("missing Criterion")?;
        require(versions.next().is_none(), "ambiguous Criterion version")?;
        let executable = Path::new(
            artifact["executable"]
                .as_str()
                .ok_or("missing executable")?,
        );
        Ok(
            json!({"commit":rev,"binary_sha256":digest,"lock_sha256":sha(&lock)?,"harness_sha256":sha(&harness)?,
            "criterion":criterion,"cargo_log_sha256":sha(&log)?,"command":BUILD,"profile":artifact["profile"],"features":artifact["features"],
            "artifact_name":executable.file_name().and_then(|n|n.to_str()).ok_or("no artifact name")?}),
        )
    }
}

// No index or checkout is required in the build tree. Hash the exact tracked files without filters.
fn validate_snapshot(tree: &Path, rev: &str) -> Result<()> {
    let listing = query(
        "git",
        &[
            "ls-tree",
            "-rz",
            rev,
            "--",
            "Cargo.toml",
            "Cargo.lock",
            "rust-toolchain.toml",
            ".cargo",
            "crates",
            "fuzz",
        ],
    )?;
    let entries: Vec<_> = listing
        .split_terminator('\0')
        .map(|line| line.split_once('\t').ok_or("bad tree entry"))
        .collect::<std::result::Result<_, _>>()?;
    require(!entries.is_empty(), "empty source snapshot")?;
    for batch in entries.chunks(128) {
        let mut cmd = Command::new("git");
        cmd.args(["hash-object", "--no-filters", "--"]);
        for &(header, name) in batch {
            let file = tree.join(name);
            require(
                (header.starts_with("100644 blob ") || header.starts_with("100755 blob "))
                    && fs::symlink_metadata(&file)?.is_file(),
                &format!("expected regular file {name}"),
            )?;
            cmd.arg(file);
        }
        let hashes = output(&mut cmd)?;
        require(hashes.lines().count() == batch.len(), "incomplete snapshot")?;
        for ((header, name), hash) in batch.iter().zip(hashes.lines()) {
            require(
                header.split_whitespace().last() == Some(hash),
                &format!("file differs from {rev}: {name}"),
            )?;
        }
    }
    Ok(())
}
