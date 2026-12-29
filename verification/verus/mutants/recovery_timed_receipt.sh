# Source after the kernel and caller helpers in the mutation gate's isolated copy.
receipt_path=vb_storage/src/recovery/replay/summary/hydrate/receipts/evidence
kernel_mutant recovery_timed_receipt "$receipt_path/refusal.rs" \
    'rows.1.checked_add(1)' 'rows.1.checked_add(2)' 'accept a gap before answer success'
kernel_mutant recovery_timed_receipt "$receipt_path/refusal.rs" \
    'Suspension::Event(has_deadline) => !ask && has_deadline' 'Suspension::Event(_) => !ask' 'time out an untimed event'
caller_mutant "$receipt_path.rs" '        output.get(),' '        answer.get(),' answer_receipt 'ignore success output mismatch'
caller_mutant "$receipt_path.rs" 'Suspension::Event(matches!(timeout_slot, Deadline::Slot(_)))' 'Suspension::Event(true)' suspension 'invent a wait deadline'
caller_mutant "$receipt_path.rs" 'refusal::timed(suspension(plan, step), true)' 'refusal::timed(suspension(plan, step), false)' is_timed_ask 'accept wait resolution as an ask timeout'
caller_mutant "$receipt_path.rs" 'refusal::timed(suspension(plan, step), false)' 'refusal::timed(suspension(plan, step), true)' is_timed_wait 'accept ask timeout as wait resolution'
