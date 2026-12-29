kernel_mutant recovery_slot_provenance vb_storage/src/recovery/hydrate_support/provenance.rs \
    'Failed => SlotTaintResolution::FailClosed,' 'Failed => SlotTaintResolution::Use(vb_core::Taint::Clean),' 'failed read supplies clean provenance'
kernel_mutant recovery_slot_provenance vb_storage/src/recovery/hydrate_support/provenance.rs \
    '    if uninitialized {' '    if !uninitialized {' 'invert first legacy write protection'
caller_mutant vb_storage/src/recovery/hydrate_support.rs \
    'Err(_) => SlotTaintReadObservation::Failed' 'Err(_) => SlotTaintReadObservation::Uninitialized' observe_slot_taint_read 'read fault classified as empty'
caller_mutant vb_storage/src/recovery/hydrate_support.rs \
    'Err(RecoveryError::SlotTaintReadFailed { slot })' 'Ok(vb_core::Taint::Clean)' resolve_slot_taint_or_fail 'swallow typed read failure'
caller_mutant vb_storage/src/recovery/hydrate_support/apply/slot.rs \
    'return Ok(envelope.taint);' 'return Ok(vb_core::Taint::Clean);' resolve_slot_written_taint 'discard explicit provenance'
caller_mutant vb_storage/src/recovery/hydrate_support/apply/slot.rs \
    'Err(_) => return Err(RecoveryError::CorruptSlotTaint { slot }),' 'Err(_) => {}' resolve_slot_written_taint 'fall back on malformed metadata'
