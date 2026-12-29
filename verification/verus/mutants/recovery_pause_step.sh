# Run in the mutation driver's isolated copy with kernel_mutant and caller_mutant.
kernel_mutant recovery_pause_step vb_runtime/src/recovery/full/boundary/pause_step.rs \
    '=> a == b,' '=> a <= b,' 'accept a stale pause step'
kernel_mutant recovery_pause_step vb_runtime/src/recovery/full/boundary/pause_step.rs \
    '(Some(Pause::WaitingTimer(a)), Pause::WaitingTimer(b))' \
    '(Some(Pause::WaitingTimer(a)), Pause::TimedAsk(b))' 'confuse timer with timed ask'
caller_mutant vb_runtime/src/recovery/full/boundary.rs \
    'Some(Pause::OpenWaitEvent(wait.step().get()))' 'Some(Pause::OpenAsk(wait.step().get()))' \
    pause 'project a wait event as an open ask'
caller_mutant vb_runtime/src/recovery/full/boundary.rs \
    'self.pause(), Pause::TimedAsk(step.get())' 'self.pause(), Pause::WaitingTimer(step.get())' \
    is_timed_ask_step 'query a waiting timer instead of a timed ask'
