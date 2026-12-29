kernel_mutant recovery_suspension_range vb_runtime/src/recovery/full/suspended/recovery_suspension_range.rs \
    'first <= seq &&' 'first < seq &&' 'exclude first sequence'
kernel_mutant recovery_suspension_range vb_runtime/src/recovery/full/suspended/recovery_suspension_range.rs \
    '&& !scheduled && started' '&& started' 'reopen scheduled event'
kernel_mutant recovery_suspension_range vb_runtime/src/recovery/full/suspended/recovery_suspension_range.rs \
    'pc == step &&' 'pc != step &&' 'accept another timer step'
caller_mutant vb_runtime/src/recovery/full/suspended.rs \
    'seed.summary.last_seq.get(),' 'u64::MAX,' seq_in_seed_range 'ignore upper sequence limit'
caller_mutant vb_runtime/src/recovery/full/suspended.rs \
    'rows.has_started(step),' 'true,' recoverable_open_wait_event_boundary 'invent start evidence'
caller_mutant vb_runtime/src/recovery/full/suspended.rs \
    'node.routing.next.step().is_some(),' 'true,' recoverable_waiting_timer 'invent timer successor'
