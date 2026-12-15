---
section: 34
title: "Workspace Cargo Contract"
parent: velvet-ballistics-MASTER.md
---

## 34. Workspace Cargo Contract


Public error and journal timestamps use `vb_core::UtcTimestamp`. The
`time` dependency uses `large-dates` to cover the legacy year range.
The Serde representation retains the existing UTC strings in JSON and
Postcard. This dependency does not grant workflows access to a wall clock.

```toml
[workspace]
members = [
    "crates/vb_core",
    "crates/vb_http",
    "crates/vb_yaml",
    "crates/vb_validate",
    "crates/vb_expr",
    "crates/vb_compile",
    "crates/vb_storage",
    "crates/vb_runtime",
    "crates/vb_ipc",
    "crates/velvet_ballistics",
    "crates/workspace_tests",
    "fuzz",
]
resolver = "2"
exclude = ["target/miri-tmp"]
[workspace.package]
edition = "2024"
license = "MIT OR Apache-2.0"
version = "0.1.0"

[workspace.dependencies]
arrayvec = "0.7"
blake3 = "1"
byteorder = "1.5"
bytes = { version = "1", features = ["serde"] }
crc32c = "0.6"
crc32fast = "1"
crossbeam-channel = "0.5"
crossbeam-queue = "0.3"
criterion = "0.8"
trybuild = "1"
fjall = { version = "=3.1.4", default-features = false, features = ["lz4"] }
indoc = "2"
indexmap = "2"
logos = "0.15"
libfuzzer-sys = "0.4"
mio = "1"
postcard = { version = "1", default-features = false, features = ["alloc"] }
proptest = "1"
rand = "0.9"
rtrb = "0.3"
rustix = { version = "1", features = ["fs"] }
saphyr = { version = "=0.0.6", default-features = false }
saphyr-parser = "=0.0.6"
serde = { version = "1", default-features = false, features = ["derive", "alloc"] }
serde-saphyr = { version = "=0.0.25", default-features = false, features = ["deserialize", "serialize"] }
serde_json = { version = "1", default-features = false, features = ["std", "alloc"] }
serde_yaml = "0.9"
thiserror = "2"
tempfile = "3"
time = { version = "0.3.47", features = ["large-dates"] }
toml = "0.9"

[workspace.lints.rust]
unsafe_code = "forbid"
unused_must_use = "deny"
unreachable_pub = "deny"
rust_2018_idioms = { level = "deny", priority = -1 }
unexpected_cfgs = { level = "warn", check-cfg = ['cfg(flux)', 'cfg(fuzzing)', 'cfg(kani)', 'cfg(loom)', 'cfg(verus)', 'cfg(verus_keep_ghost)', 'cfg(docsrs,test)'] }

[workspace.lints.clippy]
correctness = { level = "deny", priority = -1 }
suspicious = { level = "deny", priority = -1 }
perf = { level = "deny", priority = -1 }
complexity = { level = "deny", priority = -1 }
unwrap_used = "forbid"
expect_used = "forbid"
panic = "forbid"
panic_in_result_fn = "forbid"
todo = "forbid"
unimplemented = "forbid"
dbg_macro = "forbid"
indexing_slicing = "deny"
string_slice = "forbid"
get_unwrap = "deny"
arithmetic_side_effects = "deny"
as_conversions = "deny"
let_underscore_must_use = "deny"
await_holding_lock = "deny"
large_stack_arrays = "warn"
large_types_passed_by_value = "warn"
result_large_err = "warn"

[profile.release]
opt-level = 3
lto = "thin"
codegen-units = 1
strip = "symbols"

[profile.hardened]
inherits = "release"
debug = true
debug-assertions = true
overflow-checks = true
strip = "none"

[profile.bench]
inherits = "release"
debug = true
lto = "thin"
codegen-units = 1

[profile.fuzz]
inherits = "release"
debug = true
debug-assertions = true
overflow-checks = true
lto = "off"
opt-level = 2
codegen-units = 1
incremental = false
```

Removed workspace members and dependencies (`vb_codegen`, `vb_ui_model`, `vb_ui_makepad`, Makepad, generated workflow dependencies, and maxperf-only profile policy) must not be treated as current workspace acceptance requirements.

---
