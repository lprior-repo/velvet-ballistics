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
}

fn flag_value(rest: &mut std::slice::Iter<'_, String>, flag: &str) -> Result<String, String> {
    rest.next()
        .cloned()
        .ok_or_else(|| format!("{flag} requires a value"))
}

fn dispatch(command: &str, opts: Options) -> Result<Value, String> {
    match command {
        "forbidden-scan" | "hotpath-scan" => {
            let rules: Vec<_> = SCAN_IDS
                .iter()
                .copied()
                .filter(|rule| rule.contains("hot_path") == (command == "hotpath-scan"))
                .collect();
            let result = scans::scan(
                &rules,
                opts.changed,
                opts.crate_name.as_deref(),
                opts.pattern.as_deref(),
            )?;
            let status = result.get("status").ok_or("scan missing status")?;
            Ok(json!({"status": status, "command": command, "result": result}))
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
    if opts.changed || opts.crate_name.is_some() {
        return Err("invariants requires the complete workspace".into());
    }
    let mut rules = Vec::new();
    let mut bindings = Vec::new();
    for id in &targets {
        if SCAN_IDS.contains(&id.as_str()) {
            rules.push(id.as_str());
        } else {
            for filter in behavioral_filters(id)? {
                bindings.push((id, *filter));
            }
        }
    }
    let scan_reports = if rules.is_empty() {
        Value::Null
    } else {
        scans::scan(&rules, false, None, None)?
    };
    let mut all_ok = rules.is_empty() || passed(&scan_reports);
    let mut behavioral = Vec::new();
    let filtersets: Vec<_> = bindings
        .iter()
        .map(|(_, filter)| format!("({filter})"))
        .collect();
    let nextest = if filtersets.is_empty() {
        Value::Null
    } else {
        let filterset = filtersets.join(" | ");
        let listing = list_matches(&filterset)?;
        for (id, filter) in bindings {
            let (package, leaf) = filter
                .strip_prefix("package(")
                .and_then(|s| s.strip_suffix(')'))
                .and_then(|s| s.split_once(") & test("))
                .ok_or_else(|| format!("invalid binding: {filter}"))?;
            let Some(ignored) = listing.get(&(package.to_owned(), leaf.to_owned())) else {
                return Err(format!("binding for {id} selects no test: {filter}"));
            };
            if *ignored {
                return Err(format!("ignored test for {id}: {filter}"));
            }
            behavioral.push(json!({"id": id, "filter": filter}));
        }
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
    let text =
        std::fs::read_to_string(CONTRACT).map_err(|error| format!("read {CONTRACT}: {error}"))?;
    let contract: Contract =
        serde_yaml::from_str(&text).map_err(|error| format!("parse {CONTRACT}: {error}"))?;
    let ids: Vec<String> = contract.invariants.into_iter().map(|e| e.id).collect();
    let mut seen = HashSet::new();
    if let Some(duplicate) = ids.iter().find(|id| !seen.insert(id.as_str())) {
        return Err(format!("duplicate invariant id `{duplicate}`"));
    }
    if let Some(missing) = SCAN_IDS.iter().find(|id| !seen.contains(*id)) {
        return Err(format!(
            "expected invariant id missing from contract: `{missing}`"
        ));
    }
    if ids.len() != SCAN_IDS.len().saturating_add(27) {
        return Err("invariant contract does not cover all scan and behavioral rules".into());
    }
    Ok(ids)
}

fn behavioral_filters(id: &str) -> Result<&'static [&'static str], String> {
    match bindings::filters(id) {
        Some(filters) if !filters.is_empty() => Ok(filters),
        _ => Err(format!("no behavioral binding for invariant `{id}`")),
    }
}

type Inventory = std::collections::BTreeMap<(String, String), bool>;

fn list_matches(filter: &str) -> Result<Inventory, String> {
    let output = Command::new("cargo")
        .args([
            "nextest",
            "list",
            "--workspace",
            "--all-features",
            "--message-format",
            "json",
            "-E",
        ])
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
    let mut found = Inventory::new();
    for suite in suites.values() {
        let package = suite
            .get("package-name")
            .and_then(Value::as_str)
            .ok_or("missing package")?;
        let cases = suite
            .get("testcases")
            .and_then(Value::as_object)
            .ok_or("missing testcases")?;
        for (name, case) in cases {
            if case.pointer("/filter-match/status").and_then(Value::as_str) != Some("matches") {
                continue;
            }
            let ignored = case
                .get("ignored")
                .and_then(Value::as_bool)
                .ok_or("missing ignore status")?;
            let leaf = name.rsplit("::").next().ok_or("missing test name")?;
            found
                .entry((package.to_owned(), leaf.to_owned()))
                .and_modify(|flag| *flag |= ignored)
                .or_insert(ignored);
        }
    }
    Ok(found)
}

fn run_nextest(filterset: &str) -> Result<bool, String> {
    let stderr_fd = io::stderr()
        .as_fd()
        .try_clone_to_owned()
        .map_err(|error| format!("dup stderr: {error}"))?;
    let status = Command::new("cargo")
        .args([
            "nextest",
            "run",
            "--workspace",
            "--all-features",
            "--no-tests=fail",
            "-E",
        ])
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
