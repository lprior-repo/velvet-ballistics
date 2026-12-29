kernel_mutant recovery_summary_taint vb_storage/src/recovery/replay/summary/hydrate/taint/metadata.rs \
    'Extra::Corrupt => None,' 'Extra::Corrupt => Some((fallback, false)),' 'accept corrupt metadata'
kernel_mutant recovery_summary_taint vb_storage/src/recovery/replay/summary/hydrate/taint/metadata.rs \
    '    prior || unsupported' '    prior && unsupported' 'forget a previous unsupported write'
caller_mutant vb_storage/src/recovery/replay/summary/hydrate/taint.rs \
    'metadata::Extra::Envelope(envelope.taint)' 'metadata::Extra::Envelope(Taint::Clean)' recovered_slot_taint 'discard recorded taint'
caller_mutant vb_storage/src/recovery/replay/summary/hydrate/taint.rs \
    'metadata::after_write(accumulator.event_slot_taint_unsupported, unsupported)' 'metadata::after_write(false, unsupported)' record_slot_write 'drop prior unsupported state'
