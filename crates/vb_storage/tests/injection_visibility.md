# Default release API of `vb_storage`

Run with `rustdoc --test` against the default library, not the dev-dependency
build with `test-util`. Each corruption helper must independently be absent.

```rust
let _ = |path: &std::path::Path| vb_storage::FjallJournal::open(path, None);
```

```compile_fail,E0599
let _ = vb_storage::FjallJournal::inject_raw_event;
```

```compile_fail,E0599
let _ = vb_storage::FjallJournal::inject_seq_gap;
```

```compile_fail,E0599
let _ = vb_storage::FjallJournal::inject_damaged_run_inputs;
```
