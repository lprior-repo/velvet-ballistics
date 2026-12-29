# Run with the mutation helpers against an isolated checkout.
kernel_mutant recovery_arena_use vb_runtime/src/recovery/full/arena/handle_bounds.rs \
    '    !matches!(value, Value::Inline | Value::Symbol)' '    !matches!(value, Value::Inline)' \
    'require an arena for a symbol'
kernel_mutant recovery_arena_use vb_runtime/src/recovery/full/arena/handle_bounds.rs \
    'Value::Blob(Some(i)) => i < blobs,' 'Value::Blob(Some(i)) => i <= blobs,' \
    'accept one-past-end blob ID'
caller_mutant vb_runtime/src/recovery/full/arena.rs \
    '        store.object_count(),' '        store.list_count(),' arena_handle_resolves \
    'validate an object against the list arena'
caller_mutant vb_runtime/src/recovery/full/arena.rs \
    'SlotValue::Blob(id) => Value::Blob(usize::try_from(id.get()).ok()),' 'SlotValue::Blob(_) => Value::Inline,' projected \
    'drop blob references before the recovery check'
