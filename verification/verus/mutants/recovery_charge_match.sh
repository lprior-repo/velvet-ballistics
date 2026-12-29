# Source in the mutation driver's isolated checkout.
kernel_mutant recovery_charge_match vb_runtime/src/recovery/full/frame_counters/recovery_charge_match.rs \
    'limit == saved_limit' 'limit >= saved_limit' 'accept a smaller checkpoint limit'
kernel_mutant recovery_charge_match vb_runtime/src/recovery/full/frame_counters/recovery_charge_match.rs \
    'start < failed && failed <= join' 'start < failed && failed < join' 'retain lanes on failure at the join'
caller_mutant vb_runtime/src/recovery/full/frame_counters.rs \
    'frame.max_parallel_in_flight,' 'self.max_parallel_in_flight,' matches_checkpoint 'compare a limit to itself'
caller_mutant vb_runtime/src/recovery/full/frame_counters.rs \
    'handler.get(),' 'failed.get(),' is_abandoned_by 'use the failure as its own handler'
