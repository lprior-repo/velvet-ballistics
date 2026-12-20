#[path = "../src/bin/dst/replay_exact.rs"]
mod replay_exact;

use replay_exact::{compare, ipc_step, StepRecord, IPC_ACTION_BINDINGS};
use std::collections::BTreeSet;
use std::time::Duration;

const MODEL: &str = include_str!("../../../specs/tla/IpcDurability.tla");
const ROWS: &str = include_str!("fixtures/ipc_durability.txt");

fn row(profile: &str, turn: &str, operation: &str) -> Result<&'static str, String> {
    ROWS.lines()
        .find(|row| {
            let mut fields = row.split('|');
            fields.next() == Some("SubmitRunInline")
                && fields.next() == Some("direct")
                && fields.next() == Some(profile)
                && fields.next() == Some("8")
                && fields.next() == Some("4")
                && fields.next() == Some(turn)
                && fields.next() == Some(operation)
        })
        .ok_or_else(|| format!("missing {profile} IPC {operation} row at turn {turn}"))
}

fn field(row: &str, index: usize) -> Result<&str, String> {
    row.split('|')
        .nth(index)
        .ok_or_else(|| format!("invalid IPC TLC row: {row}"))
}

fn stable_effects(row: &str) -> Result<Vec<String>, String> {
    let encoded = field(row, 13)?;
    match encoded.strip_prefix("-/") {
        Some(effects) => Ok(effects.split('/').map(str::to_owned).collect()),
        None if encoded == "-" => Ok(Vec::new()),
        _ => Err(format!("invalid stable IPC state: {encoded}")),
    }
}

fn added_effects(previous: &str, current: &str) -> Result<Vec<String>, String> {
    let before = stable_effects(previous)?;
    let after = stable_effects(current)?;
    if !after.starts_with(&before) {
        return Err("IPC TLC stable state is not an append-only prefix".into());
    }
    Ok(after.into_iter().skip(before.len()).collect())
}

fn expected_from_tlc(
    previous: &str,
    current: &str,
    action_id: &str,
    tla_action: &str,
) -> Result<StepRecord, String> {
    let pre_state = field(previous, 13)?;
    let post_state = field(current, 13)?;
    let virtual_time_ms = field(current, 9)?
        .parse::<u64>()
        .map_err(|error| error.to_string())?;
    let virtual_time_ns = virtual_time_ms
        .checked_mul(1_000_000)
        .ok_or("IPC TLC virtual time exceeds nanosecond trace field")?;
    Ok(StepRecord {
        order: 1,
        action_id: action_id.into(),
        tla_action: tla_action.into(),
        pre_state: *blake3::hash(pre_state.as_bytes()).as_bytes(),
        post_state: *blake3::hash(post_state.as_bytes()).as_bytes(),
        ordered_effects: added_effects(previous, current)?,
        durable_outcome: format!("{}:{}", field(current, 6)?, field(current, 7)?),
        virtual_time_ns,
        rng_seed: 0,
        input_digest: *blake3::hash(current.as_bytes()).as_bytes(),
        io_completions: vec![field(current, 8)?.into()],
    })
}

fn observed_ipc_step(
    previous: &str,
    current: &str,
    action_id: &str,
    ordered_effects: Vec<String>,
) -> Result<StepRecord, String> {
    let virtual_time_ms = field(current, 9)?
        .parse::<u64>()
        .map_err(|error| error.to_string())?;
    ipc_step(
        1,
        action_id,
        field(previous, 13)?.as_bytes(),
        field(current, 13)?.as_bytes(),
        ordered_effects,
        &format!("{}:{}", field(current, 6)?, field(current, 7)?),
        Duration::from_millis(virtual_time_ms),
        0,
        current.as_bytes(),
        vec![field(current, 8)?.into()],
    )
}

#[test]
fn replay_rejects_effect_reordering_with_the_same_final_state() -> Result<(), String> {
    let previous = row("Strict", "2", "Duplicate")?;
    let current = row("Strict", "3", "Drive")?;
    let expected = expected_from_tlc(previous, current, "ipc.advance.drive", "Advance")?;
    let observed = added_effects(previous, current)?;
    let actual = observed_ipc_step(previous, current, "ipc.advance.drive", observed)?;
    if expected.virtual_time_ns == 0 || actual.virtual_time_ns == 0 {
        return Err("IPC Drive TLC fixture must preserve its nonzero modeled time".into());
    }
    let unique: BTreeSet<_> = actual.ordered_effects.iter().collect();
    let mut sorted = actual.ordered_effects.clone();
    sorted.sort();
    if actual.ordered_effects.len() < 2
        || unique.len() != actual.ordered_effects.len()
        || actual.ordered_effects == sorted
    {
        return Err("IPC Drive baseline must preserve genuinely unsorted distinct effects".into());
    }
    if compare(
        MODEL,
        IPC_ACTION_BINDINGS,
        &[expected.clone()],
        &[actual.clone()],
    )
    .is_err()
    {
        return Err("real IPC Drive outcome was rejected".into());
    }
    let mut reordered = actual.clone();
    reordered.ordered_effects.reverse();
    if expected.pre_state != reordered.pre_state || expected.post_state != reordered.post_state {
        return Err("reordering control must preserve the TLC state transition".into());
    }
    if compare(
        MODEL,
        IPC_ACTION_BINDINGS,
        std::slice::from_ref(&expected),
        std::slice::from_ref(&reordered),
    )
    .is_ok()
    {
        return Err("reordered IPC effects were accepted".into());
    }
    Ok(())
}

#[test]
fn replay_rejects_a_dropped_tla_action_mapping() -> Result<(), String> {
    let previous = row("Strict", "4", "Reopen")?;
    let current = row("Strict", "5", "Recover")?;
    let expected = expected_from_tlc(previous, current, "ipc.recover", "Recover")?;
    let actual = observed_ipc_step(
        previous,
        current,
        "ipc.recover",
        added_effects(previous, current)?,
    )?;
    if compare(
        MODEL,
        IPC_ACTION_BINDINGS,
        &[expected.clone()],
        &[actual.clone()],
    )
    .is_err()
    {
        return Err("real IPC Recover outcome was rejected".into());
    }
    let without_recover: Vec<_> = IPC_ACTION_BINDINGS
        .iter()
        .copied()
        .filter(|binding| binding.action_id != "ipc.recover")
        .collect();
    if compare(
        MODEL,
        &without_recover,
        std::slice::from_ref(&expected),
        std::slice::from_ref(&actual),
    )
    .is_ok()
    {
        return Err("IPC Recover passed after its production binding was removed".into());
    }
    Ok(())
}
