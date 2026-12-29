use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

mod body;
mod census;
mod decoder;
mod dispatch;
pub(super) mod engine;
mod enums;
mod expectations;
mod fixture;
mod ipc;
mod journal;
mod source;
mod source_paths;
mod transition_ids;

use enums::{enum_variants, reject_conditional_attrs};
use expectations::expected_domain;
use fixture::{check_fixture, mutation_controls};
use source_paths::{check_source_paths, require_include};

type Key = (String, String, String, String);

#[derive(Clone)]
struct Domains {
    step_states: Vec<String>,
    lifecycle_states: Vec<String>,
    lifecycle_commands: Vec<String>,
    answer_refusals: Vec<String>,
    runtime_states: Vec<String>,
    runtime_events: Vec<String>,
    shard_commands: Vec<String>,
}

pub(super) fn print_graph(root: &Path) -> Result<(), String> {
    check_source_paths(root)?;
    let commands = "crates/vb_runtime/src/shard/types/commands.rs";
    let variants = enum_variants(
        &parse_source(root, commands)?,
        "ShardCommand",
        &root.join(commands),
    )?;
    print_rows(dispatch::graph(root, &variants)?)
}

pub(super) fn print_census(root: &Path) -> Result<(), String> {
    check_source_paths(root)?;
    print_text(&census::sync(root)?)
}

pub(super) fn print_census_claims(root: &Path) -> Result<(), String> {
    check_source_paths(root)?;
    print_text(&census::claims(root)?)
}

pub(super) fn print_census_locations(root: &Path) -> Result<(), String> {
    check_source_paths(root)?;
    print_text(&census::locations(root)?)
}

pub(super) fn print_census_counts(root: &Path) -> Result<(), String> {
    check_source_paths(root)?;
    print_text(&census::counts(root)?)
}

fn print_text(text: &str) -> Result<(), String> {
    std::io::Write::write_all(&mut std::io::stdout().lock(), text.as_bytes())
        .map_err(|error| error.to_string())
}

pub(super) fn print_body(root: &Path) -> Result<(), String> {
    check_source_paths(root)?;
    print_rows(body::graph(root)?)
}

pub(super) fn print_decoder(root: &Path) -> Result<(), String> {
    check_source_paths(root)?;
    print_rows(decoder::graph(root)?)
}

pub(super) fn print_engine(root: &Path) -> Result<(), String> {
    check_source_paths(root)?;
    print_rows(engine::graph(root)?)
}

fn print_rows(graph: BTreeSet<String>) -> Result<(), String> {
    use std::io::Write;
    let mut out = std::io::stdout().lock();
    for row in graph {
        writeln!(out, "{row}").map_err(|error| error.to_string())?;
    }
    Ok(())
}

pub(super) fn check(root: &Path) -> Result<(), String> {
    check_source_paths(root)?;
    let source_files = [
        ("StepState", "crates/vb_core/src/frame/transition.rs"),
        (
            "AnswerRefusal",
            "crates/velvet_ballistics/src/lifecycle/commands.rs",
        ),
        (
            "LifecycleState",
            "crates/vb_core/src/workflow/lifecycle_policy.rs",
        ),
        (
            "LifecycleCommand",
            "crates/vb_core/src/workflow/lifecycle_policy.rs",
        ),
        (
            "RuntimeState",
            "crates/vb_runtime/src/shard/types/runtime_state.rs",
        ),
        (
            "RuntimeEvent",
            "crates/vb_runtime/src/shard/types/runtime_state.rs",
        ),
        (
            "ShardCommand",
            "crates/vb_runtime/src/shard/types/commands.rs",
        ),
    ];
    let mut domains = Domains {
        step_states: Vec::new(),
        lifecycle_states: Vec::new(),
        lifecycle_commands: Vec::new(),
        answer_refusals: Vec::new(),
        runtime_states: Vec::new(),
        runtime_events: Vec::new(),
        shard_commands: Vec::new(),
    };

    for (name, relative_path) in source_files {
        let path = root.join(relative_path);
        let file = parse_source(root, relative_path)?;
        let variants = enum_variants(&file, name, &path)?;
        match name {
            "StepState" => domains.step_states = variants,
            "LifecycleState" => domains.lifecycle_states = variants,
            "LifecycleCommand" => domains.lifecycle_commands = variants,
            "AnswerRefusal" => domains.answer_refusals = variants,
            "RuntimeState" => domains.runtime_states = variants,
            "RuntimeEvent" => domains.runtime_events = variants,
            "ShardCommand" => domains.shard_commands = variants,
            _ => return Err(format!("unsupported control enum {name}")),
        }
    }

    let fixture_path = root.join("crates/vb_runtime/tests/fixtures/control_inventory.tsv");
    engine::check(root)?;
    dispatch::check(root, &domains.shard_commands)?;
    ipc::check(root)?;
    journal::check(root)?;
    decoder::check(root)?;
    body::check(root)?;
    let bindings = census::bindings(root)?;
    transition_ids::check(root, &bindings, &census::unmeasured_models()?)?;
    let fixture = fs::read_to_string(&fixture_path)
        .map_err(|error| format!("cannot read {}: {error}", fixture_path.display()))?;
    let expected = expected_domain(&domains)?;
    check_fixture(&fixture, &expected).map_err(|error| {
        format!(
            "control inventory {} does not match production enum operation domains: {error}",
            fixture_path.display()
        )
    })?;
    mutation_controls(&fixture, &domains, &expected).map_err(|error| {
        format!(
            "control inventory mutation controls failed for {}: {error}",
            fixture_path.display()
        )
    })
}

#[test]
fn shipping_dispatch_preserves_payload_and_disposition() -> Result<(), String> {
    check(super::runner::root())
}

fn parse_source(root: &Path, relative: &str) -> Result<syn::File, String> {
    let path = root.join(relative);
    let source =
        fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    syn::parse_file(&source).map_err(|e| format!("cannot parse {}: {e}", path.display()))
}

fn key(layer: &str, owner: &str, before: &str, op: &str) -> Key {
    (
        layer.to_owned(),
        owner.to_owned(),
        before.to_owned(),
        op.to_owned(),
    )
}
