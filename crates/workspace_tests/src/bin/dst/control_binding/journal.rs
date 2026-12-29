use super::{enum_variants, parse_source};
use std::{collections::BTreeMap, fs, path::Path};
use syn::{Expr, Item, Pat, Stmt, parse_quote};

mod selection;

pub(super) fn check(root: &Path) -> Result<(), String> {
    let path = "crates/vb_storage/src/events/event.rs";
    let events = enum_variants(&parse_source(root, path)?, "JournalEvent", &root.join(path))?;
    let replay = selection::load(root)?;
    let routes = dispatch(&replay, &events)?;
    step_order(&replay)?;
    let mut loose = replay.clone();
    for item in &mut loose.items {
        if let Item::Fn(f) = item
            && f.sig.ident == "replay_step_started_event"
        {
            f.block.stmts.remove(1);
        }
    }
    if step_order(&loose).is_ok() {
        return Err("a step outside the plan was not refused and escaped detection".into());
    }
    let path = root.join("crates/vb_storage/tests/fixtures/journal_projection.txt");
    let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    compare(&text, &routes)?;
    let missing = text
        .lines()
        .filter(|s| !s.starts_with("ActionScheduledTicket|"))
        .collect::<Vec<_>>()
        .join("\n");
    if compare(&missing, &routes).is_ok()
        || compare(&text.replacen("|Envelope\n", "|Ignore\n", 1), &routes).is_ok()
    {
        return Err("missing ticket or ignored completion escaped detection".into());
    }
    Ok(())
}

/// The order of steps follows specs/tla/ReplayOrder.tla.
fn step_order(file: &syn::File) -> Result<(), String> {
    let expected: syn::Block = parse_quote!({
        let diverges = match (order, last_step) {
            (StepOrder::Monotonic, None) => false,
            (StepOrder::Plan(plan), None) => step != plan.entry(),
            (StepOrder::Monotonic, Some(_)) => replay_step_order_diverges(last_step, step),
            (StepOrder::Plan(plan), Some(previous)) => {
                !plan_step_transition_allowed(plan, previous, step)
                    && !super::super::fallback::allows(plan, previous, prefix, event)
            }
        };
        if diverges {
            let detail = step_divergence_detail(step, last_step);
            return Err(RecoveryError::ReplayDivergence { step, detail });
        }
        Ok(Some(step))
    });
    let found = file.items.iter().any(|item| {
        matches!(item, Item::Fn(f)
        if f.sig.ident == "replay_step_started_event" && f.attrs.is_empty() && *f.block == expected)
    });
    if found {
        Ok(())
    } else {
        Err("unbound step order in replay_step_started_event".into())
    }
}

fn compare(text: &str, routes: &BTreeMap<&str, &str>) -> Result<(), String> {
    let mut seen = std::collections::BTreeSet::new();
    for row in text.lines() {
        let (event, fields) = row.split_once('|').ok_or("invalid event projection")?;
        let (_, route) = fields.rsplit_once('|').ok_or("missing replay operation")?;
        if routes.get(event) != Some(&route) {
            return Err(format!("unbound replay operation: {event} -> {route}"));
        }
        seen.insert(event);
    }
    for event in routes.keys() {
        if !seen.contains(event) {
            return Err(format!("JournalProjection lacks {event}"));
        }
    }
    Ok(())
}

fn dispatch<'a>(
    file: &syn::File,
    events: &'a [String],
) -> Result<BTreeMap<&'a str, &'static str>, String> {
    let mut functions = file.items.iter().filter_map(|item| match item {
        Item::Fn(f) if f.sig.ident == "dispatch_replay_event" => Some(f),
        _ => None,
    });
    let function = functions.next().ok_or("missing replay dispatcher")?;
    let [Stmt::Expr(Expr::Match(dispatch), None)] = function.block.stmts.as_slice() else {
        return Err("unmodeled replay dispatcher control flow".into());
    };
    if functions.next().is_some()
        || !function.attrs.is_empty()
        || *dispatch.expr != parse_quote!(event)
    {
        return Err("conditional or ambiguous replay dispatcher".into());
    }
    let mut routes = BTreeMap::new();
    let step: Expr = parse_quote!({
        if let (StepOrder::Plan(plan), None, [.., JournalEvent::RetryCheckpoint { .. }]) =
            (order, last_step, prefix)
        {
            return replay_redrive_start(prefix, plan, *run, *attempt, *step);
        }
        replay_step_started_event(*step, last_step, order, prefix, event)
    });
    let envelope: Expr = parse_quote!({
        replay_action_completed_envelope_event(
            event,
            tracker,
            require_schedule,
            expected_action_abi_digests,
        )?;
        Ok(last_step)
    });
    let action: Expr = parse_quote!({
        replay_action_event(event, tracker, expected_action_abi_digests)?;
        Ok(last_step)
    });
    let mut fallback = false;
    for arm in &dispatch.arms {
        if fallback || arm.guard.is_some() || !arm.attrs.is_empty() {
            return Err("unmodeled conditional replay arm".into());
        }
        if matches!(arm.pat, Pat::Wild(_)) && *arm.body == parse_quote!(Ok(last_step)) {
            fallback = true;
            continue;
        }
        let route = if *arm.body == step {
            "Step"
        } else if *arm.body == envelope {
            "Envelope"
        } else if *arm.body == action {
            "Action"
        } else {
            return Err("unmodeled replay arm effects".into());
        };
        let mut record = |pat: &Pat| -> Result<(), String> {
            let Pat::Struct(pattern) = pat else {
                return Err("unsupported replay pattern".into());
            };
            let name = pattern
                .path
                .segments
                .last()
                .ok_or("missing event")?
                .ident
                .to_string();
            let event = events
                .iter()
                .find(|event| **event == name)
                .ok_or("unknown event")?;
            let ident = syn::parse_str::<syn::Ident>(event).map_err(|e| e.to_string())?;
            let expected: Pat = if route == "Step" {
                parse_quote!(JournalEvent::#ident { run, step, attempt, .. })
            } else {
                parse_quote!(JournalEvent::#ident { .. })
            };
            if *pat != expected || routes.insert(event.as_str(), route).is_some() {
                return Err(format!(
                    "conditional or overlapping replay route for {event}"
                ));
            }
            Ok(())
        };
        if let Pat::Or(patterns) = &arm.pat {
            for pat in &patterns.cases {
                record(pat)?;
            }
        } else {
            record(&arm.pat)?;
        }
    }
    if fallback {
        for event in events {
            routes.entry(event).or_insert("Ignore");
        }
    }
    if routes.len() != events.len() {
        return Err("replay event domain incomplete".into());
    }
    Ok(routes)
}

#[test]
fn shipping_journal_routes() -> Result<(), String> {
    check(super::super::runner::root())
}

#[test]
fn guarded_replay_rejects_omissions_and_reversals() -> Result<(), Box<dyn std::error::Error>> {
    let root = super::super::runner::root();
    let scratch = tempfile::tempdir()?;
    let storage = scratch.path().join("crates/vb_storage");
    let core = "src/recovery/replay/core.rs";
    let dispatcher = "src/recovery/replay/core/dispatch.rs";
    let fallback = "src/recovery/replay/fallback.rs";
    for path in [
        core,
        dispatcher,
        fallback,
        "src/recovery/replay/mod.rs",
        "src/events/event.rs",
        "tests/fixtures/journal_projection.txt",
    ] {
        let destination = storage.join(path);
        fs::create_dir_all(destination.parent().ok_or("missing fixture parent")?)?;
        fs::copy(root.join("crates/vb_storage").join(path), destination)?;
    }
    check(scratch.path())?;
    for (file, before, after, reason) in [
        (core, "mod dispatch;", "", "unbound replay module dispatch"),
        (
            core,
            "use dispatch::dispatch_replay_event;",
            "",
            "unbound replay dispatcher import",
        ),
        (
            core,
            "if replay_attempt_is_stale",
            "if !replay_attempt_is_stale",
            "unbound replay function replay_events_in_order",
        ),
        (
            dispatcher,
            "| JournalEvent::ActionScheduledTicket { .. }",
            "",
            "unbound replay operation: ActionScheduledTicket",
        ),
        (
            dispatcher,
            "*target == step",
            "*target != step",
            "unbound replay function replay_redrive_start",
        ),
        (
            dispatcher,
            "!super::super::fallback::allows",
            "super::super::fallback::allows",
            "unbound step order",
        ),
        (
            dispatcher,
            "*run, *attempt, *step",
            "*run, *step, *attempt",
            "unmodeled replay arm effects",
        ),
        (
            fallback,
            "failed.attempt() == event.attempt()",
            "failed.attempt() != event.attempt()",
            "unbound replay function allows",
        ),
    ] {
        let path = storage.join(file);
        let original = fs::read_to_string(&path)?;
        let changed = original.replacen(before, after, 1);
        syn::parse_file(&changed)?;
        fs::write(&path, changed)?;
        let result = check(scratch.path());
        fs::write(&path, original)?;
        if !result
            .as_ref()
            .is_err_and(|error| error.starts_with(reason))
        {
            return Err(format!("{before}: expected {reason}, got {result:?}").into());
        }
    }
    Ok(())
}
