#!/usr/bin/env bash
# No arguments: reuse a warm target/debug/deps. --cargo: build the current
# graph once and use only the artifacts reported by that invocation.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
case $# in
    0) dep=$(realpath -e "${CARGO_TARGET_DIR:-$root/target}/debug/deps") || {
           echo 'No warm debug target. Run verification/checkpoint-legacy/run.sh --cargo.' >&2; exit 1;
       }; fresh=$dep ;;
    1) [[ $1 == --cargo ]] || { echo 'expected --cargo' >&2; exit 2; } ;;
    2) dep=$(realpath -e "$1"); fresh=$(realpath -e "$2") ;;
    *) echo 'usage: run.sh [--cargo | DEPS WRITER_RLIBS]' >&2; exit 2 ;;
esac
cd "$root"
export TMPDIR=${JCODE_SCRATCH_DIR:-${TMPDIR:-/tmp}}
d=$(mktemp -d "$TMPDIR/legacy-check.XXXXXXXX")
trap 'rm -rf -- "$d"' EXIT
# Parent of 7710657a2, which introduced run_checkpoint. Do not use a checkout,
# replacement object, shallow HEAD fallback, or a reader from the current build.
old=b69c7ec1f3ac0f9ffc1f0a21dce592fb91312006
export GIT_NO_REPLACE_OBJECTS=1
git cat-file -e "$old^{commit}" || { echo "need historical git commit $old" >&2; exit 1; }
git archive "$old" crates/{vb_core,vb_validate,vb_storage,vb_runtime}/src | tar -x -C "$d"
if grep -q KEYSPACE_RUN_CHECKPOINT "$d/crates/vb_storage/src/constants.rs"; then
    echo 'checkpoint-aware reader source refused' >&2; exit 1
fi
if [[ $# == 1 ]]; then
    mkdir "$d/selected"
    dep=$(cargo build --locked --lib -p vb_runtime --message-format=json-render-diagnostics |
        python3 verification/checkpoint-legacy/artifacts.py "$d/selected")
    direct=$d/selected
    fresh=$direct
else
    direct=$dep
fi
shopt -s nullglob
external() {
    local dir=$1 name=$2
    local libs=("$dir/lib$name-"*.rlib)
    if [[ -f $dir/lib$name.rlib ]]; then libs+=("$dir/lib$name.rlib"); fi
    [[ ${#libs[@]} == 1 && -f ${libs[0]} ]] || {
        echo "need one $name rlib in $dir (use --cargo for a mixed target)" >&2; exit 1;
    }
    args+=(--extern "$name=${libs[0]}")
}
common=(--edition 2024 -Ccodegen-units=2 -L dependency="$dep")
# Resolve all inputs before starting any compiler, even for a missing writer.
args=("${common[@]}" -L dependency="$fresh")
for name in fjall postcard tempfile; do external "$direct" "$name"; done
for name in vb_core vb_storage vb_runtime; do external "$fresh" "$name"; done
writer=("${args[@]}")
args=("${common[@]}" -L dependency="$d")
for name in bytes time indexmap serde thiserror arrayvec blake3 crc32c fjall postcard rustix tempfile crossbeam_queue rtrb rand; do
    external "$direct" "$name"
done
for name in vb_core vb_validate vb_storage vb_runtime; do
    CARGO_MANIFEST_DIR="$d/crates/$name" CARGO_PKG_VERSION=0.1.0 \
        rustc "${args[@]}" --crate-name "$name" --crate-type rlib "$d/crates/$name/src/lib.rs" -o "$d/lib$name.rlib"
    args+=(--extern "$name=$d/lib$name.rlib")
done
rustc "${args[@]}" verification/checkpoint-legacy/reader.rs -o "$d/reader"
rustc "${writer[@]}" --test verification/checkpoint-legacy/writer.rs -o "$d/writer"
selector=pre_checkpoint_reader_recovers_strict_journal_before_and_after_terminal_pruning
"$d/writer" --list --format terse | grep -Fx "$selector: test"
LEGACY_READER="$d/reader" "$d/writer" --exact "$selector" --nocapture
