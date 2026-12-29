#![forbid(unsafe_code)]

#[path = "dst-verus/callers.rs"]
mod callers;
#[path = "dst-verus/identity.rs"]
mod identity;
#[path = "dst-verus/kernel.rs"]
mod kernel;
#[path = "dst-verus/retry.rs"]
mod retry;
#[path = "dst-verus/terminal.rs"]
mod terminal;
#[path = "dst-verus/timer.rs"]
mod timer;
#[path = "dst-verus/writer.rs"]
mod writer;

#[path = "dst-verus/capacity.rs"]
mod capacity;
use capacity::{queue, reservation};
#[path = "dst-verus/state.rs"]
mod state;
use state::{direct, frame, runtime};
#[path = "dst-verus/engine.rs"]
mod engine;
use engine::{signal_mark, step_budget};
use serde::Deserialize;
use std::io::Write;
use std::{collections::BTreeMap, fs, io, path::Path, process::ExitCode};

type Check = Result<(), Box<dyn std::error::Error>>;

fn proof_body(
    text: &str,
    binding: syn::Item,
    label: &str,
) -> Result<String, Box<dyn std::error::Error>> {
    let file = syn::parse_file(text)?;
    if let [module, imports @ .., syn::Item::Macro(body)] = file.items.as_slice()
        && file.attrs.is_empty()
        && *module == binding
        && imports
            .iter()
            .all(|item| matches!(item, syn::Item::Use(u) if u.attrs.is_empty()))
        && body.attrs.is_empty()
        && body.mac.path.is_ident("verus")
    {
        return Ok(body.mac.tokens.to_string());
    }
    Err(format!("ERROR: {label} proof path mismatch").into())
}

fn payload_limit(caller: &Path, proof: &str) -> Check {
    let root = caller.parent().ok_or("missing IPC directory")?;
    let lib = syn::parse_file(&fs::read_to_string(root.join("lib.rs"))?)?;
    let bounded = syn::parse_file(&fs::read_to_string(caller)?)?;
    let binding = syn::parse_quote! {
        #[path = "../../crates/vb_ipc/src/bounded/limits.rs"]
        mod limits;
    };
    proof_body(proof, binding, "payload")?;
    let expected: syn::Block = syn::parse_quote!({
        limits::check(payload.len(), max.get())
            .map_err(|(actual, limit)| IpcError::PayloadTooLarge { actual, limit })?;
        Ok(Self(payload))
    });
    if !writer::external_module(&lib, "bounded")
        || !writer::external_module(&bounded, "limits")
        || terminal::method_on(caller, "BoundedPayload", "new")? != expected.stmts
    {
        return Err("ERROR: payload limit wiring mismatch".into());
    }
    Ok(())
}

fn source(label: &str, caller: &str, proof: &str, body: &str) -> Check {
    for file in [caller, proof, body] {
        if !Path::new(file).is_file() {
            return Err(format!("ERROR: missing {label} source {file}").into());
        }
    }
    let source = fs::read_to_string(proof)?;
    match label {
        "payload" => payload_limit(Path::new(caller), &source),
        "queue" => queue(&fs::read_to_string(caller)?, &source),
        "reservation" => reservation(&fs::read_to_string(caller)?, &source),
        "timer" => timer::check(Path::new(caller), &source),
        "frame" => frame(Path::new(caller), &source),
        "terminal" => terminal::check(Path::new(caller), &source),
        "runtime" => runtime(Path::new(caller), &source),
        "retry" => retry::check(Path::new(caller), &source),
        "retry_identity" => retry::identity(Path::new(caller), &source),
        "signal_mark" => signal_mark(Path::new(caller), &source),
        "step_budget" => step_budget(Path::new(caller), &source),
        "identity" => identity::check(Path::new(caller), &source),
        "kernel" => kernel::check(Path::new(caller), Path::new(proof), Path::new(body)),
        "taint" | "recovery" => direct(label, Path::new(caller), &source),
        _ => Err("unknown source label".into()),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
struct Report {
    verification_results: Status,
    func_details: Option<BTreeMap<String, serde::de::IgnoredAny>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
struct Status {
    success: bool,
    is_verifying_entire_crate: bool,
    encountered_error: Option<bool>,
    encountered_vir_error: bool,
    errors: usize,
    verified: usize,
}

fn report(label: &str, proof: &str, names: &[String]) -> Check {
    let report: Report = serde_json::from_reader(io::stdin().lock())?;
    let status = report.verification_results;
    let stem = Path::new(proof)
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or("invalid proof path")?;
    let details = report.func_details.ok_or("missing func-details")?;
    if status.success
        && status.is_verifying_entire_crate
        && status.encountered_error == Some(false)
        && !status.encountered_vir_error
        && status.errors == 0
        && status.verified >= names.len()
        && !names.is_empty()
        && names
            .iter()
            .all(|name| details.contains_key(&format!("{stem}::{name}")))
    {
        Ok(())
    } else {
        Err(format!("Incomplete {label} production verification").into())
    }
}

fn postcondition_at(diagnostic: &str, body: &str) -> bool {
    let marker = format!("{body}:");
    let mut lines = diagnostic.lines();
    while let Some(message) = lines.next() {
        if message != "error: postcondition not satisfied" {
            continue;
        }
        let Some(location) = lines
            .next()
            .and_then(|line| line.trim().strip_prefix("--> "))
        else {
            continue;
        };
        let Some((parent, _)) = location.rsplit_once(&marker) else {
            continue;
        };
        if !parent.is_empty() && !parent.ends_with('/') {
            continue;
        }
        if !body.ends_with("/queue_crash.rs") {
            return true;
        }
        if lines
            .clone()
            .take_while(|line| !line.is_empty())
            .any(|line| line.contains("pub proof fn mixed_run_projection("))
        {
            return true;
        }
    }
    false
}
/// One postcondition of the changed body fails and every other proof stands, so
/// the mutant was killed for the reason it was made. `whole` is the number of
/// proofs in the unchanged file.
fn failure(body: &str, whole: &str) -> Check {
    let diagnostic = fs::read_to_string("failure.log")?;
    if !postcondition_at(&diagnostic, body) {
        return Err(diagnostic.into());
    }
    let report: Report = serde_json::from_reader(io::stdin().lock())?;
    let status = report.verification_results;
    let total = status.verified.checked_add(status.errors);
    if !status.success
        && !status.encountered_vir_error
        && status.errors == 1
        && status.is_verifying_entire_crate
        && total == Some(whole.parse()?)
    {
        Ok(())
    } else {
        Err(format!(
            "Expected one failed postcondition of {whole} proofs in {body}, got {} errors and {} verified",
            status.errors, status.verified
        ).into())
    }
}

/// The number of proofs in a file that verifies.
fn proofs() -> Check {
    let report: Report = serde_json::from_reader(io::stdin().lock())?;
    let status = report.verification_results;
    if !status.success || status.errors != 0 || status.verified == 0 {
        return Err("the unchanged proof does not verify".into());
    }
    writeln!(io::stdout().lock(), "{}", status.verified)?;
    Ok(())
}

fn run(args: &[String]) -> Check {
    match args {
        [cmd, queue, parent, flush] if cmd == "writer" => {
            writer::check(queue.as_ref(), parent.as_ref(), flush.as_ref())
        }
        [cmd, label, caller, proof, body] if cmd == "source" => source(label, caller, proof, body),
        [cmd, root, pins, kernel] if cmd == "callers" => {
            callers::check(root.as_ref(), pins.as_ref(), kernel.as_ref())
        }
        [cmd, label, proof, names @ ..] if cmd == "report" => report(label, proof, names),
        [cmd, body, whole] if cmd == "failure" => failure(body, whole),
        [cmd] if cmd == "proofs" => proofs(),
        _ => Err("invalid dst-verus arguments".into()),
    }
}

fn main() -> ExitCode {
    match run(&std::env::args().skip(1).collect::<Vec<_>>()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            writeln!(std::io::stderr().lock(), "{error}").unwrap_or_default();
            ExitCode::FAILURE
        }
    }
}
