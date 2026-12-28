const CALLS: [&str; 5] = ["operand_bounds::fits", "operand_bounds::room", "operand_bounds::empty", "operand_bounds::same_key", "operand_bounds::top"];

#[path = "crates/vb_core/src/engine/expr_eval/stack.rs"]
mod stack_pins {
impl ExprStack {
    pub(super) fn new(capacity: u8) -> Result<Self, EngineError> {
        if super::operand_bounds::fits(usize::from(capacity), MAX_EXPRESSION_STACK_USIZE) {
            Ok(Self {
                values: [SlotValue::Null; MAX_EXPRESSION_STACK_USIZE],
                len: 0,
                capacity,
                taints: OperandTaints::new(),
            })
        } else {
            Err(EngineError::ExpressionStackOverflow { max: capacity })
        }
    }

    pub(super) fn result_taint(&self) -> Result<Taint, EngineError> {
        super::operand_bounds::top(self.len)
            .and_then(|index| self.taints.peek(usize::from(index)))
            .ok_or(EngineError::InternalInvariantViolation {
                reason: "expression result taint missing".into(),
            })
    }

    pub(super) fn push_tainted(
        &mut self,
        value: SlotValue,
        taint: Taint,
    ) -> Result<(), EngineError> {
        if !super::operand_bounds::room(self.len, self.capacity) {
            return Err(EngineError::ExpressionStackOverflow { max: self.capacity });
        }
        let index = usize::from(self.len);
        self.taints
            .put(index, taint)
            .ok_or(EngineError::ExpressionStackOverflow { max: self.capacity })?;
        *self
            .values
            .get_mut(index)
            .ok_or(EngineError::ExpressionStackOverflow { max: self.capacity })? = value;
        self.len = self
            .len
            .checked_add(1)
            .ok_or(EngineError::ExpressionStackOverflow { max: self.capacity })?;
        Ok(())
    }

    pub(super) fn pop_tainted(&mut self) -> Result<(SlotValue, Taint), EngineError> {
        if self.len == 0 {
            return Err(EngineError::ExpressionStackUnderflow);
        }
        self.len = self
            .len
            .checked_sub(1)
            .ok_or(EngineError::ExpressionStackUnderflow)?;
        let value = self.values.get(usize::from(self.len)).copied().ok_or(
            EngineError::InternalInvariantViolation {
                reason: "expression stack pop index checked by length".into(),
            },
        )?;
        let taint = self.taints.take(usize::from(self.len)).ok_or(
            EngineError::InternalInvariantViolation {
                reason: "expression stack taint missing".into(),
            },
        )?;
        Ok((value, taint))
    }

}
}

#[path = "crates/vb_core/src/engine/expr_eval/ops_text_list.rs"]
mod ops_text_list_pins {
pub(super) fn eval_has(stack: &mut ExprStack, store: &ValueStore) -> Result<(), EngineError> {
    let (object, key) = pop_pair(stack)?;
    let object_id = expect_object(object)?;
    let key = expect_symbol(key)?;
    let fields = store
        .object(object_id)
        .map_err(|_| EngineError::ObjectOutOfBounds { object: object_id })?;
    store
        .symbol(key)
        .map_err(|_| EngineError::SymbolOutOfBounds { symbol: key })?;
    let found = fields
        .iter()
        .any(|field| super::operand_bounds::same_key(field.key.get(), key.get()));
    push_value(stack, SlotValue::Bool(found))
}

pub(super) fn eval_contains(stack: &mut ExprStack, store: &ValueStore) -> Result<(), EngineError> {
    let (haystack, needle) = pop_pair(stack)?;
    if let SlotValue::List(id) = haystack {
        let (found, taint) = store
            .list_contains_with_taint(id, needle)
            .map_err(|_| EngineError::ListOutOfBounds { list: id })?;
        stack.join_operand_taint(taint);
        return push_value(stack, SlotValue::Bool(found));
    }
    let haystack_id = expect_symbol(haystack)?;
    let needle_id = expect_symbol(needle)?;
    let haystack_str = store
        .symbol(haystack_id)
        .map_err(|_| EngineError::SymbolOutOfBounds {
            symbol: haystack_id,
        })?;
    let needle_str = store
        .symbol(needle_id)
        .map_err(|_| EngineError::SymbolOutOfBounds { symbol: needle_id })?;
    push_value(stack, SlotValue::Bool(haystack_str.contains(needle_str)))
}

fn value_is_empty(value: SlotValue, store: &ValueStore) -> Result<bool, EngineError> {
    match value {
        SlotValue::Null => Ok(true),
        SlotValue::Symbol(id) => store
            .symbol(id)
            .map(|text| super::operand_bounds::empty(text.len()))
            .map_err(|_| EngineError::SymbolOutOfBounds { symbol: id }),
        SlotValue::List(id) => store
            .list(id)
            .map(|items| super::operand_bounds::empty(items.len()))
            .map_err(|_| EngineError::ListOutOfBounds { list: id }),
        SlotValue::Object(id) => store
            .object(id)
            .map(|fields| super::operand_bounds::empty(fields.len()))
            .map_err(|_| EngineError::ObjectOutOfBounds { object: id }),
        other => Err(EngineError::TypeMismatch {
            expected: "text, list, object, or null",
            found: other.type_name(),
        }),
    }
}

}
