#!/usr/bin/env bash
# Exercise the actual selector with identical files enumerated in opposite orders.
set -euo pipefail
repo=$(cd "$(dirname "$0")/.." && pwd)
gate=$repo/scripts/check-production-inner-drift.sh
work=$(mktemp -d "${TMPDIR:-/tmp}/drift-test.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
root=$work/tree
proofs=$root/verification/verus
mkdir -p "$proofs" "$root/contracts" "$root/crates/production_inner" "$work/bin"
cat >"$work/bin/find" <<'SH'
#!/usr/bin/env bash
set -euo pipefail
case " $* " in
    *' -print0 '*) "$REAL_FIND" "$@" | tac -s '' ;;
    *) "$REAL_FIND" "$@" | tac ;;
esac
SH
chmod +x "$work/bin/find"
export REAL_FIND
REAL_FIND=$(command -v find)
reject() {
    local status=0
    "$gate" "$root" >"$work/$1.out" 2>"$work/$1.err" || status=$?
    [[ $status == 1 && ! -s $work/$1.out ]]
}
cp "$repo/verification/verus/gate_preflight.rs" "$proofs/"
touch "$root/crates/production_inner/"{z,a}.rs
sha256sum "$proofs/gate_preflight.rs" "$root/crates/production_inner/"{a,z}.rs >"$work/sources"
reject forward
PATH="$work/bin:$PATH" reject reversed
sha256sum --check --quiet "$work/sources"
diff -u "$work/forward.err" "$work/reversed.err"
for name in a z; do
    printf 'DRIFT: crates/production_inner/%s.rs is outside the proofs that compile production code\n' "$name"
done >"$work/expected"
diff -u "$work/expected" "$work/forward.err"
rm "$root/crates/production_inner/"{a,z}.rs
"$gate" "$root" >"$work/pass"
PATH="$work/bin:$PATH" "$gate" "$root" >"$work/pass-reversed"
diff -u "$work/pass" "$work/pass-reversed"
grep -Fxq 'Proofs that compile production code and assume nothing: 1' "$work/pass"
for violation in 'admit();' 'assume(false);' '#[verifier::external_body]'; do
    printf 'mod kernel;\nfn admit(value: bool) { %s }\n' "$violation" >"$proofs/planted.rs"
    reject planted
    grep -Fxq 'DRIFT: verification/verus/planted.rs assumes a contract that no proof checks' "$work/planted.err"
done
