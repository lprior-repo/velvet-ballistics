# Source in the mutation gate after both helpers are defined.
kernel_mutant recovery_scalar_need vb_storage/src/recovery/complete_scalar/scalar_need.rs \
    '    !terminated && evidence' '    terminated && evidence' 'invert wait terminal exclusion'
kernel_mutant recovery_scalar_need vb_storage/src/recovery/complete_scalar/scalar_need.rs \
    '    !waits || success_cut || receipt' '    !waits || receipt' 'lose pre-wait success cut'
kernel_mutant recovery_scalar_need vb_storage/src/recovery/complete_scalar/scalar_need.rs \
    'if timed || !required {' 'if !required {' 'force replay despite timed ask'
kernel_mutant recovery_scalar_need vb_storage/src/recovery/complete_scalar/scalar_need.rs \
    '    } else if first {' '    } else if !first {' 'permit unproven attempt'
caller_mutant vb_storage/src/recovery/complete_scalar.rs \
    'scalar_need::wait_permits(waits, success_cut, receipt)' 'scalar_need::wait_permits(waits, true, receipt)' replay_need 'invent success cut'
caller_mutant vb_storage/src/recovery/complete_scalar.rs \
    'Some(K::WaitUntil { .. })' 'Some(K::Nop)' has_replayable_wait 'treat nop as a started wait'
