# VB-120: command argument diagnostics

`be0b5c97b` already rejected bare `--json` and `--jsonl` and used raw
arguments for errors. `b140db320` stops alias checks at `--` and keeps
compile's artifact selection out of diagnostics. The remaining problem was
first-occurrence lookup. The original CLI printed `invalid argument: unknown
emit mode for graph: bad` and help for `graph --emit=bad --emit yaml`, and
`missing argument: --emit` and help for `graph --emit --emit=yaml`.

The scanner now takes the first recognized mode before `--`, including
explicit text. It peeks at split values so a missing value cannot consume
another flag. Validation still rejects the malformed command. Trace and
generic validation share the mode check. No encoding changed.

`tests/argument_emit.rs` checks exit 2, empty stdout and stderr through the
CLI, including decoded YAML and Postcard, aliases, trace, explicit text,
compile and the terminator. The supplied binary was reaped after the initial
probes. In a temporary focused process harness using the production parser,
dispatcher error arm and writers (not success handlers), three of six cases
failed on `bbd1ffb0` and all six passed with the fix. An integrated rebuild,
full crate tests, clippy and workspace gates were not run here.
