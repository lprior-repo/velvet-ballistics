# Slice 5, group G: IPC and HTTP edge

Based on `origin/main` 814739136. No production bug found. No Kani ledger edits.

**21 of 26 decision rows have production-bound proof coverage.** PO-VERUS-230 through 242 use the actual kernels and pin the Rust adapters. The proofs concern decisions, not allocation, sockets, the runtime, or the correctness of the libraries doing deserialization.

| Rows | Property and sampled faults rejected |
|---|---|
| `CommandFlags::validate`, `validate_frame_bounds`, `IpcFrame::new` | First bad flags stop the prefix, reserved bits take precedence, one exact payload cut fits an admitted header. Ignored masks/lengths and accepted trailing data failed. |
| `handle_answer_ask`, `handle_complete_action`, `handle_fail_action`, `submit_input_error` | Each decoded payload fits its own cap. Exact-fit refusal and zeroed lengths failed. |
| `decode_submit`, `submit_resolved_workflow`, `answer_target_from_ticket` | Disjoint envelopes, typed admission, disjoint step/slot ranges. Crossed kinds and shifted slot base failed. |
| `poll_turn`, `effective_poll_timeout`, `accept_outcome` | Immediate work wins, retries and idle bounds cannot extend a wait. Reversed minimum and lost readiness failed. Existing listener proof and pin refused a broken-listener classification for WouldBlock. The sheet's client-error description belongs to `apply_client_result`, not `accept_outcome`. |
| `DecodeLimits::new`, `HttpLimits::new`, `observe_workflow_count`, `copy_field` | Positive caps, inclusive deadline, irreversible expiry, aggregate header bound implies individual bounds. Wrong depth cap, zero limits, deadline equality and ignored field size failed. |
| `PinnedResolver::resolve`, `check_encoding`, `project_workflow_count`, `WorkflowCount::try_from` | No origin drift, every coding identity, only JSON 200, unchanged nonnegative result. Scheme bypass, wrong final byte, redirect acceptance and dropped zero failed. |

**Five adapters, not counted as proved.** `handle_readable` and `dispatch_command_with_resolver` route typed results/commands. `resolve_submission` also checks digest identity. Pins and real tests rejected premature close, dropped resolver and reversed digest equality. `handle_shutdown` and `flush_stream` map runtime/I/O results. Dispatch replay and the broken-pipe test rejected Healthy on shutdown and swallowed flush failure. No standalone Verus proof for those five, including resolver error mapping.

**All 17 byte rows exercised.** HTTP properties and conformance checks caught broken digest framing, peer/profile separation, fingerprint endianness, remaining time, read probe, conflicting lengths, body cap, Unicode escape and duplicate count. IPC properties caught wrong command correlation, response tail, off-by-one length, submit tail, magic, payload split and header flags. Submit mapping property uses a zero-input workflow, not every slot constraint. `http_workflow_count` and `ipc_frame_fuzz` each ran 1,000 native libFuzzer smoke iterations (not coverage-instrumented). Seeded mutants crashed the count round trip and both IPC trailing-data oracles.

**Other rows.** The dependent `segment`, `json_media` and `complete_refusal_is_ownership` checks caught dot-dot acceptance, duplicate media and wrong preflight ownership. `RepositoryRef::new` and `validate_frame_magic` are public APIs exercised by workflow/frame tests. `partial`, `no_reply`, `healthy_once` support `fragmented_prefix`/`schedule` in deadline DST. `payload_len` is used by `handle_fail_action`. The 19 `nothing` rows are not proof claims.

**Gates.** Verus 0.2026.12.13.c2ee748: full production binding passed (86 proofs, 72 caller sets). All 14 added kernel and 23 caller mutants were rejected in focused runs, as were nine Flux mutants. Drift, workspace formatting, both crate suites with all features (763 passed, 0 failed) and product-library clippy with `-D warnings` passed. Full Flux fails its zero-trust requirement (37 trusted on both base and G, 54 versus 68 checked). All-target clippy fails on existing test code (30 HTTP and 17 IPC diagnostics). Not run: workspace-wide tests, runtime-model gate, full unrelated mutation suite. No push or PR.
