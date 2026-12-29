kernel_mutant recovery_owned_candidate vb_runtime/src/runtime/recovery_seed/owned/recovery_owned_candidate.rs \
    'action && matches!(delay, Some(0))' 'action && matches!(delay, Some(1))' 'replace immediate retry with delayed retry'
kernel_mutant recovery_owned_candidate vb_runtime/src/runtime/recovery_seed/owned/recovery_owned_candidate.rs \
    '    controls || inputs || retry' '    controls || retry' 'drop owned input eligibility'
caller_mutant vb_runtime/src/runtime/recovery_seed/owned.rs \
    'node.retry.map(|policy| policy.delay_ms)' 'node.retry.map(|_| 0)' is_owned_replay_candidate 'discard actual retry delay'
caller_mutant vb_runtime/src/runtime/recovery_seed/owned.rs \
    'matches!(node.kind, vb_core::CompiledNodeKind::Do { .. })' 'true' is_owned_replay_candidate 'ignore action kind'
