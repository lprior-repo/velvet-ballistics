struct Offer {
    ticket: ActionTicket,
    before: Vec<J>,
    batch: Vec<J>,
    prior: Option<ActionTicket>,
}

impl Offer {
    fn durable(&self, rows: &[J]) -> bool {
        let suffix = rows.strip_prefix(self.before.as_slice());
        assert!(
            suffix == Some(&[])
                || suffix == Some(&self.batch[..])
                || (self.prior.is_some() && suffix == Some(&self.batch[..1])),
            "{rows:?}"
        );
        suffix == Some(&self.batch[..])
    }

    fn observe(
        &self,
        phase: u8,
        action: &str,
        runtime: &Runtime,
        db: &FjallJournal,
    ) -> Case<String> {
        let run = self.ticket.run;
        let live = runtime.lookup_pending_action_ticket(run, 0);
        if let Some(ticket) = live {
            check_condition!(
                ticket == self.ticket || Some(ticket) == self.prior,
                "{ticket:?}"
            );
        }
        let events = db.events_for_run_full(run)?;
        let durable = self.durable(&events);
        let orphan = action == "ImportFailureOnly" || action == "Block";
        check_assert_eq!(
            events.len(),
            self.before.len()
                + if durable {
                    self.batch.len()
                } else {
                    usize::from(orphan)
                }
        );
        let queued = runtime.shard_status(0)?.command_queue_depth;
        Ok(format!(
            "{phase}|{action}|{}|{}|{queued}",
            u8::from(durable),
            live.map_or(0, |ticket| ticket.attempt)
        ))
    }
}

fn dispatch_cut(attempt: u16, cut: &'static str) -> Case<Vec<String>> {
    let run = RunId::new(1);
    let dir = tempfile::tempdir()?;
    let db = Arc::new(FjallJournal::open(dir.path(), None)?);
    let captured = Arc::new(Mutex::new(None));
    let capture = captured.clone();
    let fault = || RuntimeError::UnsupportedOperation {
        operation: "dispatch_interrupted",
    };
    let port = super::batch_port::intercept(&db, move |inner, events, seq| {
        let Some(RuntimeJournalEvent::ActionScheduledTicket { ticket, .. }) = events.last() else {
            return inner.append_sequenced_batch(events, seq);
        };
        if ticket.attempt != attempt {
            return inner.append_sequenced_batch(events, seq);
        }
        let start = usize::from(attempt > 1);
        if !matches!(&events[start..], [
            RuntimeJournalEvent::StepStarted { run: owner, step: StepIdx::ZERO, attempt: 1 },
            RuntimeJournalEvent::ActionScheduledTicket { .. }
        ] if *owner == run)
        {
            return Err(RuntimeError::Recovery {
                error: format!("unexpected dispatch batch: {events:?}"),
            });
        }
        if (ticket.run, ticket.step, ticket.action) != (run, StepIdx::ZERO, ACTION) {
            return Err(RuntimeError::Recovery {
                error: format!("wrong dispatch ticket: {ticket:?}"),
            });
        }
        let store = inner
            .storage_journal()
            .ok_or(RuntimeError::RecoveryNotAvailable)?;
        let before = store.events_for_run_full(run)?;
        if usize::try_from(seq.get()).ok() != Some(before.len()) {
            return Err(RuntimeError::Recovery {
                error: format!("sequence {seq:?} after {} rows", before.len()),
            });
        }
        let prior = if attempt > 1 {
            if !matches!(events[0], RuntimeJournalEvent::ActionFailed {
                run: owner, step: StepIdx::ZERO, action: ACTION, attempt: n
            } if owner == run && n == attempt - 1)
            {
                return Err(RuntimeError::Recovery {
                    error: format!("wrong failure before retry: {events:?}"),
                });
            }
            let Some(J::ActionScheduledTicket { ticket: old, .. }) = before.last() else {
                return Err(RuntimeError::InvalidActionCompletion);
            };
            if old.attempt != attempt - 1 || ticket.fencing_token <= old.fencing_token {
                return Err(RuntimeError::Recovery {
                    error: format!("invalid retry: {old:?} -> {ticket:?}"),
                });
            }
            Some(*old)
        } else {
            None
        };
        let batch = events
            .iter()
            .zip(seq.get()..)
            .map(|(event, n)| {
                inner.convert_to_storage_event(event.clone(), vb_storage::EventSeq::new(n))
            })
            .collect::<crate::RuntimeResult<Vec<_>>>()?;
        let offer = Offer {
            ticket: *ticket,
            before,
            batch,
            prior,
        };
        let (owner, pending, queued) = crate::shard::impl_::SCHEDULE_OFFER
            .take()
            .ok_or(RuntimeError::InvalidActionCompletion)?;
        if owner != run || pending != prior {
            return Err(RuntimeError::Recovery {
                error: format!(
                    "offer owner {owner:?}, pending {pending:?}, expected {run:?}, {prior:?}"
                ),
            });
        }
        let observe = |phase, action: &str| -> crate::RuntimeResult<String> {
            let durable = offer.durable(&store.events_for_run_full(run)?);
            Ok(format!(
                "{phase}|{action}|{}|{}|{queued}",
                u8::from(durable),
                pending.map_or(0, |ticket| ticket.attempt)
            ))
        };
        let mut rows = vec![observe(1, "Offer")?];
        if matches!(cut, "Ack" | "LostAck") {
            inner.append_sequenced_batch(events, seq)?;
            rows.push(observe(2, "Sync")?);
        }
        if capture
            .lock()
            .map_err(|_| fault())?
            .replace((offer, rows))
            .is_some()
        {
            return Err(RuntimeError::Recovery {
                error: "duplicate dispatch capture".into(),
            });
        }
        if cut == "Ack" { Ok(()) } else { Err(fault()) }
    });
    let mut runtime = open_runtime(port)?;
    submit(&db, &runtime, run)?;
    for ordinal in 1..attempt {
        check_condition!(runtime.tick_all()?);
        let old = runtime
            .lookup_pending_action_ticket(run, 0)
            .ok_or("missing earlier attempt")?;
        check_assert_eq!(old.attempt, ordinal);
        runtime.fail_action(old, ActionFailureCode::Timeout.into())?;
    }
    crate::shard::impl_::SCHEDULE_OFFER.set(None);
    let result = runtime.tick_all();
    let (offer, mut rows) = captured
        .lock()
        .map_err(|_| fault())?
        .take()
        .ok_or_else(|| format!("{attempt} {cut}: no schedule, tick returned {result:?}"))?;
    let action = match result {
        Ok(true) => "Publish",
        Err(error) if error == fault() => {
            if offer.durable(&db.events_for_run_full(run)?) {
                "LostAck"
            } else {
                "Refuse"
            }
        }
        other => return Err(format!("{attempt} {cut}: {other:?}").into()),
    };
    rows.push(offer.observe(3, action, &runtime, &db)?);
    drop(runtime);
    if cut == "Orphan" {
        db.append_strict(&offer.batch[0])?;
    }
    crate::runtime::power::lose(dir.path(), db)?;
    let db = Arc::new(FjallJournal::open(dir.path(), None)?);
    let mut runtime = open_runtime(StorageRuntimeJournal::shared_strict(db.clone()))?;
    rows.push(offer.observe(
        4,
        if cut == "Orphan" {
            "ImportFailureOnly"
        } else {
            "Reopen"
        },
        &runtime,
        &db,
    )?);
    match runtime.recover_and_resume(run) {
        Err(RuntimeError::RecoveryCannotResume { reason })
            if reason == "immediate_retry_decision_missing" =>
        {
            rows.push(offer.observe(6, "Block", &runtime, &db)?);
        }
        Ok(()) => {
            rows.push(offer.observe(5, "Enqueue", &runtime, &db)?);
            let stored = offer.durable(&db.events_for_run_full(run)?);
            check_condition!(runtime.tick_all()?);
            rows.push(offer.observe(
                6,
                if stored || offer.prior.is_some() {
                    "Restore"
                } else {
                    "Schedule"
                },
                &runtime,
                &db,
            )?);
        }
        Err(other) => return Err(other.into()),
    }
    Ok(rows)
}

#[test]
fn journal_before_dispatch_replays_commit_cuts() -> Case {
    let mut actual = Vec::new();
    for attempt in 1..=3 {
        for cut in ["Ack", "LostAck", "Orphan", "Refuse"] {
            if attempt == 1 && cut == "Orphan" {
                continue;
            }
            for observation in dispatch_cut(attempt, cut)? {
                actual.push(format!("{attempt}|{cut}|{observation}"));
            }
        }
    }
    let expected = include_str!("../../tests/fixtures/dispatch_cuts.txt");
    check_assert_eq!(actual, expected.lines().collect::<Vec<_>>());
    Ok(())
}
