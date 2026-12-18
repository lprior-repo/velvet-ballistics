#![forbid(unsafe_code)]

#[path = "dst-verus/identity.rs"]
mod identity;
#[path = "dst-verus/retry.rs"]
mod retry;
#[path = "dst-verus/terminal.rs"]
mod terminal;
#[path = "dst-verus/timer.rs"]
mod timer;
#[path = "dst-verus/writer.rs"]
mod writer;

use regex::Regex;
use serde::Deserialize;
use std::io::Write;
use std::{collections::BTreeMap, fs, io, path::Path, process::ExitCode};

type Check = Result<(), Box<dyn std::error::Error>>;

fn normalize(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn wired(file: &syn::File, expected: &str) -> Result<bool, syn::Error> {
    let function: syn::ItemFn = syn::parse_str(expected)?;
    let mut items = file.items.iter().filter_map(|item| match item {
        syn::Item::Fn(f) if f.sig.ident == function.sig.ident => Some(f),
        _ => None,
    });
    Ok(items.next() == Some(&function) && items.next().is_none())
}

fn queue(source: &str, proof: &str, path: &Regex) -> Check {
    let file = syn::parse_file(source)?;
    if !writer::external_module(&file, "selection") {
        return Err("ERROR: queue writer path override".into());
    }
    if !file.items.contains(&syn::parse_quote!(
        use self::selection::{Selection, select_group};
    )) {
        return Err("ERROR: queue selection import mismatch".into());
    }
    let expected = "
pub(super) fn selected_flush_len(
    state: &JournalWriterQueueState,
    batch_size: usize,
) -> Result<usize, JournalError> {
    let mut selected = 0usize;
    while selected < batch_size {
        let Some(item) = state.pending.get(selected) else {
            break;
        };
        let span = queued_event_span(item)?;
        match select_group(selected, span, state.pending.len(), batch_size) {
            Selection::Overflow => return Err(JournalError::QueueCapacity),
            Selection::Invalid => return Err(JournalError::WriteLockPoisoned),
            Selection::Stop => break,
            Selection::Advance(candidate) => selected = candidate,
        }
    }
    Ok(selected)
}
";
    if !wired(&file, expected)? {
        return Err("ERROR: queue selection wiring mismatch".into());
    }
    let target =
        r#"#[path = "../../crates/vb_storage/src/queue/writer/group/selection.rs"] mod selection;"#;
    if !proof.contains(target) || path.find_iter(proof).count() != 1 {
        return Err("ERROR: queue proof path mismatch".into());
    }
    if !proof.contains("let result = selection::select_group(0, span, pending, 1);") {
        return Err("ERROR: queue proof call mismatch".into());
    }
    Ok(())
}

fn reservation(source: &str, proof: &str, path: &Regex) -> Check {
    let file = syn::parse_file(source)?;
    if !writer::external_module(&file, "dimension") {
        return Err("ERROR: reservation production path mismatch".into());
    }
    for (name, error) in [("add_dim", "Overflow"), ("sub_dim", "Underflow")] {
        let expected = format!(
            "
        pub(super) fn {name}(
            current: u64,
            requested: u64,
            resource: &'static str,
        ) -> Result<u64, AggregateBudgetError> {{
            dimension::{name}(
                current,
                requested,
                AggregateBudgetError::{error} {{ resource }},
            )
        }}
"
        );
        if !wired(&file, &expected)? {
            return Err("ERROR: reservation wiring mismatch".into());
        }
    }
    let capacity = "
    pub(super) fn check_capacity(
        resource: &'static str,
        requested: u64,
        available: u64,
    ) -> Result<(), AggregateBudgetError> {
        if !dimension::fits(requested, available) {
            Err(AggregateBudgetError::CapacityExceeded {
                resource,
                requested,
                available,
            })
        } else {
            Ok(())
        }
    }
";
    if !wired(&file, capacity)? {
        return Err("ERROR: reservation wiring mismatch".into());
    }
    let target = r#"#[path = "../../crates/vb_core/src/budget/dimension.rs"] mod dimension;"#;
    if !proof.contains(target) || path.find_iter(proof).count() != 1 {
        return Err("ERROR: reservation proof path mismatch".into());
    }
    let calls = [
        "match dimension::add_dim(current, requested, ())",
        "Ok(total) if dimension::fits(total, limit) => (true, total)",
        "let (accepted, total) = reserve(current, requested, limit);",
        "dimension::sub_dim(total, requested, ())",
    ];
    if calls.iter().any(|call| proof.matches(*call).count() != 1) {
        return Err("ERROR: reservation proof call mismatch".into());
    }
    Ok(())
}

fn frame(caller: &Path, proof: &str) -> Check {
    let parent = syn::parse_file(&fs::read_to_string(caller)?)?;
    let include: syn::Item = syn::parse_quote!(include!("frame/parts/impl_004_state_machines.rs"););
    let export: syn::Item = syn::parse_quote!(
        pub use transition::{StepState, is_valid_step_state_transition};
    );
    if !writer::external_module(&parent, "transition")
        || !parent.items.contains(&include)
        || !parent.items.contains(&export)
    {
        return Err("ERROR: frame module mismatch".into());
    }
    let part = caller
        .with_extension("")
        .join("parts/impl_004_state_machines.rs");
    let file = syn::parse_file(&fs::read_to_string(part)?)?;
    let expected: syn::ImplItem = syn::parse_quote! {
        fn write_step_state(&mut self, step: StepIdx, state: StepState) -> CoreResult<()> {
            let Some(current) = self.states.get_mut(step.as_usize()) else {
                return Err(CoreError::StepStateOutOfBounds { step });
            };
            if transition::mark(current, state) {
                Ok(())
            } else {
                Err(CoreError::InternalInvariantViolation {
                    reason: "invalid_state_transition".into(),
                })
            }
        }
    };
    if !matches!(file.items.as_slice(), [syn::Item::Impl(block)]
        if block.attrs.is_empty() && block.trait_.is_none()
        && *block.self_ty == syn::parse_quote!(RunFrame) && block.items.contains(&expected))
    {
        return Err("ERROR: frame mark wiring mismatch".into());
    }
    let binding: syn::Item = syn::parse_quote! {
        #[path = "../../crates/vb_core/src/frame/transition.rs"]
        pub mod transition;
    };
    let proof = syn::parse_file(proof)?;
    if !proof.items.contains(&binding) {
        return Err("ERROR: frame proof path mismatch".into());
    }
    Ok(())
}

fn runtime(shard: &Path, proof: &str) -> Check {
    let parent = syn::parse_file(&fs::read_to_string(shard)?)?;
    let root = shard.parent().ok_or("missing shard directory")?;
    let types = syn::parse_file(&fs::read_to_string(root.join("types.rs"))?)?;
    let binding = syn::parse_quote! {
        #[path = "../../crates/vb_runtime/src/shard/types/runtime_state.rs"]
        pub mod runtime_state;
    };
    if !writer::external_module(&parent, "types")
        || !writer::external_module(&parent, "transitions")
        || !types
            .items
            .contains(&syn::parse_quote!(include!("types/runtime_state.rs");))
        || !syn::parse_file(proof)?.items.contains(&binding)
    {
        return Err("ERROR: runtime event module mismatch".into());
    }
    let apply: syn::Block = syn::parse_quote!({
        match event.target() {
            Some(state) => {
                self.runtime_state_insert(run, state)?;
            }
            None => self.runtime_state_terminal_clear(run),
        }
        #[cfg(all(test, not(kani)))]
        record_applied(run, event);
        Ok(())
    });
    if terminal::method(&root.join("transitions.rs"), "apply")? != apply.stmts {
        return Err("ERROR: runtime event target wiring mismatch".into());
    }
    Ok(())
}

fn source(label: &str, caller: &str, proof: &str, body: &str) -> Check {
    for file in [caller, proof, body] {
        if !Path::new(file).is_file() {
            return Err(format!("ERROR: missing {label} source {file}").into());
        }
    }
    let path = Regex::new(r"\bpath\s*=")?;
    let source = fs::read_to_string(proof)?;
    let wrapper = normalize(&source);
    match label {
        "queue" => queue(&fs::read_to_string(caller)?, &wrapper, &path),
        "reservation" => reservation(&fs::read_to_string(caller)?, &wrapper, &path),
        "timer" => timer::check(Path::new(caller), &source, &path),
        "frame" => frame(Path::new(caller), &wrapper),
        "terminal" => terminal::check(Path::new(caller), &wrapper),
        "runtime" => runtime(Path::new(caller), &wrapper),
        "retry" => retry::check(Path::new(caller), &wrapper),
        "identity" => identity::check(Path::new(caller), &wrapper),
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
fn failure(body: &str) -> Check {
    let diagnostic = fs::read_to_string("failure.log")?;
    if !postcondition_at(&diagnostic, body) {
        return Err(diagnostic.into());
    }
    let report: Report = serde_json::from_reader(io::stdin().lock())?;
    let status = report.verification_results;
    let expected = if body.ends_with("/admission/identity.rs") {
        2
    } else if body.ends_with("/lifecycle/terminal.rs") {
        3
    } else if body.ends_with("/dimension.rs") || body.ends_with("/action/retry.rs") {
        4
    } else if body.ends_with("/shard/timer_authority.rs") {
        5
    } else if body.ends_with("/types/runtime_state.rs") {
        7
    } else {
        6
    };
    if !status.success
        && !status.encountered_vir_error
        && status.errors == 1
        && status.is_verifying_entire_crate
        && status.verified == expected
    {
        Ok(())
    } else {
        Err(format!(
            "Expected one failed postcondition and {expected} verified in {body}, got {} errors and {} verified",
            status.errors, status.verified
        ).into())
    }
}

fn run(args: &[String]) -> Check {
    match args {
        [cmd, queue, parent, flush] if cmd == "writer" => {
            writer::check(queue.as_ref(), parent.as_ref(), flush.as_ref())
        }
        [cmd, label, caller, proof, body] if cmd == "source" => source(label, caller, proof, body),
        [cmd, label, proof, names @ ..] if cmd == "report" => report(label, proof, names),
        [cmd, body] if cmd == "failure" => failure(body),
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
