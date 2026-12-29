#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "$0")/receipt-model-gate.sh"
check_recovery_model ScalarBarriers \
    vb_storage/src/recovery/complete_scalar/driver/events/scalar.rows 35 27 "$@" <<'CONTROLS'
Reopen PrefixStaysClosed
AllowGap NoHole
MixRuns OneRun
Wrap NoWrap
CONTROLS
