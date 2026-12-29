use super::{CommandOutcome, lookup, record};
use std::collections::VecDeque;

// Same run with different tickets, same ticket across runs, and no ticket.
type Key = (u64, Option<u64>);
const KEYS: [Key; 4] = [(0, None), (0, Some(0)), (0, Some(1)), (1, Some(0))];

fn state(code: u8) -> CommandOutcome {
    match code {
        0 => CommandOutcome::Queued,
        1 => CommandOutcome::Applied,
        2 => CommandOutcome::Dropped {
            reason: String::new(),
        },
        _ => CommandOutcome::Unknown,
    }
}

// Every ordered pair of distinct keys and outcomes is reachable by two inserts.
// Check queue order directly: a refreshed oldest key must still be evicted first.
fn transition(len: usize, keys: [Key; 3], values: [u8; 3], probe: Key) {
    let [first, second, incoming] = keys;
    let [a, b, next] = values;
    let mut table = match len {
        0 => VecDeque::with_capacity(2),
        1 => VecDeque::from([(first, state(a))]),
        _ => VecDeque::from([(first, state(a)), (second, state(b))]),
    };
    record::<_, 2>(&mut table, incoming, state(next));
    let expected = match len {
        0 => [(incoming, next), (incoming, next)],
        1 if incoming == first => [(first, next), (first, next)],
        1 => [(first, a), (incoming, next)],
        _ if incoming == first => [(first, next), (second, b)],
        _ if incoming == second => [(first, a), (second, next)],
        _ => [(second, b), (incoming, next)],
    };
    verify(&table, expected, probe);
}

fn verify(table: &VecDeque<(Key, CommandOutcome)>, expected: [(Key, u8); 2], key: Key) {
    let [(old, a), (new, b)] = expected;
    assert_eq!(table.len(), if old == new { 1 } else { 2 });
    assert_eq!(table.front(), Some(&(old, state(a))));
    assert_eq!(table.back(), Some(&(new, state(b))));
    let outcome = if key == old {
        state(a)
    } else if key == new {
        state(b)
    } else {
        CommandOutcome::Unknown
    };
    assert_eq!(lookup(table, key), outcome);
}

#[cfg(test)]
#[test]
fn all_bounded_transitions() {
    for len in 0..=2 {
        for first in KEYS {
            for second in KEYS.into_iter().filter(|key| *key != first) {
                for incoming in KEYS {
                    for code in 0u8..64 {
                        for probe in KEYS {
                            transition(
                                len,
                                [first, second, incoming],
                                [code & 3, (code >> 2) & 3, code >> 4],
                                probe,
                            );
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
#[test]
fn replacement_retains_the_drop_reason() {
    let mut table = VecDeque::new();
    let dropped = CommandOutcome::Dropped {
        reason: String::from("capacity"),
    };
    record::<_, 2>(&mut table, KEYS[0], CommandOutcome::Queued);
    record::<_, 2>(&mut table, KEYS[0], dropped.clone());
    assert_eq!(lookup(&table, KEYS[0]), dropped);
}

#[cfg(kani)]
fn key() -> Key {
    KEYS[usize::from(kani::any::<u8>() & 3)]
}

// Separate concrete deque layouts avoid merging heap objects in CBMC.
#[cfg(kani)]
#[kani::proof]
#[kani::unwind(6)]
fn bounded_ticket_empty() {
    transition(0, [key(), key(), key()], kani::any(), key());
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(6)]
fn bounded_ticket_partial() {
    transition(1, [key(), key(), key()], kani::any(), key());
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(6)]
fn bounded_ticket_full() {
    let keys = [key(), key(), key()];
    kani::assume(keys[0] != keys[1]);
    kani::cover!(keys[2] == keys[0], "oldest updated in place");
    kani::cover!(keys[2] != keys[0] && keys[2] != keys[1], "oldest evicted");
    transition(2, keys, kani::any(), key());
}
