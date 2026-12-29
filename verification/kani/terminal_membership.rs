//! One map entry and two ordered set entries. Production methods and the
//! original membership assertions run unchanged. Successful allocation only,
//! no hashing or timer cleanup proof. Restoration requires a freed slot.
#![forbid(unsafe_code)]
#![allow(dead_code)]
use std::mem::ManuallyDrop;

#[derive(Clone, Copy, PartialEq, Eq)]
struct RunId(u64);
impl RunId {
    fn new(raw: u64) -> Self {
        Self(raw)
    }
}

type RunState = ();
type ActionTicket = ();
type RuntimeResult<T> = Result<T, RuntimeError>;
enum RuntimeError {
    RunAlreadyExists,
    RunNotFound,
    ActiveRunCapacityExceeded { capacity: usize },
    UnsupportedOperation { operation: &'static str },
}

mod shard {
    pub mod run_table;
    pub mod fixed_timers {
        pub struct AdmittedTimers;
        impl AdmittedTimers {
            pub fn empty() -> Self {
                Self
            }
            pub fn try_new(_: usize) -> crate::RuntimeResult<Self> {
                Ok(Self)
            }
        }
    }
}

struct IndexMap<K, V>(Option<(K, V)>);
impl<K: Eq, V> IndexMap<K, V> {
    fn new() -> Self {
        Self(None)
    }
    fn len(&self) -> usize {
        usize::from(self.0.is_some())
    }
    fn get(&self, key: &K) -> Option<&V> {
        self.0.as_ref().filter(|(k, _)| k == key).map(|(_, v)| v)
    }
    fn contains_key(&self, key: &K) -> bool {
        self.get(key).is_some()
    }
    fn try_reserve(&mut self, n: usize) -> Result<(), ()> {
        assert!(self.0.is_none() && n == 1);
        Ok(())
    }
    fn insert(&mut self, key: K, value: V) -> Option<V> {
        assert!(self.0.is_none() || self.contains_key(&key));
        self.0.replace((key, value)).map(|(_, v)| v)
    }
    fn swap_remove(&mut self, key: &K) -> Option<V> {
        if self.contains_key(key) {
            self.0.take().map(|(_, v)| v)
        } else {
            None
        }
    }
}

// Occupied slots form a prefix. With at most two entries, removing the
// first by shift or by swap has the same effect.
struct IndexSet<K>(Option<K>, Option<K>);
impl<K: Eq> IndexSet<K> {
    fn new() -> Self {
        Self(None, None)
    }
    fn len(&self) -> usize {
        usize::from(self.0.is_some()) + usize::from(self.1.is_some())
    }
    fn get_index_of(&self, key: &K) -> Option<usize> {
        if self.0.as_ref() == Some(key) {
            Some(0)
        } else if self.1.as_ref() == Some(key) {
            Some(1)
        } else {
            None
        }
    }
    fn contains(&self, key: &K) -> bool {
        self.get_index_of(key).is_some()
    }
    fn insert(&mut self, key: K) -> bool {
        if self.contains(&key) {
            return false;
        }
        self.shift_insert(self.len(), key)
    }
    fn shift_insert(&mut self, index: usize, key: K) -> bool {
        // IndexSet moves an existing key; new keys can also append.
        let existed = self.contains(&key);
        if existed {
            assert!(index < self.len());
            self.shift_remove(&key);
        }
        assert!(index <= self.len());
        assert!(self.1.is_none());
        if index == 0 {
            self.1 = self.0.replace(key);
        } else {
            self.1 = Some(key);
        }
        !existed
    }
    fn swap_remove(&mut self, key: &K) -> bool {
        self.shift_remove(key)
    }
    fn shift_remove(&mut self, key: &K) -> bool {
        match self.get_index_of(key) {
            Some(0) => self.0 = self.1.take(),
            Some(1) => self.1 = None,
            _ => return false,
        }
        true
    }
    fn try_reserve(&mut self, n: usize) -> Result<(), ()> {
        assert!(n == 1 && self.len() < 2);
        Ok(())
    }
    fn iter(&self) -> impl Iterator<Item = &K> {
        self.0.iter().chain(self.1.iter())
    }
}

include!("runtime_state.rs");
use aggregate::RunAggregate;
mod aggregate {
    use super::*;
    include!("run_aggregate.rs");
    include!("terminal.rs");
    impl RunAggregate {
        // No harness arms a timer.
        fn pending_timer_remove(&mut self, _: RunId) -> Option<()> {
            None
        }
    }
}
include!("proofs.rs");

#[kani::proof]
fn kani_terminal_position_restore() {
    let first = RunId::new(kani::any());
    let second = RunId::new(first.0 ^ 1);
    let mut aggregate = RunAggregate::new();
    let runs = IndexMap::new();
    assert!(aggregate.checked_out_insert(first, 2).is_ok());
    assert!(matches!(
        aggregate.terminal_insert(&runs, first, 2),
        Ok(true)
    ));
    assert!(aggregate.checked_out_insert(second, 2).is_ok());
    assert!(matches!(
        aggregate.terminal_insert(&runs, second, 2),
        Ok(true)
    ));
    assert!(aggregate.terminal_position(first) == Some(0));
    assert!(aggregate.terminal_position(second) == Some(1));
    aggregate.terminal_remove(first);
    assert!(aggregate.terminal_position(first).is_none());
    assert!(aggregate.terminal_position(second) == Some(0));
    let requested: usize = kani::any();
    aggregate.restore_terminal_position(first, requested);
    let expected = usize::from(requested != 0);
    assert!(aggregate.terminal_position(first) == Some(expected));
    assert!(aggregate.terminal_position(second) == Some(1 - expected));
}
