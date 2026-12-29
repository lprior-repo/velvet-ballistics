#!/usr/bin/env bash
# Linux: requires strace, python3, TLC and Rust. TEMPFILE_RLIB skips Cargo.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
jar=$(realpath "${TLA2TOOLS_JAR:-$(dirname "$(command -v tlc)")/tla2tools.jar}")
export TMPDIR=$(realpath "${JCODE_SCRATCH_DIR:-${TMPDIR:-/tmp}}")
work=$(mktemp -d "$TMPDIR/compile-publication.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
if [[ -n ${TEMPFILE_RLIB:-} ]]; then
    rlib=$(realpath "$TEMPFILE_RLIB")
    compiler=$(cd "$root" && rustup which rustc)
fi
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
cli=$root/crates/velvet_ballistics
diff -u "$cli/src/compile/CompilePublication.rows" rows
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
sed -n '/^use std::io::Write;/,/^}$/p' "$source_file" > atomic.rs
grep -Fx 'fn atomic_write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {' atomic.rs
cat > original.rs <<'RS'
include!("atomic.rs");
fn main() -> std::process::ExitCode {
    match atomic_write(Path::new("artifact"), b"compiled payload") {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) if e.kind() == std::io::Error::from_raw_os_error(5).kind() => std::process::ExitCode::from(5),
        Err(e) => { eprintln!("{e}"); std::process::ExitCode::FAILURE }
    }
}
RS
sed '/stage.as_file().sync_all()?/d' atomic.rs > missing.rs
sed 's/atomic.rs/missing.rs/' original.rs > missing_sync.rs
mkdir compile
cp "$cli/tests/support/test_assertions.rs" .
cp "$cli/src/compile/"{CompilePublication.rows,publication_tests.rs} compile/
cat > retry.rs <<'RS'
#[macro_use]
mod test_assertions;
mod compile {
    include!("atomic.rs");
    mod publication_tests;
}
RS
selector=compile::publication_tests::retry_after_every_compile_publication_cut
if [[ -n ${TEMPFILE_RLIB:-} ]]; then
    flags=(--edition=2024 -L "dependency=$(dirname "$rlib")" --extern "tempfile=$rlib")
    "$compiler" "${flags[@]}" original.rs -o original
    "$compiler" "${flags[@]}" missing_sync.rs -o missing_sync
    "$compiler" "${flags[@]}" --test retry.rs -o retry
    ./retry --exact "$selector" > test.log
    bins=$work
else
    # Only the isolated helper and tempfile are built, not the workflow workspace.
    version=$(awk '/^name = "tempfile"$/ {getline; gsub(/"/,"",$3); print $3}' "$root/Cargo.lock")
    [[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
    cp "$root/Cargo.lock" .
    cat > Cargo.toml <<TOML
[workspace]
[package]
name = "compile-publication-probe"
version = "0.0.0"
edition = "2024"
[dependencies]
tempfile = "=$version"
[[bin]]
name = "original"
path = "original.rs"
[[bin]]
name = "missing_sync"
path = "missing_sync.rs"
[[test]]
name = "retry"
path = "retry.rs"
TOML
    export CARGO_TARGET_DIR="$work/target" CARGO_BUILD_JOBS=2 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
    cargo build --bins
    cargo test --test retry -- --exact "$selector" > test.log
    bins=$CARGO_TARGET_DIR/debug
fi
grep -Fx "test $selector ... ok" test.log
replay=$root/scripts/compile-publication/replay.py
python3 "$replay" "$bins/original" rows
if python3 "$replay" "$bins/missing_sync" rows > mutant 2>&1; then echo 'missing file sync survived' >&2; exit 1; fi
grep -F 'RuntimeError: publication order mismatch:' mutant
