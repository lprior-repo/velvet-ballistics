//! Single-key refinement for the two membership harnesses. The driver includes
//! production aggregate code and the original proof bodies without rewriting
//! their assertions. Only successful single-slot allocation is modeled. This
//! does not verify hashing, timer cleanup, eviction or multi-key behavior.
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

struct IndexSet<K>(IndexMap<K, ()>);
impl<K: Eq> IndexSet<K> {
    fn new() -> Self {
        Self(IndexMap::new())
    }
    fn len(&self) -> usize {
        self.0.len()
    }
    fn contains(&self, key: &K) -> bool {
        self.0.contains_key(key)
    }
    fn insert(&mut self, key: K) -> bool {
        self.0.insert(key, ()).is_none()
    }
    fn swap_remove(&mut self, key: &K) -> bool {
        self.0.swap_remove(key).is_some()
    }
    fn shift_remove(&mut self, key: &K) -> bool {
        self.swap_remove(key)
    }
    fn try_reserve(&mut self, n: usize) -> Result<(), ()> {
        self.0.try_reserve(n)
    }
    fn iter(&self) -> impl Iterator<Item = &K> {
        self.0.0.iter().map(|(key, _)| key)
    }
}

include!("runtime_state.rs");
include!("run_aggregate.rs");
include!("terminal.rs");
impl RunAggregate {
    // Neither harness arms a timer.
    fn pending_timer_remove(&mut self, _: RunId) -> Option<()> {
        None
    }
}
include!("proofs.rs");
