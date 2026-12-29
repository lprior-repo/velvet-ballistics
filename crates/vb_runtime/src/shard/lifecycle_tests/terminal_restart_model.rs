// The paths of `specs/tla/TerminalCommands.tla` with a restart: a stop on a strict
// runtime over Fjall, a power loss, and a second stop.
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use vb_core::capability::CapabilitySet;
use vb_storage::{FjallJournal, JournalEvent};

use super::drive_commit_model::{RUN, contracts, plan};
use super::*;
use crate::RuntimeResult;
use crate::journal::RuntimeJournal;
use crate::runtime::tlc_paths::Check;
use crate::runtime::{Runtime, batch_port, power};

const REFUSED: RuntimeError = RuntimeError::JournalFull { capacity: 0 };

struct Server {
    dir: tempfile::TempDir,
    db: Arc<FjallJournal>,
    runtime: Runtime,
    refuse: Arc<AtomicBool>,
}

/// `io|result|offered|written|owner after|trace` behind `owner|command`.
type Rows = BTreeMap<(String, String, String), [String; 4]>;

fn model() -> Check<Rows> {
    let mut rows = Rows::new();
    for line in include_str!("../../../tests/fixtures/terminal_commands.txt").lines() {
        let fields: Vec<String> = line.split('|').map(str::to_owned).collect();
        let [owner, op, io, result, offered, written, after, _] =
            <[String; 8]>::try_from(fields).map_err(|_| line)?;
        rows.insert((owner, op, io), [result, offered, written, after]);
    }
    Ok(rows)
}

fn open(dir: &tempfile::TempDir, refuse: &Arc<AtomicBool>) -> Check<(Arc<FjallJournal>, Runtime)> {
    let db = Arc::new(FjallJournal::open(dir.path(), None)?);
    let refuse = refuse.clone();
    let journal = batch_port::intercept(&db, move |inner, events, seq| {
        if refuse.load(Ordering::SeqCst) {
            return Err(REFUSED);
        }
        inner.append_sequenced_batch(events, seq)
    });
    let config = ShardConfig {
        policy: vb_core::RuntimePolicy::Strict,
        ..ShardConfig::default()
    };
    let runtime = Runtime::new(std::num::NonZeroUsize::MIN, config, journal)?;
    Ok((db, runtime))
}

/// A run that stands at its action or at its timer.
fn standing(owner: &str) -> Check<Server> {
    let plan = plan(if owner == "Action" { "action" } else { "wait" })?;
    let (dir, refuse) = (tempfile::tempdir()?, Arc::<AtomicBool>::default());
    let (db, mut runtime) = open(&dir, &refuse)?;
    let contracts = contracts(&plan);
    let strict = vb_core::RuntimePolicy::Strict;
    vb_storage::submit_artifact_with_contracts(&db, &plan, strict, &contracts)?;
    runtime.submit_direct_with_inputs_grants_and_contracts(
        RUN,
        plan,
        Box::default(),
        CapabilitySet::empty(),
        contracts,
    )?;
    check_assert_eq!(runtime.tick_all(), Ok(true));
    Ok(Server {
        dir,
        db,
        runtime,
        refuse,
    })
}

fn owner(server: &mut Server) -> Check<&'static str> {
    let shard = server.runtime.shard_for_test(RUN)?;
    let held = (
        shard.pending_action_get(RUN).is_some(),
        shard.pending_timer_get(RUN).is_some(),
        shard.run_state_contains(RUN),
        shard.terminal_runs_contains(RUN),
    );
    Ok(match held {
        (true, false, true, false) => "Action",
        (false, true, true, false) => "Timer",
        (false, false, false, true) => "Terminal",
        (false, false, false, false) => "Missing",
        other => return Err(format!("action, timer, run, end {other:?}").into()),
    })
}

fn code(row: &JournalEvent) -> &'static str {
    match row {
        JournalEvent::ActionAbandoned { .. } => "Abandoned",
        JournalEvent::RunCancelled { .. } => "Cancel",
        JournalEvent::RunKilled { .. } => "Kill",
        _ => "?",
    }
}

fn stop(server: &mut Server, op: &str, io: &str) -> Check<[String; 3]> {
    let before = server.db.events_for_run_full(RUN)?;
    server.refuse.store(io == "Refuse", Ordering::SeqCst);
    let shard = server.runtime.shard_for_test(RUN)?;
    let ticket = shard.pending_action_get(RUN);
    let reason = Some(String::from("operator stop"));
    let answer: RuntimeResult<()> = match op {
        "Cancel" => shard.handle_cancel(RUN, reason.clone()),
        _ => shard.handle_kill(RUN, reason.clone()),
    };
    server.refuse.store(false, Ordering::SeqCst);
    let result = match answer {
        Ok(()) => "Ok",
        Err(RuntimeError::RunNotFound) => "NotFound",
        Err(error) if error == REFUSED => "JournalError",
        Err(error) => return Err(error.into()),
    };
    power::assert_synced(&server.db)?;
    let rows = server.db.events_for_run_full(RUN)?;
    let written = rows.strip_prefix(before.as_slice()).ok_or("rows changed")?;
    for row in written {
        match row {
            JournalEvent::ActionAbandoned { ticket: named, .. } => {
                check_assert_eq!(Some(*named), ticket);
            }
            JournalEvent::RunCancelled { reason: named, .. } => check_assert_eq!(*named, reason),
            _ => {}
        }
    }
    let codes: Vec<_> = written.iter().map(code).collect();
    let written = if codes.is_empty() {
        "-".to_owned()
    } else {
        codes.join(",")
    };
    Ok([result.to_owned(), written, owner(server)?.to_owned()])
}

fn restart(server: Server) -> Check<(Server, &'static str)> {
    let Server {
        dir,
        db,
        mut runtime,
        refuse,
    } = server;
    let shard = runtime.shard_for_test(RUN)?;
    let held = (
        shard.pending_action_get(RUN),
        shard.run_state_get(RUN).cloned(),
    );
    let rows = db.events_for_run_full(RUN)?;
    drop(runtime);
    power::lose(dir.path(), db)?;
    let (db, mut runtime) = open(&dir, &refuse)?;
    check_assert_eq!(db.events_for_run_full(RUN)?, rows);
    let result = match runtime.recover_and_resume(RUN) {
        Ok(()) => {
            check_assert_eq!(runtime.tick_all(), Ok(true));
            let shard = runtime.shard_for_test(RUN)?;
            let frame = |state: Option<&crate::shard::RunState>| state.map(|it| it.frame.clone());
            check_assert_eq!(shard.pending_action_get(RUN), held.0);
            check_assert_eq!(frame(shard.run_state_get(RUN)), frame(held.1.as_ref()));
            "Recovered"
        }
        Err(RuntimeError::RecoveryCannotResume { reason }) if reason == "terminal_state" => "Over",
        Err(error) => return Err(error.into()),
    };
    let server = Server {
        dir,
        db,
        runtime,
        refuse,
    };
    Ok((server, result))
}

#[test]
fn a_stopped_run_stays_stopped_after_a_power_loss() -> Check {
    let model = model()?;
    let expected = |owner: &str, op: &str, io: &str| {
        model
            .get(&(owner.to_owned(), op.to_owned(), io.to_owned()))
            .ok_or_else(|| format!("no row for {owner}, {op}, {io}"))
    };
    let mut walked = 0;
    for (source, first, io, second) in ["Action", "Timer"].into_iter().flat_map(|source| {
        ["Cancel", "Kill"].into_iter().flat_map(move |first| {
            ["Commit", "Refuse"].into_iter().flat_map(move |io| {
                ["Cancel", "Kill"].map(move |second| (source, first, io, second))
            })
        })
    }) {
        let mut server = standing(source)?;
        let mut at = owner(&mut server)?.to_owned();
        check_assert_eq!(at, source);
        let stopped = |[result, _, written, after]: &[String; 4]| {
            [result.clone(), written.clone(), after.clone()]
        };
        let seen = stop(&mut server, first, io)?;
        check_assert_eq!(seen, stopped(expected(&at, first, io)?));
        at.clone_from(&seen[2]);
        let [result, _, _, after] = expected(&at, "Restart", "NoIO")?;
        let (restarted, reply) = restart(server)?;
        server = restarted;
        check_assert_eq!(
            (reply, owner(&mut server)?),
            (result.as_str(), after.as_str())
        );
        at.clone_from(after);
        let io = if at == "Missing" { "NoIO" } else { "Commit" };
        let seen = stop(&mut server, second, io)?;
        check_assert_eq!(seen, stopped(expected(&at, second, io)?));
        walked += 1;
    }
    check_assert_eq!(walked, 16);
    Ok(())
}
