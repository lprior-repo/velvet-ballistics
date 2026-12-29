# Source after kernel_mutant and caller_mutant have been defined.
kernel_mutant recovery_selected_route vb_storage/src/recovery/replay/owned_for_each/supported_route/selected_route.rs \
    'matches!(eligibility, Some(false))' 'matches!(eligibility, Some(true))' 'select the control plan instead of the scalar plan'
kernel_mutant recovery_selected_route vb_storage/src/recovery/replay/owned_for_each/supported_route/selected_route.rs \
    '    attempt > 1' '    attempt >= 1' 'accept a first attempt as a retry'
kernel_mutant recovery_selected_route vb_storage/src/recovery/replay/owned_for_each/supported_route/selected_route.rs \
    'action && matches!(delay, Some(0))' 'action && matches!(delay, Some(1))' 'select a delayed retry'
kernel_mutant recovery_selected_route vb_storage/src/recovery/replay/owned_for_each/supported_route/selected_route.rs \
    'Root::Symbol(resolved) => !resolved' 'Root::Symbol(resolved) => resolved' 'discard an unresolved retained symbol'
kernel_mutant recovery_selected_route vb_storage/src/recovery/replay/owned_for_each/supported_route/selected_route.rs \
    'Root::Stored | Root::Unknown => true' 'Root::Stored | Root::Unknown => false' 'omit a stored or unknown root'
caller_mutant vb_storage/src/recovery/replay/owned_for_each/supported_route.rs \
    'selected_route::retry(ticket.attempt)' 'selected_route::retry(ticket.run_attempt)' has_selected_immediate_retry 'confuse action and run attempts'
caller_mutant vb_storage/src/recovery/replay/owned_for_each/supported_route.rs \
    'metadata.symbol(*symbol)' 'metadata.symbol(vb_core::SymbolId::new(0))' retained_roots_need_checkpoint 'resolve every retained symbol as zero'
