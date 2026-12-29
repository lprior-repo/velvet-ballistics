#!/usr/bin/env bash
# Usage: run.sh <warm Cargo deps directory> <current writer rlib directory>
# Requires the historical git object, rustc matching those rlibs, and cp.
# The writer directory may contain either libvb_*.rlib or Cargo-hashed names.
set -euo pipefail
[[ $# == 2 ]] || { echo 'usage: run.sh DEPS WRITER_RLIBS' >&2; exit 2; }
dep=$(realpath "$1")
fresh=$(realpath "$2")
cd "$(dirname "$0")/../.."
export TMPDIR=${JCODE_SCRATCH_DIR:-${TMPDIR:-/tmp}}
d=$(mktemp -d "$TMPDIR/legacy-check.XXXXXXXX")
trap 'rm -rf -- "$d"' EXIT
# Parent of 7710657a2, which introduced run_checkpoint. No checkout or patches.
old=b69c7ec1f3ac0f9ffc1f0a21dce592fb91312006
git archive "$old" crates/{vb_core,vb_validate,vb_storage,vb_runtime}/src | tar -x -C "$d"
shopt -s nullglob
external() {
    local dir=$1 name=$2
    local libs=("$dir/lib$name-"*.rlib)
    if [[ -f $dir/lib$name.rlib ]]; then libs=("$dir/lib$name.rlib"); fi
    [[ ${#libs[@]} == 1 ]] || { echo "need one $name rlib in $dir" >&2; exit 1; }
    args+=(--extern "$name=${libs[0]}")
}
common=(--edition 2024 -Ccodegen-units=2 -L dependency="$dep")
args=("${common[@]}" -L dependency="$d")
for name in bytes time indexmap serde thiserror arrayvec blake3 crc32c fjall postcard rustix tempfile crossbeam_queue rtrb rand; do
    external "$dep" "$name"
done
for name in vb_core vb_validate vb_storage vb_runtime; do
    CARGO_MANIFEST_DIR="$d/crates/$name" CARGO_PKG_VERSION=0.1.0 \
        rustc "${args[@]}" --crate-name "$name" --crate-type rlib "$d/crates/$name/src/lib.rs" -o "$d/lib$name.rlib"
    args+=(--extern "$name=$d/lib$name.rlib")
done
rustc "${args[@]}" verification/checkpoint-legacy/reader.rs -o "$d/reader"
args=("${common[@]}" -L dependency="$fresh")
for name in fjall postcard tempfile; do external "$dep" "$name"; done
for name in vb_core vb_storage vb_runtime; do external "$fresh" "$name"; done
rustc "${args[@]}" --test verification/checkpoint-legacy/writer.rs -o "$d/writer"
LEGACY_READER="$d/reader" "$d/writer" --nocapture
