# Run with the shared mutation helpers in their isolated workspace.
kernel_mutant recovery_owned_eligibility vb_storage/src/recovery/replay/owned_for_each/owned_eligibility.rs \
    '    if !valid {' '    if !valid && !seen {' 'accept an invalid route after a control'
kernel_mutant recovery_owned_eligibility vb_storage/src/recovery/replay/owned_for_each/owned_eligibility.rs \
    '    symbol || list || object || blob' '    symbol || list || object' 'drop the retained blob requirement'
kernel_mutant recovery_owned_eligibility vb_storage/src/recovery/replay/owned_for_each/owned_eligibility.rs \
    '    routed || mandatory' '    routed && mandatory' 'require both replay routes'
caller_mutant vb_storage/src/recovery/replay/owned_for_each.rs \
    'owned_eligibility::advance(saw_control, valid_route, kind)' 'owned_eligibility::advance(saw_control, true, kind)' eligibility 'ignore route validity'
caller_mutant vb_storage/src/recovery/replay/owned_for_each.rs \
    'matches!(value, SlotValue::Blob(_))' 'matches!(value, SlotValue::Null)' retained_handles_require_store 'mistake null for a retained blob'
caller_mutant vb_storage/src/recovery/replay/owned_for_each.rs \
    'owned_eligibility::selected(routed, mandatory)' 'owned_eligibility::selected(routed, !mandatory)' can_replay_owned_trace 'invert mandatory replay'
