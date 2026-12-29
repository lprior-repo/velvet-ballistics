use crate::shard::types::{RunAggregate, RuntimeState};
type Check<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn state(code: u8) -> Check<Option<RuntimeState>> {
    Ok(match code {
        b'0' => None,
        b'1' => Some(RuntimeState::Running),
        b'2' => Some(RuntimeState::Resumable),
        b'3' => Some(RuntimeState::Failed),
        _ => return Err("invalid slot state".into()),
    })
}

fn id(code: u8) -> RunId {
    RunId::new(u64::from(code))
}

#[test]
fn run_slots_replay_every_tlc_edge() -> Check {
    let rows = include_str!("../../tests/fixtures/run_slots.txt");
    check_assert_eq!(rows.lines().count(), 225);
    for row in rows.lines() {
        let [held, key, old, op, r, arg, result, owner, stored, value] = *row.as_bytes() else {
            return Err(row.into());
        };
        let mut slots = RunAggregate::try_with_timer_capacity(1)?;
        let runs = Default::default();
        slots.checked_out_insert(id(b'3'), 1)?;
        check_condition!(slots.terminal_insert(&runs, id(b'3'), 1)?);
        if let Some(initial) = state(old)? {
            slots.checked_out_insert(id(key), 1)?;
            check_assert_eq!(
                slots.runtime_state_insert(&runs, id(key), initial, 1)?,
                None
            );
            slots.checked_out_remove(id(key));
        }
        if held != b'0' {
            slots.checked_out_insert(id(held), 1)?;
        }
        let run = id(r);
        let actual = match op {
            b'1' => slots.checked_out_insert(run, 1).map(|()| None),
            b'2' => {
                slots.checked_out_remove(run);
                Ok(None)
            }
            b'3' => slots.runtime_state_insert(&runs, run, state(arg)?.ok_or(row)?, 1),
            b'4' => {
                slots.runtime_state_remove(run);
                Ok(None)
            }
            _ => return Err(row.into()),
        };
        let expected = match result {
            b'4' => Err(RuntimeError::RunAlreadyExists),
            b'5' => Err(RuntimeError::ActiveRunCapacityExceeded { capacity: 1 }),
            b'6' => Err(RuntimeError::UnsupportedOperation {
                operation: "runtime_state_failed_terminal_split",
            }),
            b'7' => Err(RuntimeError::RunNotFound),
            other => Ok(state(other)?),
        };
        check_assert_eq!(actual, expected, "{row}");
        check_assert_eq!(slots.checked_out_len(), usize::from(owner != b'0'), "{row}");
        check_condition!(slots.terminal_contains(id(b'3')));
        for code in b'1'..=b'3' {
            check_assert_eq!(slots.checked_out_contains(id(code)), owner == code, "{row}");
            check_assert_eq!(
                slots.runtime_state_get(id(code)),
                if code == stored { state(value)? } else { None },
                "{row}"
            );
        }
    }
    Ok(())
}
