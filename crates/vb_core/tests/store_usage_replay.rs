//! Replay a mixed chain, then force all three budgets to compete on the same child.
#![forbid(unsafe_code)]

#[macro_use]
#[path = "common/checks.rs"]
mod checks;

use vb_core::limits::{MAX_VALUE_DEPTH, MAX_VALUE_EDGES, MAX_VALUE_STORE_BYTES};
use vb_core::{CoreError, ObjectField, SlotValue, SymbolId, ValueStore};

type Check<T> = Result<T, Box<dyn std::error::Error>>;

// Independent tariff, not the production charge helpers. Each wrapper contains
// the previous tip and scalar siblings, so its height is exactly its ordinal.
#[derive(Default)]
struct Model {
    bytes: u64,
    edges: u64,
    longest: u64,
    depth: u32,
}

impl Model {
    fn check(&self, store: &ValueStore) {
        assert_eq!(store.used_bytes(), self.bytes);
        assert_eq!(store.used_edges(), self.edges);
        assert_eq!(store.longest_list(), self.longest);
    }

    fn charge(&mut self, bytes: u64, edges: u64) -> Check<()> {
        self.bytes = self.bytes.checked_add(bytes).ok_or("model byte overflow")?;
        self.edges = self.edges.checked_add(edges).ok_or("model edge overflow")?;
        Ok(())
    }

    fn list(&mut self, n: u32) -> Check<()> {
        let n = u64::from(n);
        let bytes = n
            .checked_mul(17)
            .and_then(|v| v.checked_add(192))
            .ok_or("list tariff overflow")?;
        self.charge(bytes, n)?;
        self.longest = self.longest.max(n);
        Ok(())
    }

    fn wrap(
        &mut self,
        store: &mut ValueStore,
        keys: [SymbolId; 2],
        tip: SlotValue,
        object: bool,
    ) -> Check<SlotValue> {
        let next = if object {
            self.charge(512 + 2 * 176, 4)?;
            SlotValue::Object(store.insert_object(vec![
                ObjectField::clean(keys[0], tip),
                ObjectField::clean(keys[1], SlotValue::Null),
            ])?)
        } else {
            self.list(3)?;
            SlotValue::List(store.insert_list(vec![SlotValue::Null, tip, SlotValue::I64(0)])?)
        };
        self.depth = self.depth.checked_add(1).ok_or("model depth overflow")?;
        self.check(store);
        Ok(next)
    }
}

fn refused(
    store: &mut ValueStore,
    tip: SlotValue,
    key: SymbolId,
    budget: &'static str,
    limit: u64,
) {
    let before = store.clone();
    let error = CoreError::BudgetExceeded { budget, limit };
    assert_eq!(store.insert_list(vec![tip]), Err(error.clone()));
    assert_eq!(*store, before);
    assert_eq!(
        store.insert_object(vec![ObjectField::clean(key, tip)]),
        Err(error)
    );
    assert_eq!(*store, before);
}

fn chain(object_first: bool) -> Check<(ValueStore, Model, SlotValue, SymbolId)> {
    let mut store = ValueStore::new();
    let mut model = Model::default();
    let keys = [store.insert_symbol("a")?, store.insert_symbol("b")?];
    model.bytes = 2 * 193;
    model.check(&store);
    let mut tip = SlotValue::Null;
    while model.depth < MAX_VALUE_DEPTH {
        let object = (model.depth.is_multiple_of(2)) == object_first;
        tip = model.wrap(&mut store, keys, tip, object)?;
        let restored = ValueStore::from_checkpoint_v1(store.checkpoint_v1())?;
        check_assert_eq!(restored, store);
        store = restored;
    }
    Ok((store, model, tip, keys[0]))
}

#[test]
fn mixed_depth_refuses_both_wrappers_but_allows_shallow_siblings() -> Check<()> {
    for start in [false, true] {
        let (mut store, mut model, tip, key) = chain(start)?;
        refused(&mut store, tip, key, "value_depth", u64::from(model.depth));
        store.insert_list(vec![SlotValue::Null])?;
        model.list(1)?;
        model.check(&store);
    }
    Ok(())
}

#[test]
fn competing_limits_refuse_bytes_before_edges_before_depth() -> Check<()> {
    let (mut store, mut model, tip, key) = chain(false)?;
    while model.edges < MAX_VALUE_EDGES {
        let n = (MAX_VALUE_EDGES - model.edges).min(50_000);
        store.insert_list(vec![SlotValue::Null; usize::try_from(n)?])?;
        model.list(u32::try_from(n)?)?;
        model.check(&store);
    }
    refused(&mut store, tip, key, "value_edges", MAX_VALUE_EDGES);
    let payload = MAX_VALUE_STORE_BYTES - model.bytes - 192;
    store.insert_blob(vec![0_u8; usize::try_from(payload)?])?;
    model.charge(payload.checked_add(192).ok_or("blob tariff overflow")?, 0)?;
    model.check(&store);
    refused(
        &mut store,
        tip,
        key,
        "value_store_bytes",
        MAX_VALUE_STORE_BYTES,
    );
    Ok(())
}
