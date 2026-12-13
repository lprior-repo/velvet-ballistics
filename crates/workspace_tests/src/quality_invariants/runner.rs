//! Runs the invariant contract: scan-routed IDs go to `scans`, behavioral IDs go to nextest.

use super::{bindings, scans};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::fs::File;
use std::io::{self, Write};
use std::os::fd::AsFd;
use std::process::{Command, ExitCode, Stdio};

const CONTRACT: &str = "contracts/invariants.yaml";
const USAGE: &str = "usage: quality-invariants <invariants|forbidden-scan|hotpath-scan> [--changed] [--crate pkg] [--pattern name]";
const SCAN_IDS: &[&str] = &[
    "no_runtime_yaml",
    "no_runtime_json",
    "no_runtime_http",
    "no_hot_path_formatting",
    "no_hot_path_allocation",
    "no_unchecked_indexing",
    "no_unchecked_arithmetic",
    "no_unchecked_casts",
    "no_ignored_result",
    "no_unwrap_in_hot_path",
    "no_unsafe_in_first_party",
    "no_panic_in_first_party",
];

#[derive(Deserialize)]
struct Contract {
    invariants: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    id: String,
}

#[derive(Default)]
struct Options {
    changed: bool,
    crate_name: Option<String>,
    pattern: Option<String>,
}

pub(crate) fn run(argv: &[String]) -> ExitCode {
    let outcome = match argv.split_first() {
        Some((command, rest)) => Options::parse(rest).and_then(|opts| dispatch(command, opts)),
        None => Err(USAGE.to_owned()),
    };
    let report = outcome.unwrap_or_else(|error| json!({"status": "fail", "error": error}));
    let written = writeln!(io::stdout().lock(), "{report}").is_ok();
    if passed(&report) && written {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

impl Options {
    fn parse(args: &[String]) -> Result<Self, String> {
        let mut opts = Self::default();
        let mut rest = args.iter();
        while let Some(arg) = rest.next() {
            match arg.as_str() {
                "--changed" => opts.changed = true,
                "--crate" => opts.crate_name = Some(flag_value(&mut rest, arg)?),
                "--pattern" => opts.pattern = Some(flag_value(&mut rest, arg)?),
                other => return Err(format!("unknown argument `{other}`; {USAGE}")),
            }
        }
        Ok(opts)
    }

    fn scan_args(&self) -> Vec<String> {
        let mut args = Vec::new();
        if self.changed {
            args.push("--changed".to_owned());
        }
        if let Some(name) = &self.crate_name {
            args.extend(["--crate".to_owned(), name.clone()]);
        }
        if let Some(name) = &self.pattern {
            args.extend(["--pattern".to_owned(), name.clone()]);
        }
        args
    }
}

fn flag_value(rest: &mut std::slice::Iter<'_, String>, flag: &str) -> Result<String, String> {
    rest.next()
        .cloned()
        .ok_or_else(|| format!("{flag} requires a value"))
}

fn dispatch(command: &str, opts: Options) -> Result<Value, String> {
    match command {
        "forbidden-scan" | "hotpath-scan" => {
            let result = scans::scan(command, &opts.scan_args())?;
            Ok(json!({"status": verdict(passed(&result)), "command": command, "result": result}))
        }
        "invariants" => invariants(&opts),
        other => Err(format!("unknown command `{other}`; {USAGE}")),
    }
}

fn invariants(opts: &Options) -> Result<Value, String> {
    let ids = load_ids()?;
    let targets: Vec<&String> = match &opts.pattern {
        Some(id) => {
            let found: Vec<&String> = ids.iter().filter(|known| *known == id).collect();
            if found.is_empty() {
                return Err(format!("unknown invariant id `{id}`"));
            }
            found
        }
        None => ids.iter().collect(),
    };
    let args = opts.scan_args();
    let mut all_ok = true;
    let mut scan_reports = Vec::new();
    let mut behavioral = Vec::new();
    let mut filtersets = Vec::new();
    for id in &targets {
        if SCAN_IDS.contains(&id.as_str()) {
            let result = scans::scan(id, &args)?;
            all_ok &= passed(&result);
            scan_reports.push(json!({"id": id, "status": verdict(passed(&result)), "result": result}));
            continue;
        }
        for filter in behavioral_filters(id)? {
            let (matched, ignored) = list_matches(filter)?;
            if matched == 0 {
                return Err(format!("binding for `{id}` selects no tests: {filter}"));
            }
            if ignored > 0 {
                return Err(format!("binding for `{id}` selects {ignored} ignored test(s): {filter}"));
            }
            behavioral.push(json!({"id": id, "filter": filter, "matched": matched}));
            filtersets.push(format!("({filter})"));
        }
    }

    let nextest = if filtersets.is_empty() {
        Value::Null
    } else {
        let filterset = filtersets.join(" | ");
        let ok = run_nextest(&filterset)?;
        all_ok &= ok;
        json!({"status": verdict(ok), "filterset": filterset, "filters": filtersets.len()})
    };

    Ok(json!({
        "status": verdict(all_ok),
        "command": "invariants",
        "checked": targets.len(),
        "scans": scan_reports,
        "behavioral": behavioral,
        "nextest": nextest,
    }))
}

fn load_ids() -> Result<Vec<String>, String> {
    let text = std::fs::read_to_string(CONTRACT)
        .map_err(|error| format!("read {CONTRACT}: {error}"))?;
    let contract: Contract =
        serde_yaml::from_str(&text).map_err(|error| format!("parse {CONTRACT}: {error}"))?;
    let ids: Vec<String> = contract.invariants.into_iter().map(|e| e.id).collect();
    let mut seen = HashSet::new();
    if let Some(duplicate) = ids.iter().find(|id| !seen.insert(id.as_str())) {
        return Err(format!("duplicate invariant id `{duplicate}`"));
    }
    if let Some(missing) = SCAN_IDS.iter().find(|id| !seen.contains(*id)) {
        return Err(format!("expected invariant id missing from contract: `{missing}`"));
    }
    drop(seen);
    Ok(ids)
}

fn behavioral_filters(id: &str) -> Result<&'static [&'static str], String> {
    match bindings::filters(id) {
        Some(filters) if !filters.is_empty() => Ok(filters),
        _ => Err(format!("no behavioral binding for invariant `{id}`")),
    }
}

/// Returns `(matched, ignored)` test counts for a nextest filterset, via `nextest list` JSON.
fn list_matches(filter: &str) -> Result<(usize, usize), String> {
    let output = Command::new("cargo")
        .args(["nextest", "list", "--workspace", "--all-features", "--message-format", "json", "-E"])
        .arg(filter)
        .output()
        .map_err(|error| format!("spawn cargo nextest list: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "cargo nextest list failed for `{filter}`: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let listing: Value = serde_json::from_slice(&output.stdout)
        .map_err(|error| format!("parse nextest list json for `{filter}`: {error}"))?;
    let suites = listing
        .get("rust-suites")
        .and_then(Value::as_object)
        .ok_or("nextest list json has no rust-suites")?;
    let cases = suites
        .values()
        .filter_map(|suite| suite.get("testcases").and_then(Value::as_object))
        .flat_map(|testcases| testcases.values())
        .filter(|case| {
            case.get("filter-match")
                .and_then(|m| m.get("status"))
                .and_then(Value::as_str)
                == Some("matches")
        });
    let (mut matched, mut ignored) = (0_usize, 0_usize);
    for case in cases {
        matched = matched.saturating_add(1);
        if case.get("ignored").and_then(Value::as_bool) == Some(true) {
            ignored = ignored.saturating_add(1);
        }
    }
    Ok((matched, ignored))
}

fn run_nextest(filterset: &str) -> Result<bool, String> {
    // Child stdout must not corrupt the JSON report on our stdout; send it to our stderr.
    let stderr_fd = io::stderr()
        .as_fd()
        .try_clone_to_owned()
        .map_err(|error| format!("dup stderr: {error}"))?;
    let status = Command::new("cargo")
        .args(["nextest", "run", "--workspace", "--all-features", "--no-tests=fail", "-E"])
        .arg(filterset)
        .stdout(Stdio::from(File::from(stderr_fd)))
        .status()
        .map_err(|error| format!("spawn cargo nextest run: {error}"))?;
    Ok(status.success())
}

fn passed(report: &Value) -> bool {
    report.get("status").and_then(Value::as_str) == Some("pass")
}

fn verdict(ok: bool) -> &'static str {
    if ok { "pass" } else { "fail" }
}
