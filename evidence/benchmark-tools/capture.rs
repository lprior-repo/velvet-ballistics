//! Collect interleaved Criterion samples for the release performance budget.
#![forbid(unsafe_code)]
#![recursion_limit = "256"]

use serde_json::{Value, json};
use setup::Options;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
};
mod policy;
mod report;
mod setup;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
type Metric = (&'static str, &'static str, u8);
const METRICS: [Metric; 3] = [
    (
        "bench_engine_step_once_save_const_single_transition",
        "runtime_core",
        3,
    ),
    ("ipc_frame_decode", "storage_ipc", 5),
    (
        "engine_run_until_blocked_budget_10_small_workflow",
        "runtime_core",
        3,
    ),
];

fn require(ok: bool, error: &str) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(error.to_owned().into())
    }
}
fn hex(s: &str, n: usize) -> bool {
    s.len() == n
        && s.bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}
fn read_json(path: &Path) -> Result<Value> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}
fn write_json(path: &Path, v: &Value) -> Result<()> {
    fs::write(path, format!("{}\n", serde_json::to_string_pretty(v)?))?;
    Ok(())
}
fn output(command: &mut Command) -> Result<String> {
    let result = command.output()?;
    require(
        result.status.success(),
        &format!(
            "{} failed: {}",
            command.get_program().to_string_lossy(),
            String::from_utf8_lossy(&result.stderr)
        ),
    )?;
    Ok(String::from_utf8(result.stdout)?.trim().into())
}
fn query(tool: &str, args: &[&str]) -> Result<String> {
    output(Command::new(tool).args(args))
}
fn sha(path: &Path) -> Result<String> {
    let result = output(Command::new("sha256sum").arg("--").arg(path))?;
    let hash = result.split_whitespace().next().ok_or("no SHA")?;
    require(hex(hash, 64), "invalid SHA")?;
    Ok(hash.into())
}
fn logged(cmd: &mut Command, log: &Path) -> Result<()> {
    println!("Running {cmd:?}");
    let file = fs::File::create_new(log)?;
    let status = cmd.stdout(file.try_clone()?).stderr(file).status()?;
    require(
        status.success(),
        &format!("{status}, inspect {}", log.display()),
    )
}
fn trace(scratch: &Path, metric: &str) -> Result<PathBuf> {
    let mut traces = Vec::new();
    for entry in scratch.read_dir()? {
        let path = entry?.path();
        if path
            .file_name()
            .is_some_and(|s| s.to_string_lossy().starts_with(&format!("{metric}.data")))
        {
            traces.push(path);
        }
    }
    require(traces.len() == 1, "expected a single allocation trace")?;
    traces.pop().ok_or("missing allocation trace".into())
}

fn perf(cmd: &mut Command, csv: &Path) {
    cmd.args([
        "perf",
        "stat",
        "--no-big-num",
        "-x",
        ";",
        "-e",
        "instructions:u",
        "-o",
    ])
    .arg(csv)
    .arg("--");
}

fn pinned(cpu: u32) -> Command {
    let mut cmd = Command::new("taskset");
    cmd.arg("-c").arg(cpu.to_string());
    cmd
}

fn measure(
    options: &Options,
    spec: Metric,
    dir: &Path,
    scratch: &Path,
    meta: &Value,
) -> Result<()> {
    let (metric, group, _) = spec;
    fs::create_dir(dir)?;
    let run = |side: &str, label: &str, mut cmd: Command, instrument: bool| -> Result<()> {
        require(
            meta["cpu_governor"] == options.governor()?,
            "governor changed",
        )?;
        cmd.arg(format!("{}-{side}", options.prefix))
            .arg(format!("^{group}/{metric};"))
            .args(["--bench", "--noplot"]);
        if instrument {
            cmd.args([
                "--sample-size",
                "10",
                "--warm-up-time",
                "1",
                "--measurement-time",
                "1",
                "--nresamples",
                "1000",
            ]);
        } else {
            cmd.args([
                "--sample-size",
                "100",
                "--warm-up-time",
                "3",
                "--measurement-time",
                "5",
            ]);
        }
        cmd.env("RAYON_NUM_THREADS", "1")
            .env("CRITERION_HOME", dir.join(label))
            .current_dir(scratch);
        logged(&mut cmd, &dir.join(format!("{label}.log")))
    };
    for round in 1..=6 {
        for side in if round % 2 == 1 {
            ["A", "B"]
        } else {
            ["B", "A"]
        } {
            run(side, &format!("{side}{round}"), pinned(options.cpu), false)?;
        }
    }
    for side in ["A", "B"] {
        let mut cmd = pinned(options.cpu);
        if options.callgrind {
            let data = scratch.join(format!("{metric}-{side}.callgrind"));
            cmd.args(["valgrind", "--tool=callgrind", "--error-exitcode=73"])
                .arg(format!("--callgrind-out-file={}", data.display()));
            run(side, &format!("{side}-callgrind"), cmd, true)?;
        } else {
            perf(&mut cmd, &dir.join(format!("{side}-perf.csv")));
            run(side, &format!("{side}-perf"), cmd, true)?;
        }
    }
    let mut cmd = pinned(options.cpu);
    cmd.args(["heaptrack", "--record-only", "--output"])
        .arg(scratch.join(format!("{metric}.data")))
        .arg("--");
    run("B", "B-heap", cmd, true)?;
    logged(
        Command::new("heaptrack_print")
            .arg("-f")
            .arg(trace(scratch, metric)?)
            .arg("-H")
            .arg(dir.join("histogram.txt"))
            .current_dir(scratch),
        &dir.join("heaptrack.txt"),
    )
}

// Recompute all claims against a saved capture without invoking a benchmark or changing files.
fn replay(out: &Path) -> Result<()> {
    let bundle = out.join("bundle");
    let claims = fs::read_to_string(bundle.join("evidence/benchmark-evidence.jsonl"))?;
    let mut rows = claims.lines();
    for metric in METRICS {
        let claim: Value = serde_json::from_str(rows.next().ok_or("missing claim")?)?;
        let summary = Path::new(claim["summary"].as_str().ok_or("missing summary")?);
        let path = summary
            .parent()
            .and_then(Path::parent)
            .and_then(Path::to_str)
            .ok_or("invalid run path")?;
        let root = bundle.join(path);
        let meta = read_json(&root.join("provenance.json"))?;
        let sim = meta["instruction_source"]
            .as_str()
            .is_some_and(|s| s.contains("Callgrind"));
        let checked = report::report(
            &root.join(metric.0),
            &out.join("instrumentation"),
            metric,
            &meta,
            path,
            sim,
            false,
        )?;
        require(
            checked == claim,
            &format!("unexpected claim for {}", metric.0),
        )?;
        println!("Verified {}", metric.0);
    }
    require(rows.next().is_none(), "unexpected additional claim")
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if let [mode, path] = args.as_slice()
        && mode == "--replay"
    {
        return replay(Path::new(path));
    }
    let options = Options::parse()?;
    let meta = options.metadata()?;
    if options.preflight {
        println!("{}", serde_json::to_string_pretty(&meta)?);
        return Ok(());
    }
    fs::create_dir(&options.output)?;
    let scratch = options.output.join("instrumentation");
    fs::create_dir(&scratch)?;
    if !options.callgrind {
        let csv = scratch.join("probe.csv");
        let mut cmd = pinned(options.cpu);
        perf(&mut cmd, &csv);
        logged(cmd.arg("true"), &scratch.join("probe.log"))?;
        report::perf(&csv)?;
    }
    let bundle = options.output.join("bundle");
    let path = format!(
        "evidence/benchmark-runs/{:.12}-{}",
        options.candidate,
        query("date", &["-u", "+%Y%m%dT%H%M%SZ"])?
    );
    let root = bundle.join(&path);
    fs::create_dir_all(&root)?;
    write_json(&root.join("provenance.json"), &meta)?;
    let mut rows = Vec::new();
    for metric in METRICS {
        let dir = root.join(metric.0);
        measure(&options, metric, &dir, &scratch, &meta)?;
        rows.push(report::report(
            &dir,
            &scratch,
            metric,
            &meta,
            &path,
            options.callgrind,
            true,
        )?);
    }
    require(
        options.metadata()? == meta,
        "build or host metadata changed",
    )?;
    let mut file = fs::File::create_new(bundle.join("evidence/benchmark-evidence.jsonl"))?;
    for claim in rows {
        writeln!(file, "{claim}")?;
    }
    file.sync_all()?;
    policy::policy(&options, &bundle)?;
    println!("Validated bundle {}", bundle.display());
    Ok(())
}
