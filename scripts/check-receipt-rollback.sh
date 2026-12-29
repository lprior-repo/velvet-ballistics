#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "$0")/receipt-model-gate.sh"
check_recovery_model ReceiptRollback \
    vb_storage/src/recovery/replay/summary/hydrate/receipts/rollback.rows 50 33 "$@" <<'CONTROLS'
KeepStale NoStale
TrustTimeout OnlyScheduled
KeepFailureOnVisit FailureOwned
KeepTimeoutOnVisit TimeoutOwned
CONTROLS
