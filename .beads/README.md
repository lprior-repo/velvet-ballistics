# Issue tracking

Set `BEADS_DIR` to the absolute path of a separately provisioned Beads server workspace for this project. Use the matching `bd` client on `PATH`. The CLI and server must agree on the HTTPS `origin` for `priorlewis43/velvet-ballistics`. Keep connection settings, credentials and database state out of the source tree.

Run `moon run :remote-tracker` to check the configuration. Use `bd ready`, `bd show <id>` and `bd update <id> --claim` to select work. Confirm closed issues and their evidence on the remote before marking a phase complete.

Archived records containing `[REDACTED]` omit backend identifiers. For original command text, paths and byte-level evidence, use the files at revision `6924c3a5f`.
