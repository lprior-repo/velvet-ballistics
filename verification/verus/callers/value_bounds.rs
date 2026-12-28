const CALLS: [&str; 5] = ["value_bounds::within", "value_bounds::paired", "value_bounds::exists", "value_bounds::budget", "value_bounds::valid_cell"];

#[path = "crates/vb_core/src/value_store/lists.rs"]
mod lists_pins {
pub(crate) fn validate_list_len(len: usize) -> CoreResult<()> {
    if !value_bounds::within(len, MAX_LIST_ITEMS_PER_VALUE) {
        Err(CoreError::ResourceLimitExceeded {
            resource: "list_items",
        })
    } else {
        Ok(())
    }
}

}

#[path = "crates/vb_core/src/value_store/objects.rs"]
mod objects_pins {
pub(crate) fn validate_object_len(len: usize) -> CoreResult<()> {
    if !value_bounds::within(len, MAX_OBJECT_FIELDS_PER_VALUE) {
        Err(CoreError::ResourceLimitExceeded {
            resource: "object_fields",
        })
    } else {
        Ok(())
    }
}

}

#[path = "crates/vb_core/src/value_store/blobs.rs"]
mod blobs_pins {
pub(crate) fn validate_blob_len(len: usize) -> CoreResult<()> {
    if !value_bounds::within(len, MAX_BLOB_BYTES_PER_VALUE) {
        Err(CoreError::ResourceLimitExceeded {
            resource: "blob_bytes",
        })
    } else {
        Ok(())
    }
}

}

#[path = "crates/vb_core/src/value_store/symbols.rs"]
mod symbols_pins {
pub(crate) fn validate_symbol_len(len: usize) -> CoreResult<()> {
    if !value_bounds::within(len, MAX_SYMBOL_BYTES_PER_VALUE) {
        Err(CoreError::ResourceLimitExceeded {
            resource: "symbol_bytes",
        })
    } else {
        Ok(())
    }
}

}

#[path = "crates/vb_core/src/value_store/checkpoint.rs"]
mod checkpoint_pins {
pub(crate) fn validate_checkpoint(checkpoint: &ValueStoreCheckpointV1) -> CoreResult<()> {
    if !value_bounds::paired(checkpoint.lists.len(), checkpoint.list_taints.len()) {
        return Err(invalid_checkpoint("list_taint_count_mismatch"));
    }
    for (list, taints) in checkpoint.lists.iter().zip(&checkpoint.list_taints) {
        super::validate_list_len(list.len())?;
        if !value_bounds::paired(list.len(), taints.len()) {
            return Err(invalid_checkpoint("list_taint_length_mismatch"));
        }
        for value in list.iter() {
            validate_value_reference(*value, checkpoint)?;
        }
    }
    for symbol in &checkpoint.symbols {
        super::validate_symbol_len(symbol.len())?;
    }
    for object in &checkpoint.objects {
        super::validate_object_len(object.len())?;
        for field in object.iter() {
            validate_symbol_reference(field.key, checkpoint)?;
            validate_value_reference(field.value, checkpoint)?;
        }
    }
    for blob in &checkpoint.blobs {
        super::validate_blob_len(blob.len())?;
    }
    if checkpoint.max_arena_entries > 0 && arena_count(checkpoint)? > checkpoint.max_arena_entries {
        return Err(CoreError::BudgetExceeded {
            budget: "max_slots",
            limit: checkpoint.max_arena_entries,
        });
    }
    Ok(())
}

pub(crate) fn validate_value_reference(
    value: SlotValue,
    checkpoint: &ValueStoreCheckpointV1,
) -> CoreResult<()> {
    match value {
        SlotValue::Symbol(id) => validate_symbol_reference(id, checkpoint),
        SlotValue::List(id) => validate_list_reference(id, checkpoint),
        SlotValue::Object(id) => validate_object_reference(id, checkpoint),
        SlotValue::Blob(id) => validate_blob_reference(id, checkpoint),
        SlotValue::Null | SlotValue::Bool(_) | SlotValue::I64(_) | SlotValue::F64(_) => Ok(()),
    }
}

fn validate_symbol_reference(id: SymbolId, checkpoint: &ValueStoreCheckpointV1) -> CoreResult<()> {
    let index =
        usize::try_from(id.get()).map_err(|_| CoreError::SymbolOutOfBounds { symbol: id })?;
    value_bounds::exists(index, checkpoint.symbols.len())
        .then_some(())
        .ok_or(CoreError::SymbolOutOfBounds { symbol: id })
}

fn validate_list_reference(id: ListId, checkpoint: &ValueStoreCheckpointV1) -> CoreResult<()> {
    let index = usize::try_from(id.get()).map_err(|_| CoreError::ListOutOfBounds { list: id })?;
    value_bounds::exists(index, checkpoint.lists.len())
        .then_some(())
        .ok_or(CoreError::ListOutOfBounds { list: id })
}

fn validate_object_reference(id: ObjectId, checkpoint: &ValueStoreCheckpointV1) -> CoreResult<()> {
    let index =
        usize::try_from(id.get()).map_err(|_| CoreError::ObjectOutOfBounds { object: id })?;
    value_bounds::exists(index, checkpoint.objects.len())
        .then_some(())
        .ok_or(CoreError::ObjectOutOfBounds { object: id })
}

fn validate_blob_reference(id: BlobId, checkpoint: &ValueStoreCheckpointV1) -> CoreResult<()> {
    let index = usize::try_from(id.get()).map_err(|_| CoreError::BlobOutOfBounds { blob: id })?;
    value_bounds::exists(index, checkpoint.blobs.len())
        .then_some(())
        .ok_or(CoreError::BlobOutOfBounds { blob: id })
}

}

#[path = "crates/vb_core/src/value_store/list_ops.rs"]
mod list_ops_pins {
impl ValueStore {
    pub fn list_items_with_taint(
        &self,
        id: ListId,
    ) -> CoreResult<impl ExactSizeIterator<Item = (SlotValue, Taint)> + '_> {
        let values = self.list(id)?;
        let taints =
            self.list_taints
                .get(list_index(id)?)
                .ok_or(CoreError::InternalInvariantViolation {
                    reason: "list taints missing".into(),
                })?;
        if !value_bounds::paired(values.len(), taints.len()) {
            return Err(CoreError::InternalInvariantViolation {
                reason: "list values and taints length mismatch".into(),
            });
        }
        Ok(values.iter().copied().zip(taints.iter().copied()))
    }

}
}

#[path = "crates/vb_core/src/frame/checkpoint.rs"]
mod checkpoint_pins {
impl RunFrame {
    pub fn from_checkpoint_v1(
        checkpoint: RunFrameCheckpointV1,
    ) -> Result<Self, RunFrameCheckpointV1Error> {
        let step_count = u16::try_from(checkpoint.states.len())
            .map_err(|_| RunFrameCheckpointV1Error::StepCountOverflow)?;
        let slot_count = u16::try_from(checkpoint.slots.len())
            .map_err(|_| RunFrameCheckpointV1Error::SlotCountOverflow)?;
        if step_count == 0 {
            return Err(RunFrameCheckpointV1Error::EmptySteps);
        }
        if !value_bounds::paired(checkpoint.slots.len(), checkpoint.taint.len()) {
            return Err(RunFrameCheckpointV1Error::SlotTaintLengthMismatch);
        }
        if checkpoint
            .slots
            .iter()
            .zip(&checkpoint.taint)
            .any(|(value, taint)| {
                !value_bounds::valid_cell(value.is_some(), *taint == Taint::Clean)
            })
        {
            return Err(RunFrameCheckpointV1Error::TaintWithoutValue);
        }
        if !value_bounds::within(
            usize::from(checkpoint.parallel_in_flight),
            usize::from(checkpoint.max_parallel_in_flight),
        ) {
            return Err(RunFrameCheckpointV1Error::ParallelCountOutOfBounds);
        }

        if !value_bounds::exists(checkpoint.pc.as_usize(), usize::from(step_count)) {
            return Err(RunFrameCheckpointV1Error::InvalidFrame);
        }
        Ok(Self {
            run_id: checkpoint.run_id,
            pc: checkpoint.pc,
            executed: checkpoint.executed,
            step_count,
            slot_count,
            max_parallel_in_flight: checkpoint.max_parallel_in_flight,
            parallel_in_flight: checkpoint.parallel_in_flight,
            states: checkpoint.states.into_iter().map(StepState::from).collect(),
            cells: checkpoint
                .slots
                .into_iter()
                .zip(checkpoint.taint)
                .map(|(value, taint)| match value {
                    Some(value) => crate::value::SlotCell::value(value, taint),
                    None => crate::value::SlotCell::empty(),
                })
                .collect(),
        })
    }

}
}

#[path = "crates/vb_core/src/value_store/transport/budget.rs"]
mod budget_pins {
impl CheckpointTransportBudget {
    pub fn new(
        allocation_limit: usize,
        work_limit: usize,
    ) -> Result<Self, CheckpointTransportError> {
        if !value_bounds::budget(allocation_limit, MAX_OPERATION_BYTES)
            || !value_bounds::budget(work_limit, MAX_OPERATION_WORK)
        {
            return Err(CheckpointTransportError::InvalidLimit);
        }
        Ok(Self {
            allocation_limit,
            work_limit,
            usage: TransportUsage::default(),
        })
    }

}
}

#[path = "crates/vb_core/src/value_store/transport/cursor.rs"]
mod cursor_pins {
impl CheckpointWireCursor<'a> {
    pub fn length(&mut self, limit: usize, field: &'static str) -> Result<usize, Error> {
        let count = usize::try_from(self.unsigned(64)?).map_err(|_| Error::Overflow)?;
        if !value_bounds::within(count, limit) {
            return Err(Error::Bound(field));
        }
        Ok(count)
    }

    pub fn matching(&mut self, bytes: &[u8]) -> Result<(), Error> {
        if self.take(bytes.len())? != bytes {
            return Err(Error::Malformed("authority_bytes"));
        }
        Ok(())
    }

}
}
