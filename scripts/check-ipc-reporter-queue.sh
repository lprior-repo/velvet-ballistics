#!/usr/bin/env bash
# TLC and standalone rustc. In the CLI test target the same replay uses the real
# external error and command types. Here only their data/display surface is supplied.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
scratch=$(realpath "${JCODE_SCRATCH_DIR:-${TMPDIR:-/tmp}}")
work=$(mktemp -d -- "$scratch/ipc-reporter.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
export TMPDIR="$work" JAVA_TOOL_OPTIONS="-Djava.io.tmpdir=$work -Xmx384m -XX:+UseParallelGC"
model=IpcReporterQueue
source=crates/velvet_ballistics/src/ipc_serve
mkdir -p "$work/$source" "$work/specs/tla"
cp "$root/$source/"{reporter,diagnostics,diagnostics_replay}.rs "$work/$source/"
cp "$root/specs/tla/$model".{tla,cfg} "$work/"
runner=(tlc)
if [[ -n ${TLA2TOOLS_JAR:-} ]]; then
    runner=(java -cp "$(realpath "$TLA2TOOLS_JAR")" tlc2.TLC)
fi
cd "$work"
check() { "${runner[@]}" -workers 1 -noGenerateSpecTE -seed 0 -fp 0 "$model"; }
check >good 2>&1 || { tail -40 good; exit 1; }
grep -Fx 'Model checking completed. No error has been found.' good
grep -Fx '204 states generated, 196 distinct states found, 0 states left on queue.' good
sed -n '/^<</{s/[<>,]//g;p;}' good | LC_ALL=C sort -k1,1n -k2,2n -k3,3n -k4,4n | uniq >"specs/tla/$model.rows"
diff -u "$root/specs/tla/$model.rows" "specs/tla/$model.rows"
cat > replay.rs <<'RS'
extern crate self as vb_core;
extern crate self as vb_ipc;
extern crate self as vb_runtime;
pub struct RunId(u64);
impl RunId {
    pub fn new(id: u64) -> Self { Self(id) }
    pub fn get(&self) -> u64 { self.0 }
}
pub mod trace {
    pub struct DroppedCommand {
        pub run: crate::RunId, pub ticket: Option<u64>, pub reason: String, pub total: u64,
    }
}
pub mod server {
    pub enum IpcServerError { TooManyClients }
    impl std::fmt::Display for IpcServerError {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("too many clients")
        }
    }
}
mod output {
    pub fn write_stderr_line(line: std::fmt::Arguments<'_>) { eprintln!("{line}"); }
}
#[path = "crates/velvet_ballistics/src/ipc_serve/reporter.rs"]
mod reporter;
#[test]
fn empty_shutdown() -> std::io::Result<()> {
    drop(reporter::IpcReporter::new()?);
    Ok(())
}
RS
build() { rustc --edition 2024 -D warnings --test replay.rs -o replay; }
build
timeout 30 ./replay

# Each mutation starts from the original; a timeout or compiler error is not a kill.
mutate() {
    python3 - "$root/$1" "$1" "$2" "$3" <<'PY'
from pathlib import Path
import sys
src, dest, old, new = sys.argv[1:]
text = Path(src).read_text()
if text.count(old) != 1:
    sys.exit('expected one mutation site for ' + old)
Path(dest).write_text(text.replace(old, new))
PY
}
model_mutant() {
    mutate "specs/tla/$model.tla" "$2" "$3"
    cp "specs/tla/$model.tla" "$model.tla"
    if check >bad 2>&1; then echo "survived: $1"; exit 1; fi
    grep -F "Invariant $1 is violated" bad || { tail -30 bad; exit 1; }
}
model_mutant Bound 'Len(q) < 16' 'Len(q) <= 16'
model_mutant Rate 'Tick(i) >= last + 250' 'Tick(i) > last + 250'
model_mutant Close 'op = 7 -> UNCHANGED <<q,out,last,lost>>' 'op = 7 -> Flush'
replay_mutant() {
    mutate "$source/diagnostics.rs" "$1" "$2"
    build
    local status=0
    timeout 20 ./replay replay_ipc_reporter_queue >bad 2>&1 || status=$?
    if [[ $status != 101 ]] || ! grep -Fq "$3" bad; then cat bad; exit 1; fi
    echo "Replay rejected: $2"
}
replay_mutant 'CAPACITY: usize = 16' 'CAPACITY: usize = 17' 'line 18'
replay_mutant 'duration_since(last) < INTERVAL' 'duration_since(last) <= INTERVAL' 'Instant {'
replay_mutant 'recv_timeout(INTERVAL)' 'recv_timeout(Duration::ZERO)' 'blocked shutdown must wait'
