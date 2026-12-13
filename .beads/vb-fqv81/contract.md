# Contract: [REDACTED] Metadata Port Separation

## Objective
Remove `[REDACTED]_server_port` from the [REDACTED] metadata file. Port is tracked exclusively in bead `.beads/[REDACTED]-server.port`.

## Actual Metadata (before)
```json
{
  "database": "[REDACTED]",
  "backend": "[REDACTED]",
  "[REDACTED]_mode": "server",
  "[REDACTED]_server_host": "127.0.0.1",
  "[REDACTED]_server_port": 44101,
  "[REDACTED]_database": "velvet-ballistics",
  "project_id": "3265bb22-ec7c-4f87-b1a5-6001b941b612"
}
```

## Actual Metadata (after)
```json
{
  "database": "[REDACTED]",
  "backend": "[REDACTED]",
  "[REDACTED]_mode": "server",
  "[REDACTED]_server_host": "127.0.0.1",
  "[REDACTED]_database": "velvet-ballistics",
  "project_id": "3265bb22-ec7c-4f87-b1a5-6001b941b612"
}
```

## Bead Evidence
- `.beads/[REDACTED]-server.port` contains `44101` (unchanged)
- Active healthy bd-managed server at `127.0.0.1:44101`
- Worktree bd routing: main

## Constraints
- No server restart
- No server delete
- No database rename
- No remotes changes
- Scope: metadata file + bead evidence/tests only

## Workflow
1. Rust contract
2. Implementation
3. Tests
4. Code review
5. Test review
