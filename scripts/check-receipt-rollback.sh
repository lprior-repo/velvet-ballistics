#!/usr/bin/env bash
# Replay fixture and negative controls for the summary receipt reader.
set -euo pipefail
cd "$(dirname "$0")/.."
fixture=crates/vb_storage/src/recovery/replay/summary/hydrate/receipts/rollback.rows
mkdir -p target
work=$(mktemp -d "$PWD/target/receipt-rollback.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
cp specs/tla/ReceiptRollback.{cfg,tla} "$work/"
run() { (cd "$work" && tlc -workers 1 -cleanup -config "$1.cfg" ReceiptRollback) >"$work/$1.log" 2>&1; }
run ReceiptRollback || { cat "$work/ReceiptRollback.log"; exit 1; }
grep -q 'Model checking completed. No error has been found.' "$work/ReceiptRollback.log"
sed -n 's/^"VBROW:\(.*\)"$/\1/p' "$work/ReceiptRollback.log" | LC_ALL=C sort -u >"$work/rows"
diff -u "$fixture" "$work/rows"
mutant() {
    sed "s/$1 = FALSE/$1 = TRUE/" "$work/ReceiptRollback.cfg" >"$work/$1.cfg"
    if run "$1" || ! grep -Fq "Invariant $2 is violated" "$work/$1.log"; then
        cat "$work/$1.log"; exit 1
    fi
    echo "Rejected $1: $2"
}
mutant KeepStale NoStale
mutant TrustTimeout OnlyScheduled
mutant KeepFailureOnVisit FailureOwned
mutant KeepTimeoutOnVisit TimeoutOwned
