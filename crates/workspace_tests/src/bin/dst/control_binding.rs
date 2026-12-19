use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use syn::Item;

mod body;
mod census;
mod decoder;
mod dispatch;
pub(super) mod engine;
mod ipc;
mod journal;
mod source;
mod transition_ids;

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
    let text = census::sync(root)?;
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
        ("LifecycleState", "crates/vb_core/src/workflow/lifecycle.rs"),
        (
            "LifecycleCommand",
            "crates/vb_core/src/workflow/lifecycle.rs",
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
    transition_ids::check(root, &bindings)?;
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

fn check_source_paths(root: &Path) -> Result<(), String> {
    for (path, modules) in [
        (
            "crates/vb_core/src/lib.rs",
            &["frame", "workflow", "engine"][..],
        ),
        ("crates/vb_core/src/frame.rs", &["transition"][..]),
        (
            "crates/vb_core/src/workflow/mod.rs",
            &["lifecycle", "node_kind"][..],
        ),
        (
            "crates/vb_storage/src/lib.rs",
            &["events", "recovery", "codec", "records"][..],
        ),
        (
            "crates/vb_storage/src/events.rs",
            &["event", "wire", "validity"][..],
        ),
        (
            "crates/vb_storage/src/records.rs",
            &["kind", "kind_magic"][..],
        ),
        (
            "crates/vb_storage/src/codec/mod.rs",
            &["payload", "validation", "header", "kind_parity"][..],
        ),
        ("crates/vb_storage/src/recovery/mod.rs", &["replay"][..]),
        (
            "crates/vb_storage/src/recovery/replay/mod.rs",
            &["core"][..],
        ),
        ("crates/vb_http/src/lib.rs", &["transport", "limits"][..]),
        ("crates/vb_http/src/transport.rs", &["body"][..]),
        (
            "crates/vb_ipc/src/lib.rs",
            &["commands", "server", "ingress", "bounded"][..],
        ),
        (
            "crates/vb_ipc/src/server/mod.rs",
            &["dispatch", "connection_io", "handlers"][..],
        ),
        ("crates/vb_ipc/src/server/handlers/mod.rs", &["runs"][..]),
        (
            "crates/vb_runtime/src/lib.rs",
            &["shard", "engine", "primitives"][..],
        ),
        (
            "crates/vb_runtime/src/shard/mod.rs",
            &[
                "types",
                "impl_",
                "lifecycle",
                "transitions",
                "transitions_cleanup",
            ][..],
        ),
    ] {
        let file = parse_source(root, path)?;
        for name in modules {
            if !super::writer::external_module(&file, name) {
                return Err(format!(
                    "control inventory: {path} must select production module {name}"
                ));
            }
        }
    }
    let frame = parse_source(root, "crates/vb_core/src/frame.rs")?;
    require_include(&frame, "frame/parts/impl_004_state_machines.rs")?;
    check_frame_operations(root, &frame)?;
    let file = parse_source(root, "crates/vb_runtime/src/shard/types.rs")?;
    require_include(&file, "types/runtime_state.rs")?;
    require_include(&file, "types/commands.rs")
}

fn check_frame_operations(root: &Path, frame: &syn::File) -> Result<(), String> {
    let core = root.join("crates/vb_core/src");
    for (part, fixture) in [
        ("impl_001_construct", "frame_reuse"),
        ("impl_002_accessors", "frame_accounting"),
        ("impl_003_slots_taints", "frame_slots"),
    ] {
        let path = format!("frame/parts/{part}.rs");
        require_include(frame, &path)?;
        let source = parse_source(&core, &path)?;
        let mut methods = BTreeSet::new();
        for item in &source.items {
            let Item::Impl(block) = item else { continue };
            if !block.attrs.is_empty()
                || block.trait_.is_some()
                || *block.self_ty != syn::parse_quote!(RunFrame)
            {
                return Err(format!("unbound frame implementation in {part}"));
            }
            for member in &block.items {
                let syn::ImplItem::Fn(method) = member else {
                    return Err(format!("unexpected frame item in {part}"));
                };
                let name = method.sig.ident.to_string();
                if let Some(receiver) = method.sig.receiver() {
                    if receiver.reference.is_none() || receiver.colon_token.is_some() {
                        return Err(format!("unsupported frame receiver: {name}"));
                    }
                    if receiver.mutability.is_none()
                        && !matches!(name.as_str(), "read_slot" | "read_taint")
                    {
                        continue;
                    }
                }
                if !method.attrs.is_empty() || !methods.insert(name.clone()) {
                    return Err(format!("ambiguous frame operation: {name}"));
                }
                if name == "set_pc_checked"
                    && method.block
                        != syn::parse_quote!({ assign_pc(&mut self.pc, self.step_count, pc) })
                {
                    return Err("PC assignment bypasses the verified bounds".into());
                }
            }
        }
        let rows = fs::read_to_string(core.join(format!("../tests/fixtures/{fixture}.txt")))
            .map_err(|e| e.to_string())?;
        let mut bound = BTreeSet::new();
        for row in rows.lines() {
            bound.insert(
                row.split('|')
                    .nth(2)
                    .ok_or("invalid frame operation row")?
                    .to_owned(),
            );
        }
        if methods.is_empty() || methods != bound {
            return Err(format!(
                "unbound {part} operations: {:?}",
                methods.symmetric_difference(&bound)
            ));
        }
    }
    Ok(())
}

fn require_include(file: &syn::File, relative: &str) -> Result<(), String> {
    let mut includes = file
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Macro(m) if m.mac.path.is_ident("include") => Some(m),
            _ => None,
        })
        .filter(|m| {
            m.mac
                .parse_body::<syn::LitStr>()
                .is_ok_and(|v| v.value() == relative)
        });
    if !includes.next().is_some_and(|m| m.attrs.is_empty()) || includes.next().is_some() {
        return Err(format!(
            "control inventory: expected one unconditional include of {relative}"
        ));
    }
    Ok(())
}

fn parse_source(root: &Path, relative: &str) -> Result<syn::File, String> {
    let path = root.join(relative);
    let source =
        fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    syn::parse_file(&source).map_err(|e| format!("cannot parse {}: {e}", path.display()))
}

fn enum_variants(file: &syn::File, name: &str, path: &Path) -> Result<Vec<String>, String> {
    let mut found = None;
    for item in &file.items {
        if let Item::Enum(item) = item {
            if item.ident.to_string() == name {
                if found.is_some() {
                    return Err(format!(
                        "{} declares enum {name} more than once",
                        path.display()
                    ));
                }
                found = Some(item);
            }
        }
    }
    let item = found.ok_or_else(|| format!("{} is missing enum {name}", path.display()))?;
    reject_conditional_attrs(&item.attrs, &format!("enum {name}"), path)?;
    let mut seen = BTreeSet::new();
    let variants = item
        .variants
        .iter()
        .map(|variant| {
            reject_conditional_attrs(
                &variant.attrs,
                &format!("variant {name}::{}", variant.ident),
                path,
            )?;
            if (!matches!(name, "ShardCommand" | "JournalEvent" | "CompiledNodeKind")
                && !matches!(&variant.fields, syn::Fields::Unit))
                || variant.discriminant.is_some()
            {
                return Err(format!(
                    "{} enum {name} has unsupported non-unit variant {}",
                    path.display(),
                    variant.ident
                ));
            }
            let variant_name = variant.ident.to_string();
            if !seen.insert(variant_name.clone()) {
                return Err(format!(
                    "{} enum {name} declares variant {variant_name} more than once",
                    path.display()
                ));
            }
            Ok(variant_name)
        })
        .collect::<Result<Vec<_>, String>>()?;
    if variants.is_empty() {
        return Err(format!("{} enum {name} has no variants", path.display()));
    }
    Ok(variants)
}

fn reject_conditional_attrs(
    attrs: &[syn::Attribute],
    subject: &str,
    path: &Path,
) -> Result<(), String> {
    if attrs.iter().any(|attribute| {
        if !attribute.path().is_ident("cfg_attr") {
            return attribute.path().is_ident("cfg");
        }
        let derives: syn::Attribute = match subject {
            "enum StepState" => syn::parse_quote!(#[cfg_attr(not(verus_keep_ghost), derive(Debug, PartialEq, Eq, serde::Serialize))]),
            "enum RuntimeState" | "enum RuntimeEvent" => syn::parse_quote!(#[cfg_attr(not(verus_keep_ghost), derive(Debug, PartialEq, Eq))]),
            _ => return true,
        };
        *attribute != derives && *attribute != syn::parse_quote!(#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)])
    }) {
        return Err(format!(
            "{} {subject} uses #[cfg] or #[cfg_attr]; conditional enum domains are unsupported",
            path.display()
        ));
    }
    Ok(())
}

fn expected_domain(domains: &Domains) -> Result<BTreeSet<Key>, String> {
    let mut expected = BTreeSet::new();
    for before in &domains.step_states {
        for op in &domains.step_states {
            expected.insert(key("Step", "Frame", before, op));
            expected.insert(key("Step", "FrameMissingStep", before, op));
        }
    }
    for refusal in &domains.answer_refusals {
        expected.insert(key("AnswerGuard", refusal, "WaitingAnswer", "Answer"));
    }
    for before in &domains.lifecycle_states {
        for op in &domains.lifecycle_commands {
            expected.insert(key("Journal", "Lifecycle", before, op));
            if before != "Pending" {
                for corruption in ["ForeignRun", "SequenceGap"] {
                    expected.insert(key("HistoryGuard", corruption, before, op));
                }
            }
            expected.insert(key("Lifecycle", "Workflow", before, op));
        }
    }

    if !domains.runtime_states.iter().any(|state| state == "Failed") {
        return Err(
            "RuntimeState is missing Failed, whose stored-before case is excluded by the bounded shard model"
                .into(),
        );
    }
    let mut shard_ops = BTreeSet::new();
    for op in domains.runtime_events.iter().chain(&domains.runtime_states) {
        if !shard_ops.insert(op.as_str()) {
            return Err(format!(
                "RuntimeEvent and RuntimeState both define operation {op}"
            ));
        }
    }
    let mut shard_befores = vec!["None".to_owned()];
    shard_befores.extend(
        domains
            .runtime_states
            .iter()
            .filter(|state| state.as_str() != "Failed")
            .cloned(),
    );
    for owner in ["CheckedOut", "Installed"] {
        for before in &shard_befores {
            for op in &shard_ops {
                expected.insert(key("Shard", owner, before, op));
            }
        }
    }
    for owner in ["Missing", "Terminal"] {
        for op in &shard_ops {
            expected.insert(key("Shard", owner, "None", op));
        }
    }
    Ok(expected)
}

fn key(layer: &str, owner: &str, before: &str, op: &str) -> Key {
    (
        layer.to_owned(),
        owner.to_owned(),
        before.to_owned(),
        op.to_owned(),
    )
}

fn consistent_effect(
    layer: &str,
    owner: &str,
    before: &str,
    op: &str,
    result: &str,
    after: &str,
) -> bool {
    match (layer, owner, result) {
        ("AnswerGuard", _, "Stale")
        | ("HistoryGuard", _, "ReplayCorruption")
        | ("Step", "FrameMissingStep", "OutOfBounds")
        | ("Step", "Frame", "Invalid")
        | ("Journal", _, "Invalid" | "Stale" | "Duplicate")
        | ("Shard", "Missing", "NotFound")
        | ("Shard", "Terminal", "AlreadyExists") => after == before,
        ("Shard", _, "TerminalSplit") => op == "Failed" && after == before,
        ("Step", "Frame", "Ok") => after == op,
        ("Lifecycle", _, "Ok" | "Invalid") => {
            after
                == if matches!(before, "Completed" | "Cancelled") {
                    "Terminal"
                } else {
                    "Nonterminal"
                }
        }
        ("Journal", _, _) => matches!(
            (op, result, after),
            ("Cancel", "AppendRunCancelled", "Cancelled")
                | ("Resume", "AppendRunResumed", "Active")
                | ("Retry", "AppendRunRetried", "Active")
                | ("Answer", "AppendRunAnswered", "Completed")
        ),
        ("Shard", _, "Ok") => match op {
            "Fail" | "DriveFinished" | "TerminalRemove" => after == "None",
            _ if matches!(owner, "Missing" | "Terminal") => false,
            "Submit" => after == "Initial",
            "Resume" => after == "Resuming",
            "DriveContinue" => after == "Running",
            "ResumeRollback" | "AwaitAction" | "AwaitTimer" => after == "Resumable",
            "Initial" | "Running" | "Resumable" | "Resuming" => after == op,
            _ => false,
        },
        _ => false,
    }
}

fn fixture_keys(fixture: &str) -> Result<BTreeSet<Key>, String> {
    let mut keys = BTreeSet::new();
    if fixture.lines().next().is_none() {
        return Err("fixture is empty".into());
    }
    for (line_number, row) in fixture.lines().enumerate() {
        let fields: Vec<_> = row.split('\t').collect();
        let [layer, owner, before, op, outcome, after] = fields.as_slice() else {
            return Err(format!(
                "fixture line {} must have six tab-separated fields: {row}",
                line_number.saturating_add(1)
            ));
        };
        if !consistent_effect(layer, owner, before, op, outcome, after) {
            return Err(format!("inconsistent control effect: {row}"));
        }
        let item = key(layer, owner, before, op);
        if !keys.insert(item.clone()) {
            return Err(format!(
                "duplicate keyed operation on fixture line {}: {item:?}",
                line_number.saturating_add(1)
            ));
        }
    }
    Ok(keys)
}

fn check_fixture(fixture: &str, expected: &BTreeSet<Key>) -> Result<(), String> {
    let actual = fixture_keys(fixture)?;
    if &actual == expected {
        return Ok(());
    }
    let missing: Vec<_> = expected.difference(&actual).take(8).collect();
    let unexpected: Vec<_> = actual.difference(expected).take(8).collect();
    Err(format!(
        "missing keyed operations (first {}): {missing:?}; unexpected keyed operations (first {}): {unexpected:?}",
        expected.difference(&actual).count(),
        actual.difference(expected).count()
    ))
}

fn mutation_controls(
    fixture: &str,
    domains: &Domains,
    expected: &BTreeSet<Key>,
) -> Result<(), String> {
    let mut lines = fixture.lines();
    let _removed = lines.next().ok_or("fixture is empty")?;
    let without_first = lines.collect::<Vec<_>>().join("\n");
    require_rejected("removed fixture transition", &without_first, expected)?;

    let first = fixture.lines().next().ok_or("fixture is empty")?;
    let fields: Vec<_> = first.split('\t').collect();
    let [layer, owner, before, op, outcome, after] = fields.as_slice() else {
        return Err("first fixture row does not have six fields".into());
    };
    for (label, result, next) in [
        ("changed refusal result", "Ok", *after),
        ("changed refusal state", *outcome, "Completed"),
    ] {
        let changed =
            format!("{layer}\t{owner}\t{before}\t{op}\t{result}\t{next}\n{without_first}");
        require_rejected(label, &changed, expected)?;
    }
    let mut unexpected_op = "ControlInventoryUnexpectedOperation".to_owned();
    while expected.contains(&key(layer, owner, before, &unexpected_op)) {
        unexpected_op.push('_');
    }
    let with_unexpected =
        format!("{layer}\t{owner}\t{before}\t{unexpected_op}\t{outcome}\t{after}\n{without_first}");
    require_rejected("unexpected fixture transition", &with_unexpected, expected)?;

    let mut changed_domains = domains.clone();
    let mut mutation_state = "ControlInventoryMutationState".to_owned();
    while changed_domains.step_states.contains(&mutation_state) {
        mutation_state.push('_');
    }
    changed_domains.step_states.push(mutation_state);
    let changed_expected = expected_domain(&changed_domains)?;
    require_rejected("changed production enum domain", fixture, &changed_expected)
}

fn require_rejected(label: &str, fixture: &str, expected: &BTreeSet<Key>) -> Result<(), String> {
    if check_fixture(fixture, expected).is_err() {
        Ok(())
    } else {
        Err(format!("{label} was accepted"))
    }
}
