# Source inside the isolated mutation gate after both helpers are defined.
kernel_mutant recovery_scalar_ending vb_storage/src/recovery/complete_scalar/driver/scalar_ending.rs \
    '    budgeted && !seen' '    budgeted && seen' 'accept a missing budget origin'
kernel_mutant recovery_scalar_ending vb_storage/src/recovery/complete_scalar/driver/scalar_ending.rs \
    '    if active && !pending {' '    if active && pending {' 'reject a valid suspended boundary'
caller_mutant vb_storage/src/recovery/complete_scalar/driver.rs \
    'active && self.pending_boundary(),' 'active,' validate_final_state 'accept an incomplete step as pending'
