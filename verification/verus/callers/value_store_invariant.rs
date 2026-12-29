const CALLS: [&str; 1] = ["arena_cap::has_room"];

#[path = "crates/vb_core/src/value_store.rs"]
mod value_store {
impl ValueStore {
    fn check_arena_cap(&self) -> CoreResult<()> {
        if arena_cap::has_room(self.total_arena_count(), self.max_arena_entries) {
            return Ok(());
        }
        Err(CoreError::BudgetExceeded {
            budget: "max_slots",
            limit: self.max_arena_entries,
        })
    }

    pub fn total_arena_count(&self) -> u64 {
        let mut total = 0u64;
        total = total.saturating_add(checked_len_to_u64(self.symbols.len()));
        total = total.saturating_add(checked_len_to_u64(self.lists.len()));
        total = total.saturating_add(checked_len_to_u64(self.objects.len()));
        total = total.saturating_add(checked_len_to_u64(self.blobs.len()));
        total
    }

}
}

#[path = "crates/vb_core/src/value_store/insert.rs"]
mod insert {
impl ValueStore {
    pub fn insert_symbol(&mut self, value: impl Into<Box<str>>) -> CoreResult<SymbolId> {
        let value = value.into();
        validate_symbol_len(value.len())?;
        self.check_arena_cap()?;
        let charge = self.usage.charge_text(value.len())?;
        let id = next_symbol_id(self.symbols.len())?;
        reserve_one(&mut self.symbols)?;
        self.symbols.push(value);
        self.usage.add(charge);
        Ok(id)
    }
}
}
