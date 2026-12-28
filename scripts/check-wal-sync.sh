#!/usr/bin/env bash
# Optional Linux check. Observe the WAL sync request, not hardware persistence.
set -euo pipefail
if [[ $(uname -s) != Linux ]] || ! command -v strace >/dev/null; then
    echo "This check requires Linux and strace with -yy support." >&2
    exit 1
fi
cd "$(dirname "$0")/.."
work=$(mktemp -d "${TMPDIR:-/tmp}/vb-wal-sync.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT

rustc --edition 2024 -Dwarnings --test scripts/dst-wal.rs -o "$work/dst-wal-tests"
"$work/dst-wal-tests" --quiet
rustc --edition 2024 -Dwarnings scripts/dst-wal.rs -o "$work/dst-wal"

# Cargo selects the exact library test executable. Capture its path instead of
# running it. The --list fallback cannot execute any tests if the target differs.
cat >"$work/capture" <<'CAPTURE'
#!/usr/bin/env bash
set -euo pipefail
printf '%s\0' "$1" >>"${0%/*}/executables"
CAPTURE
chmod +x "$work/capture"
host=$(rustc -vV | sed -n 's/^host: //p')
runner="CARGO_TARGET_${host^^}_RUNNER"
touch "$work/executables"
env "${runner//-/_}=$work/capture" cargo test --locked -p vb_storage --lib -- --list
mapfile -d '' -t paths <"$work/executables"
if [[ ${#paths[@]} != 1 || ! -x ${paths[0]} ]]; then
    echo "Expected one vb_storage test executable" >&2
    exit 1
fi
binary=$(realpath -- "${paths[0]}")

# Both calls of crates/vb_storage/src/disk.rs: a synced commit, and a sync of its own.
for call in commit alone; do
    mkdir "$work/$call"
    cd "$work/$call"
    touch .vb-crash-child
    status=0
    if [[ $call == alone ]]; then export VB_CRASH_SYNC_ALONE=1; fi
    VB_CRASH_GROUP=1 VB_CRASH_PHASE=89 strace -f -yy -s 1 \
        -e trace=fsync,fdatasync,write,writev -o trace "$binary" \
        --exact queue::writer::crash_dst::child_flush --ignored --nocapture || status=$?
    if [[ $status != 89 ]]; then
        echo "WAL fixture exited with status $status, expected buffered cut 89" >&2
        exit 1
    fi
    ../dst-wal
done
