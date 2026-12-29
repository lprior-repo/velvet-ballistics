# Source inside the isolated mutation gate after both helpers are defined.
kernel_mutant recovery_input_scope vb_runtime/src/recovery/input_binding/recovery_input_scope.rs \
    'matches!(budget, Some((true, true)))' 'matches!(budget, Some((true, _)))' 'admit unpinned policy'
kernel_mutant recovery_input_scope vb_runtime/src/recovery/input_binding/recovery_input_scope.rs \
    'if owner == run' 'if owner != run' 'return another run admission'
kernel_mutant recovery_input_scope vb_runtime/src/recovery/input_binding/recovery_input_scope.rs \
    'declarations.get(slot)' 'declarations.get(0)' 'use first declaration for every input'
caller_mutant vb_runtime/src/recovery/input_binding.rs \
    'matches!(input_digest, vb_storage::RunInputBinding::Digest(_))' 'true' admission_is_new_bound 'trust legacy input binding'
caller_mutant vb_runtime/src/recovery/input_binding.rs \
    '(event.run_id().get(), event)' '(run.get(), event)' current_admission_for_run 'substitute requested run for admission owner'
caller_mutant vb_runtime/src/recovery/input_binding.rs \
    'roots.push((*slot, *value, taint));' 'roots.push((*slot, *value, Taint::Clean));' roots_with_taints 'erase recovered secret taint'
