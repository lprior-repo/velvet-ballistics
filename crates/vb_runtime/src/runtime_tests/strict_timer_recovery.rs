use super::*;
use std::path::Path;
use vb_storage::recovery::complete_scalar::replay_complete_scalar;

struct Owner {
    runtime: Runtime,
    db: Arc<FjallJournal>,
}

impl Owner {
    fn open(path: &Path, fault: Option<Refusal>) -> TraceResult<Self> {
        let db = Arc::new(FjallJournal::open(path, None)?);
        let port: SharedRuntimeJournal = match fault {
            Some(target) => Arc::new(RefuseBatch(
                StorageRuntimeJournal::strict(db.clone()),
                target,
            )),
            None => StorageRuntimeJournal::shared_strict(db.clone()),
        };
        Ok(Self {
            runtime: strict_runtime(port)?,
            db,
        })
    }

    fn start(&mut self, workflow: &CompiledWorkflow) -> TraceResult<Vec<JournalEvent>> {
        vb_storage::submit_artifact_with_contracts(&self.db, workflow, RuntimePolicy::Strict, &[])?;
        self.runtime.submit_direct_with_grants_and_contracts(
            TRACE_RUN,
            workflow.clone(),
            CapabilitySet::empty(),
            Box::default(),
        )?;
        prop_assert_eq!(self.runtime.tick_all(), Ok(true));
        let (rows, generation) = strict_history(&self.db, b'1')?;
        prop_assert_eq!(generation, Some(9));
        Ok(rows)
    }

    // The caller drops the old owner before opening this one. Observe the
    // exact prefix before the first recovery command can publish a new row.
    fn restore(&mut self, before: &[JournalEvent], terminal: bool) -> TestCaseResult {
        let reopened = self.db.events_for_run_full(TRACE_RUN)?;
        prop_assert_eq!(reopened.as_slice(), before);
        if terminal {
            prop_assert_eq!(
                self.runtime.recover_and_resume(TRACE_RUN),
                Err(RuntimeError::RecoveryCannotResume {
                    reason: "terminal_state".into()
                })
            );
        } else {
            self.runtime.recover_and_resume(TRACE_RUN)?;
            prop_assert_eq!(self.runtime.tick_all(), Ok(true));
        }
        Ok(())
    }

    fn fire(&mut self, edge: &str) -> TestCaseResult {
        let token = self.runtime.capture_timer_entry(TRACE_RUN)?;
        self.runtime.timer_entry_fired(token)?;
        let expected = match edge {
            "XG" => Err(RuntimeError::UnsupportedOperation {
                operation: "refused_second_schedule",
            }),
            "XH" => Err(RuntimeError::UnsupportedOperation {
                operation: "refused_finish",
            }),
            _ => Ok(true),
        };
        prop_assert_eq!(self.runtime.tick_all(), expected);
        Ok(())
    }
}

// The initial admission carries the artifact and policy digests. Bind those
// rows to the submitted workflow, then predict every subsequent row exactly.
fn expected_history(
    mut rows: Vec<JournalEvent>,
    plan: &CompiledWorkflow,
) -> TraceResult<Vec<JournalEvent>> {
    use JournalEvent as E;
    let [
        E::RunAccepted { workflow, .. },
        E::RunAdmissionBudget {
            policy: RuntimePolicy::Strict,
            ..
        },
        E::CompatibilityDecisionEvent { .. },
        E::RunBudgetOriginEvent { .. },
        E::StepStarted {
            step: init,
            attempt: 1,
            ..
        },
        E::SlotWrittenEvent {
            slot, attempt: 1, ..
        },
        E::StepSucceeded {
            step: succeeded,
            output,
            ..
        },
        E::StepStarted {
            step: first,
            attempt: 1,
            ..
        },
        E::WaitScheduledEvent { .. },
    ] = rows.as_slice()
    else {
        return Err(TestCaseError::fail("unexpected first wait prefix"));
    };
    prop_assert_eq!(*workflow, plan.digest());
    prop_assert_eq!(
        (*init, *succeeded, *first),
        (StepIdx::ZERO, StepIdx::ZERO, StepIdx::new(1))
    );
    prop_assert_eq!((*slot, *output), (SlotIdx::ZERO, SlotIdx::ZERO));
    let run = TRACE_RUN;
    let step = StepIdx::new(2);
    let finish = StepIdx::new(3);
    rows.extend([
        E::WaitResolvedEvent {
            run,
            seq: EventSeq::new(9),
            step: StepIdx::new(1),
            attempt: 1,
        },
        E::StepStarted {
            run,
            seq: EventSeq::new(10),
            step,
            attempt: 1,
        },
        E::WaitScheduledEvent {
            run,
            seq: EventSeq::new(11),
            step,
            attempt: 1,
        },
        E::WaitResolvedEvent {
            run,
            seq: EventSeq::new(12),
            step,
            attempt: 1,
        },
        E::StepStarted {
            run,
            seq: EventSeq::new(13),
            step: finish,
            attempt: 1,
        },
        E::StepSucceeded {
            run,
            seq: EventSeq::new(14),
            step: finish,
            output: SlotIdx::ZERO,
        },
        E::RunFinished {
            run,
            seq: EventSeq::new(15),
            result: SlotIdx::ZERO,
            attempt: 1,
        },
    ]);
    Ok(rows)
}

struct Projection {
    workflow: CompiledWorkflow,
    full: Vec<JournalEvent>,
    first: TimerEntry,
    phase: u8,
    // Counters belong to one owner. Reopening an already finished run
    // observes its receipt but never registers it with the fresh shard.
    completed_here: bool,
}

impl Projection {
    fn absent(&self) -> RuntimeError {
        if self.phase == b'0' && !self.completed_here {
            RuntimeError::RunNotFound
        } else {
            RuntimeError::InvalidTimerFire
        }
    }

    fn check(&self, owner: &Owner) -> TraceResult<Vec<JournalEvent>> {
        let (length, pc, charged, generation) = match self.phase {
            b'1' => (9, 1, 2, Some(9)),
            b'G' => (10, 2, 2, None),
            b'2' => (12, 2, 3, Some(12)),
            b'H' => (13, 3, 3, None),
            b'0' => (16, 3, 4, None),
            _ => return Err(TestCaseError::fail("unknown durable phase")),
        };
        let rows = owner.db.events_for_run_full(TRACE_RUN)?;
        prop_assert_eq!(Some(rows.as_slice()), self.full.get(..length));
        let frame = replay_complete_scalar(&rows, &self.workflow)?
            .ok_or_else(|| TestCaseError::fail("missing scalar replay"))?
            .into_frame();
        prop_assert_eq!((frame.pc(), frame.executed()), (StepIdx::new(pc), charged));
        let rt = &owner.runtime;
        if self.phase != b'0' {
            check_progress(rt, pc, charged)?;
        }
        let token = generation.map(|generation| TimerEntry {
            generation,
            ..self.first
        });
        prop_assert_eq!(
            rt.capture_timer_entry(TRACE_RUN),
            token.ok_or_else(|| self.absent())
        );
        let status = rt.shard_status(0)?;
        prop_assert_eq!(status.command_queue_depth, 0);
        prop_assert_eq!(status.active_runs, usize::from(self.phase != b'0'));
        let shard = rt
            .shards
            .first()
            .ok_or_else(|| TestCaseError::fail("missing shard"))?;
        prop_assert_eq!(shard.terminal_runs_contains(TRACE_RUN), self.completed_here);
        prop_assert_eq!(
            shard.runtime_state_get(TRACE_RUN),
            (self.phase != b'0').then_some(RuntimeState::Resumable)
        );
        let counts = rt.counters_snapshot();
        prop_assert_eq!(
            (counts.runs_completed, counts.runs_failed),
            (u64::from(self.completed_here), 0)
        );
        Ok(rows)
    }
}

fn follow_recovery(trace: &str, at: Instant) -> TestCaseResult {
    // The model allows one refused batch. Only that batch is intercepted
    // and all owners after the refusal use the ordinary strict port.
    let mut fault = trace.split_whitespace().find_map(|edge| match edge {
        "XG" => Some(Refusal::Schedule),
        "XH" => Some(Refusal::Finish),
        _ => None,
    });
    let dir = tempfile::tempdir()?;
    let mut owner = Owner::open(dir.path(), fault)?;
    let workflow = strict_workflow()?;
    let rows = owner.start(&workflow)?;
    let full = expected_history(rows, &workflow)?;
    let first = owner.runtime.capture_timer_entry(TRACE_RUN)?;
    prop_assert_eq!(
        (first.run, first.kind, first.deadline),
        (TRACE_RUN, PendingTimerKind::Wait, at)
    );
    let mut state = Projection {
        workflow,
        full,
        first,
        phase: b'1',
        completed_here: false,
    };
    let mut before = state.check(&owner)?;
    let mut credits = 2u8;
    for edge in trace.split_whitespace() {
        let &[op, expected] = edge.as_bytes() else {
            return Err(TestCaseError::fail("malformed recovery edge"));
        };
        match (state.phase, edge) {
            (b'1', "F2" | "XG") | (b'2', "F0" | "XH") => {
                if op == b'X' && (credits == 0 || fault.take().is_none()) {
                    return Err(TestCaseError::fail("refusal outside model bounds"));
                }
                owner.fire(edge)?;
                state.completed_here = expected == b'0';
            }
            (b'1', "R1") | (b'G' | b'2', "R2") | (b'H' | b'0', "R0") => {
                credits = credits
                    .checked_sub(1)
                    .ok_or_else(|| TestCaseError::fail("third restart"))?;
                drop(owner);
                owner = Owner::open(dir.path(), fault)?;
                owner.restore(&before, state.phase == b'0')?;
                state.completed_here = state.phase == b'H';
            }
            (b'2', "S2") | (b'0', "S0") => {
                prop_assert_eq!(owner.runtime.timer_entry_fired(first), Err(state.absent()));
            }
            _ => {
                return Err(TestCaseError::fail(format!(
                    "unexpected edge {edge} in {trace}"
                )));
            }
        }
        state.phase = expected;
        before = state.check(&owner)?;
    }
    drop(owner);
    dir.close()?;
    Ok(())
}

#[test]
fn strict_timer_dst_replays_recovery_edges() -> TestCaseResult {
    let traces = include_str!("../../tests/fixtures/strict_timer_recovery.txt");
    let mut seen = std::collections::BTreeSet::new();
    let at = Instant::now();
    prop_assert_eq!(traces.split_whitespace().count(), 247);
    for trace in traces.lines() {
        prop_assert!(!trace.trim().is_empty() && seen.insert(trace));
        with_test_time(at, Some(1_000), || follow_recovery(trace, at))
            .map_err(|error| TestCaseError::fail(format!("trace {trace}: {error}")))?;
    }
    prop_assert_eq!(seen.len(), 69);
    Ok(())
}
