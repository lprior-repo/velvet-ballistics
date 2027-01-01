#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
d=crates/vb_compile/examples/dense
v=crates/vb_compile/src/vl
l=crates/vb_compile/src/lattice
e=crates/vb_compile/src/vl_expr
b=crates/vb_compile/src/bin/velvet
rustfmt --edition 2024 --check "$v/mod.rs" "$b/main.rs" "$l/mod.rs" "$e/mod.rs" crates/vb_compile/src/bin/velvet-proof.rs
# Conservative checks for this consistently formatted profile, not a Rust parser.
awk '
FNR == 1 { if (start) exit 1 }
FNR > 300 || length > 100 { print FILENAME, FNR, "source limit"; exit 1 }
/^[ ]*(pub(\(super\)|\(crate\))? )?(const )?fn / {
    start = FNR
    indent = match($0, /[^ ]/)
}
start && /^ *}$/ && match($0, /[^ ]/) == indent {
    if (FNR - start + 1 > 25) { print FILENAME, start, "function limit"; exit 1 }
    start = 0
}
END { if (start) exit 1 }
' "$v"/*.rs "$b"/*.rs "$l"/*.rs "$e"/*.rs "$e"/*/*.rs "$e"/*/*/*.rs crates/vb_compile/src/bin/velvet-proof.rs
# Compile the actual decision module independently without std or an allocator.
mkdir -p target/gate-tools
printf '#![no_std]\n#[path="%s/kernel.rs"] pub mod kernel;\npub fn check(t:u16)->Result<kernel::Gate,kernel::Fault>{kernel::Gate::admit(t)}\n' "$PWD/$v" |
    rustc --edition 2024 -D warnings --crate-type lib --emit metadata -o target/gate-tools/qa1.rmeta -
cargo clippy --locked -p vb_compile --lib --bin velvet --bin velvet-proof --no-deps -- -D warnings
cargo test --locked -p vb_compile --lib --bin velvet --bin velvet-proof
answer=$(z3 -T:5 "$d/contract.smt2")
[[ $answer == $'sat\nsat\nunsat' ]] || { echo "unexpected Z3 result $answer" >&2; exit 1; }
check_row() {
    local result
    result=$(cargo run --locked -q -p vb_compile --bin velvet -- run "$d/gate.vl" "$1")
    [[ $result == "ok row=$1 allow=$2" ]]
}
check_row 9 false
check_row 11 true
echo 'qa1 checks passed'
progress=$(z3 -T:5 "$d/loop.smt2")
[[ $progress == $'sat\nunsat' ]] || { echo "unexpected loop model $progress" >&2; exit 1; }
batch=$(cargo run --locked -q -p vb_compile --bin velvet -- check "$d/review.vl")
[[ $batch == 'ok lanes=10000 work=8000000' ]]
sample=$(cargo run --locked -q -p vb_compile --bin velvet -- run "$d/review.vl" "$d/rounds.rows" |
    od -An -tx1 | tr -d '[:space:]')
[[ $sample == 020100 ]]
echo 'review checks passed'
for name in count all any; do
    result=$(
        cargo run --locked -q -p vb_compile --bin velvet -- run "$d/$name.vl" "$d/decisions.rows")
    case "$name:$result" in count:2|all:false|any:true) ;; *) exit 1 ;; esac
done
echo 'typed fold checks passed'
proof_file=docs/velvet-1/valid
for program in score predicate single; do
    cargo run --locked -q -p vb_compile --bin velvet-proof -- score "$proof_file/$program.vl"
done
cargo run --locked -q -p vb_compile --bin velvet-proof -- review "$proof_file/review-flow.vl"
echo 'symbolic profile checks passed'
dense=docs/velvet-1/dense
for kind in score review; do
    cargo run --locked -q -p vb_compile --bin velvet-proof -- "dense-$kind" "$dense/$kind.vl"
done
cargo run --locked -q -p vb_compile --bin velvet-proof -- expand-score "$dense/score.vl" |
    cmp - "$proof_file/score.vl"
cargo run --locked -q -p vb_compile --bin velvet-proof -- expand-review "$dense/review.vl" |
    cmp - "$proof_file/review-flow.vl"
echo 'dense expansion matches both reviewed graphs'

bash scripts/check-velvet-native.sh
