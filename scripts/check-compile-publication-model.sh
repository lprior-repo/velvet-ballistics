#!/usr/bin/env bash
# Linux: supply TEMPFILE_RLIB from a matching existing build. Never invokes Cargo.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
jar=$(realpath "${TLA2TOOLS_JAR:-$(dirname "$(command -v tlc)")/tla2tools.jar}")
rlib=$(realpath "${TEMPFILE_RLIB:?Set TEMPFILE_RLIB to an existing libtempfile-*.rlib}")
export TMPDIR=${JCODE_SCRATCH_DIR:?Set JCODE_SCRATCH_DIR for isolated temporary files}
work=$(mktemp -d "$TMPDIR/compile-publication.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
compiler=$(cd "$root" && rustup which rustc)
cd "$work"
cp "$root"/specs/tla/CompilePublication.{tla,cfg} .
diff -u - CompilePublication.cfg <<'CFG'
INIT Init
NEXT Next
INVARIANTS AtomicVisibility Acknowledged Cleanup
CFG
tlc_run() {
    java -XX:-UsePerfData -Djava.io.tmpdir="$work" -Xmx256m -cp "$jar" tlc2.TLC -workers 1 -seed 0 -fp 0 CompilePublication > "$1" 2>&1
}
tlc_run good || { tail -30 good; exit 1; }
grep -Fx 'Model checking completed. No error has been found.' good
grep -Fx '60 states generated, 36 distinct states found, 0 states left on queue.' good
awk -f "$root/scripts/tlc-replay-rows.awk" good | LC_ALL=C sort -u > rows
reject() {
    sed "$2" "$root/specs/tla/CompilePublication.tla" > CompilePublication.tla
    if tlc_run bad; then echo "$1 mutant survived" >&2; exit 1; fi
    grep -Fx "Error: Invariant $1 is violated." bad
    grep -q '^State 1:' bad
}
reject AtomicVisibility "s/fileSynced' = TRUE/fileSynced' = FALSE/"
reject Acknowledged "s/durable' = visible/durable' = initial/"
reject Cleanup 's/IF reason = "Error"/IF FALSE/'

# Compile the exact production function with just its std imports and a caller.
source_file=$root/crates/velvet_ballistics/src/compile.rs
[[ $(grep -c 'if let Err(e) = atomic_write(out,' "$source_file") == 3 ]] || {
    echo 'Review compile output bindings: expected IR, YAML and postcard' >&2
    exit 1
}
sed -n '/^use std::io::Write;/,/^}$/p' "$source_file" > probe.rs
grep -Fx 'fn atomic_write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {' probe.rs
cat >> probe.rs <<'RS'
fn main() -> std::process::ExitCode {
    match atomic_write(Path::new("artifact"), b"compiled payload") {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) if e.kind() == std::io::Error::from_raw_os_error(5).kind() => std::process::ExitCode::from(5),
        Err(e) => { eprintln!("{e}"); std::process::ExitCode::FAILURE }
    }
}
RS
build() {
    "$compiler" --edition=2024 -L "dependency=$(dirname "$rlib")" --extern "tempfile=$rlib" probe.rs -o "$1"
}
replay=$root/scripts/compile-publication/replay.py
build original
python3 "$replay" original rows
sed -i '/stage.as_file().sync_all()?/d' probe.rs
build missing_sync
if python3 "$replay" missing_sync rows > mutant 2>&1; then echo 'missing file sync survived' >&2; exit 1; fi
grep -F 'RuntimeError: publication order mismatch:' mutant
