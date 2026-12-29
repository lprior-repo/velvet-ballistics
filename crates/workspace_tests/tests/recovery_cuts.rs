#![forbid(unsafe_code)]

//! `specs/tla/RecoveryCuts.tla`, path by path: a run is driven on a real journal, and
//! behind every batch the server dies. The next one has the rows and nothing else. It
//! must hold the run as the model rebuilds it and as the engine that lives on holds it,
//! and what both write from there to the end must be the same.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use vb_core::RunId;
use vb_storage::JournalEvent as E;
use vb_storage::recovery::complete_scalar::keeps_position;
use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

#[path = "shipping_open_wait_reentry/plan.rs"]
mod open_wait;
#[path = "recovery_cuts/plans.rs"]
mod plans;
#[path = "recovery_cuts/server.rs"]
mod server;
use plans::Plan;
use server::Server;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const RUN: RunId = RunId::new(7_501);

/// Where a walk ends for one server: it dies, an older one died with the failure of an action
/// as its last row, or its disk is damaged.
const ENDINGS: [&str; 4] = ["crash", "older", "lose", "late"];

fn now_ms() -> TestResult<u64> {
    Ok(u64::try_from(
        SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis(),
    )?)
}

/// The rows that move the run, without their clocks and numbered without the others.
fn history(rows: &[E]) -> TestResult<Vec<String>> {
    let mut number = 0_u64;
    let mut numbers = BTreeMap::new();
    for row in rows {
        numbers.insert(row.seq().get(), number);
        number = number
            .checked_add(u64::from(!keeps_position(row)))
            .ok_or("history position overflow")?;
    }
    let moving = rows.iter().filter(|row| !keeps_position(row));
    Ok(moving
        .map(|row| renumber(&without_clock(row), &numbers))
        .collect())
}

fn without_clock(row: &E) -> String {
    match row {
        E::SuspensionDeadlineEvent {
            step, schedule_seq, ..
        } => {
            format!("deadline of {step:?} at {schedule_seq:?}")
        }
        E::RetryTimerScheduled {
            step,
            attempt,
            timer,
            ..
        } => {
            format!("retry of {step:?} in {attempt}: {:?}", timer.failed_ticket)
        }
        E::RunBudgetOriginEvent { seq, .. } => format!("origin {seq:?}"),
        E::CompatibilityDecisionEvent { seq, .. } => format!("compatibility {seq:?}"),
        E::RetryCheckpoint {
            seq, attempt, step, ..
        } => {
            format!("checkpoint {seq:?} for {attempt} at {step:?}")
        }
        // The last bytes of a page row are the clock of its collect.
        E::SlotWrittenEvent {
            slot,
            value,
            extra: Some(extra),
            ..
        } if extra.len() > 14 => {
            let page = extra.get(..extra.len().saturating_sub(6));
            format!("page {slot:?} {value:?} {page:?}")
        }
        other => format!("{other:?}"),
    }
}

fn renumber(text: &str, numbers: &BTreeMap<u64, u64>) -> String {
    let mut parts = text.split("EventSeq(");
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let (number, rest) = part.split_once(')').unwrap_or((part, ""));
        let known = number.parse().ok().and_then(|number| numbers.get(&number));
        out.push_str(&format!("#{known:?}{rest}"));
    }
    out
}

/// An older release wrote the failure of an action in a batch of its own.
fn behind_last_failure(rows: &[E]) -> TestResult<usize> {
    let failure = |row: &E| matches!(row, E::ActionFailedEvent { .. });
    Ok(rows
        .iter()
        .rposition(failure)
        .ok_or("no failure")?
        .checked_add(1)
        .ok_or("failure index overflow")?)
}

fn moves(rows: &[E]) -> usize {
    rows.iter().filter(|row| !keeps_position(row)).count()
}

/// The model's word for each path, and which paths to walk.
struct Model<'a> {
    seen: BTreeMap<&'a str, &'a str>,
    walks: Vec<&'a str>,
}

impl<'a> Model<'a> {
    fn read(rows: &'a str) -> TestResult<Self> {
        let mut seen = BTreeMap::new();
        for row in rows.lines() {
            let (path, said) = row.split_once('|').ok_or("row without observation")?;
            if seen.insert(path, said).is_some() {
                return Err(format!("{path} is said twice").into());
            }
        }
        let live = seen
            .keys()
            .filter(|path| !ENDINGS.iter().any(|ending| path.ends_with(ending)));
        let inner: BTreeSet<&str> = live
            .clone()
            .filter_map(|path| Some(path.rsplit_once(',')?.0))
            .collect();
        let mut walks: Vec<&str> = live
            .filter(|path| !inner.contains(**path))
            .copied()
            .collect();
        // A server that dies between two steps has gone on when the next one looks. The walk
        // that goes on in the same way comes first and takes that server along.
        walks.sort_by_key(|path| path.replace("go", "0").replace("resume", "0"));
        Ok(Self { seen, walks })
    }

    fn check(&self, path: &str, reply: &str, server: &Server) -> TestResult {
        let found = format!("{reply}|{}", server.seen()?);
        match self.seen.get(path) {
            Some(said) if *said == found => Ok(()),
            said => Err(format!("engine {found}, model {said:?}").into()),
        }
    }
}

/// A server that took over somewhere on the walk and goes on beside the one that lives.
struct Heir {
    path: String,
    server: Server,
}

struct Walk<'a> {
    model: &'a Model<'a>,
    live: Server,
    heirs: Vec<Heir>,
}

impl Walk<'_> {
    /// The server dies here, and the next one, too, when it has written something.
    fn crash(&mut self, plan: &Arc<Plan>, path: &str, ending: &str) -> TestResult {
        let mut at = format!("{path}{ending}");
        let mut left = self.live.rows()?;
        if ending == "older" {
            left.truncate(behind_last_failure(&left)?);
        }
        let (mut next, mut recovered) = if path.ends_with(':') {
            Server::admits(plan)?.dies()?
        } else {
            self.live.leaves(&left)?
        };
        loop {
            if self.model.seen.get(at.as_str()) == Some(&"Refused|Aside") {
                let reason = recovered
                    .err()
                    .ok_or("the run was not refused")?
                    .to_string();
                let named = reason.contains("immediate_retry_decision_missing");
                return (named && next.holds_nothing(Some(&left))?)
                    .then_some(())
                    .ok_or_else(|| format!("{at}: refused with {reason}").into());
            }
            recovered.map_err(|error| format!("{at}: {error}"))?;
            self.model
                .check(&at, "Recovered", &next)
                .map_err(|error| format!("{at}: {error}"))?;
            let again = format!("{at},crash");
            let after = self
                .model
                .seen
                .contains_key(again.as_str())
                .then(|| next.dies())
                .transpose()?;
            let heir = Heir {
                path: at,
                server: next,
            };
            self.compare(&heir)?;
            self.heirs.push(heir);
            let Some(after) = after else { return Ok(()) };
            (next, recovered) = after;
            at = again;
        }
    }

    /// The same rows give the same run, in every field.
    fn compare(&self, heir: &Heir) -> TestResult {
        let (live, next) = (self.live.rows()?, heir.server.rows()?);
        if moves(&live) != moves(&next) {
            return Ok(());
        }
        let bytes = live.len() == next.len();
        let (held, taken) = (self.live.whole(bytes)?, heir.server.whole(bytes)?);
        if held != taken {
            let differs = |(held, taken): &(&str, &str)| held != taken;
            let (held, taken) = held
                .lines()
                .zip(taken.lines())
                .find(differs)
                .unwrap_or_default();
            return Err(format!("{}:\nlives   {held}\nfollows {taken}", heir.path).into());
        }
        let late = match (self.live.deadline(), heir.server.deadline()) {
            (Some(live), Some(next)) if next > live => next.duration_since(live),
            (Some(live), Some(next)) => live.duration_since(next),
            (None, None) => Duration::ZERO,
            other => return Err(format!("{}: timers {other:?}", heir.path).into()),
        };
        if late > Duration::from_secs(30) {
            return Err(format!("{}: the timer moved by {late:?}", heir.path).into());
        }
        Ok(())
    }

    fn step(&mut self, op: &str, ordinal: i64, path: &str) -> TestResult {
        let before = moves(&self.live.rows()?);
        let reply = self.live.apply(op, ordinal)?;
        self.model.check(path, reply, &self.live)?;
        for heir in &mut self.heirs {
            // It went on by itself when it took over.
            if moves(&heir.server.rows()?) > before {
                if !matches!(op, "go" | "resume" | "resume/") {
                    return Err(format!("{} cannot follow {path}", heir.path).into());
                }
                continue;
            }
            // Only the server that refused the rows has to be told to go on.
            let op = if op == "resume" { "go" } else { op };
            heir.server
                .apply(op, ordinal)
                .map_err(|error| format!("{} then {op}: {error}", heir.path))?;
        }
        self.heirs.iter().try_for_each(|heir| self.compare(heir))
    }

    /// What the model lets happen to the server here, once for each place.
    fn ends(&mut self, plan: &Arc<Plan>, done: &str, died: &mut BTreeSet<String>) -> TestResult {
        for ending in ENDINGS {
            let at = format!("{done}{ending}");
            if !self.model.seen.contains_key(at.as_str()) || !died.insert(at.clone()) {
                continue;
            }
            if matches!(ending, "crash" | "older") {
                self.crash(plan, done, ending)?;
            } else if !self.live.refuses_damage(ending)? {
                return Err(format!("{at}: the damaged run was not refused").into());
            }
        }
        Ok(())
    }

    fn compare_histories(&self) -> TestResult {
        let live = history(&self.live.rows()?)?;
        for heir in &self.heirs {
            let next = history(&heir.server.rows()?)?;
            if next != live {
                let at = next
                    .iter()
                    .zip(&live)
                    .take_while(|(next, live)| next == live)
                    .count();
                return Err(format!(
                    "{}: row {at} is {:?}, not {:?}",
                    heir.path,
                    next.get(at),
                    live.get(at)
                )
                .into());
            }
        }
        Ok(())
    }
}

fn shape(path: &str) -> &str {
    path.split_once('-').map_or(path, |(shape, _)| shape)
}

/// Walks every path over plans of one shape and returns the disagreements.
fn walk_shape(model: &Model<'_>, wanted: &str) -> Vec<String> {
    let mut died = BTreeSet::new();
    let mut plans = BTreeMap::new();
    let mut wrong = Vec::new();
    for path in model.walks.iter().filter(|path| shape(path) == wanted) {
        let case = path.split_once(':').map_or(*path, |(case, _)| case);
        let plan = match plans.get(case) {
            Some(plan) => Arc::clone(plan),
            None => match Plan::new(case) {
                Ok(plan) => Arc::clone(plans.entry(case).or_insert(Arc::new(plan))),
                Err(error) => return vec![format!("{case}: {error}")],
            },
        };
        if let Err(error) = walk(model, &plan, path, &mut died) {
            wrong.push(format!("{path}\n  {error}"));
        }
    }
    // The server of a second crash is taken along by the walk itself.
    let once = |path: &&&str| {
        let end = ENDINGS.iter().find_map(|ending| path.strip_suffix(ending));
        shape(path) == wanted
            && end.is_some_and(|start| !start.contains("crash") && !start.contains("older"))
    };
    let ends = model.seen.keys().filter(once).count();
    if ends != died.len() {
        wrong.push(format!("{wanted}: {} of {ends} ends", died.len()));
    }
    wrong
}

fn walk(
    model: &Model<'_>,
    plan: &Arc<Plan>,
    path: &str,
    died: &mut BTreeSet<String>,
) -> TestResult {
    let (case, ops) = path.split_once(':').ok_or("path without a case")?;
    let mut walk = Walk {
        model,
        live: Server::start(plan)?,
        heirs: Vec::new(),
    };
    let mut done = format!("{case}:");
    for (ordinal, op) in ops.split(',').enumerate() {
        walk.ends(plan, &done, died)?;
        done.push_str(op);
        let ordinal = i64::try_from(ordinal)?
            .checked_add(1)
            .ok_or("step ordinal overflow")?;
        walk.step(op, ordinal, &done)
            .map_err(|error| format!("{done}: {error}"))?;
        done.push(',');
    }
    walk.ends(plan, &done, died)?;
    walk.compare_histories()
}

/// The next server works before it dies: `first server, death, operations, death`. The last
/// server must hold what the model says and what the one before it held.
fn dies_at_work(model: &Model<'_>, path: &str) -> TestResult {
    let (case, ops) = path.split_once(':').ok_or("path without a case")?;
    let plan = Arc::new(Plan::new(case)?);
    let mut server = if ops.starts_with("crash") {
        Server::admits(&plan)?
    } else {
        Server::start(&plan)?
    };
    let mut done = format!("{case}:");
    for (op, ordinal) in ops.split(',').zip(1..) {
        done.push_str(op);
        if matches!(op, "crash" | "older") {
            let mut left = server.rows()?;
            if op == "older" {
                left.truncate(behind_last_failure(&left)?);
            }
            let (next, recovered) = server.leaves(&left)?;
            recovered?;
            model.check(&done, "Recovered", &next)?;
            if op == "crash" && moves(&left) == moves(&next.rows()?) {
                let bytes = left.len() == next.rows()?.len();
                if server.whole(bytes)? != next.whole(bytes)? {
                    return Err(format!("{done}: the run changed").into());
                }
            }
            server = next;
        } else {
            let _served = server.apply(op, ordinal)?;
        }
        done.push(',');
    }
    Ok(())
}

#[test]
fn a_server_that_worked_dies_too() -> TestResult {
    let model = Model::read(include_str!("fixtures/recovery_cuts.txt"))?;
    let dead = |op: &str| matches!(op, "crash" | "older");
    let worked = |path: &&&str| {
        let ops: Vec<&str> = path.split([':', ',']).skip(1).collect();
        let first = ops.iter().position(|op| dead(op));
        ops.last().is_some_and(|op| dead(op))
            && first.is_some_and(|first| ops.iter().skip(first).any(|op| !dead(op)))
    };
    let paths: Vec<&str> = model.seen.keys().filter(worked).copied().collect();
    try_assert_eq!(paths.len(), 390)?;
    let mut wrong = Vec::new();
    for path in paths {
        if let Err(error) = dies_at_work(&model, path) {
            wrong.push(format!("{path}: {error}"));
        }
    }
    ensure!(wrong.is_empty(), "{}:\n{}", wrong.len(), wrong.join("\n"))?;
    Ok(())
}

#[test]
fn recovery_cuts_replay_every_tlc_path() -> TestResult {
    let model = Model::read(include_str!("fixtures/recovery_cuts.txt"))?;
    let shapes: BTreeSet<&str> = model.walks.iter().map(|path| shape(path)).collect();
    let mut wrong = Vec::new();
    std::thread::scope(|scope| {
        let walks = shapes
            .iter()
            .map(|shape| scope.spawn(|| walk_shape(&model, shape)));
        for walked in walks.collect::<Vec<_>>() {
            match walked.join() {
                Ok(found) => wrong.extend(found),
                Err(_) => wrong.push("a walk panicked".to_owned()),
            }
        }
    });
    ensure!(
        wrong.is_empty(),
        "{} disagree:\n{}",
        wrong.len(),
        wrong.join("\n")
    )?;
    Ok(())
}

/// The shortest histories that a server once could not go on from. `older` cuts them behind the
/// last failure.
fn survives(case: &str, ops: &[&str], older: bool) -> TestResult {
    let mut server = Server::start(&Arc::new(Plan::new(case)?))?;
    for (op, ordinal) in ops.iter().zip(1..) {
        let _served = server.apply(op, ordinal)?;
    }
    let mut rows = server.rows()?;
    if older {
        rows.truncate(behind_last_failure(&rows)?);
    }
    let (_next, recovered) = server.leaves(&rows)?;
    Ok(recovered?)
}

#[test]
fn the_last_failure_before_a_handler_survives_a_crash() -> TestResult {
    survives("line-Now-handled-all", &["go", "fail", "fail"], true)?;
    survives("loop-Now-handled-all", &["go", "fail", "fail"], true)?;
    survives(
        "line-Later-handled-all",
        &["go", "fail", "expire", "fail"],
        true,
    )
}

/// A failure that no retry helps, although the action has a try left and retries at once.
#[test]
fn a_failure_given_up_early_survives_a_crash() -> TestResult {
    for (case, ops) in [
        ("line-Now-handled-all", &["go"][..]),
        ("loop-Now-handled-all", &["go", "done"]),
        ("lanes-Now-handled-all", &["go"]),
    ] {
        let mut server = Server::start(&Arc::new(Plan::new(case)?))?;
        for (op, ordinal) in ops.iter().zip(1..) {
            let _served = server.apply(op, ordinal)?;
        }
        let (next, recovered) = server.dies_behind_first_batch("give-up", 9)?;
        let rows = next.rows()?;
        // The line ends behind its handler, all in the one batch.
        if !matches!(rows.last(), Some(E::RunFinished { .. })) {
            recovered.map_err(|error| format!("{case}: {error}"))?;
        }
        // The next server stands behind the handler and not at the action that failed.
        ensure!(next.ticket().is_none_or(|ticket| ticket.attempt == 1))?;
        let failure = behind_last_failure(&rows)?;
        ensure!(matches!(rows.get(failure), Some(E::StepStarted { .. })))?;
    }
    Ok(())
}

/// A handler that waits for the outside itself: the next server holds the same run, and the
/// failed step has failed there, too.
#[test]
fn a_handler_that_waits_is_taken_over() -> TestResult {
    let act = "do: {action: '0', input: '$vars.one'}";
    let retried = format!("try_again: {{max_attempts: 2}}\n{act}");
    let works = [
        act,
        &retried,
        "wait: {event: '$vars.one', timeout: '$vars.one'}",
    ];
    let mut wrong = Vec::new();
    for shape in ["line", "loop", "lanes", "pages"] {
        for (kind, work) in ["Act", "Now", "Later"]
            .iter()
            .flat_map(|kind| works.map(|it| (kind, it)))
        {
            let plan = Plan::with_handler(&format!("{shape}-{kind}-handled-all"), work)?;
            let mut server = Server::start(&Arc::new(plan))?;
            for (op, ordinal) in ["go", "give-up"].iter().zip(1..) {
                let _served = server.apply(op, ordinal)?;
            }
            let (next, recovered) = server.dies()?;
            let same = recovered.is_ok() && next.whole(false)? == server.whole(false)?;
            if !same {
                wrong.push(format!("{shape} {kind} {work}: {recovered:?}"));
            }
        }
    }
    ensure!(wrong.is_empty(), "{}", wrong.join("\n"))?;
    Ok(())
}

#[test]
fn a_tenants_retry_timer_survives_a_crash() -> TestResult {
    survives("line-Later-handled-all", &["go", "fail"], false)
}

/// The checkpoint in a retry timer names the tenant of the run, and so does a row of the
/// admission. A journal in which they differ is damaged.
#[test]
fn a_checkpoint_of_another_tenant_is_refused() -> TestResult {
    let mut server = Server::start(&Arc::new(Plan::new("line-Later-handled-all")?))?;
    for (op, ordinal) in ["go", "fail"].iter().zip(1..) {
        let _served = server.apply(op, ordinal)?;
    }
    let mut rows = server.rows()?;
    let named = rows.iter_mut().find_map(|row| match row {
        E::TenantAdmissionEvent { tenant, .. } => Some(tenant),
        _ => None,
    });
    let tenant = named.ok_or("no row names the tenant")?;
    try_assert_eq!(*tenant, vb_core::ids::TenantId::new(7))?;
    *tenant = vb_core::ids::TenantId::new(8);
    let (next, recovered) = server.leaves(&rows)?;
    let refusal = recovered.err().ok_or("the run was taken over")?.to_string();
    ensure!(
        refusal.contains("checkpoint admission differs from durable admission"),
        "{refusal}"
    )?;
    ensure!(next.holds_nothing(Some(&rows))?)?;
    Ok(())
}
