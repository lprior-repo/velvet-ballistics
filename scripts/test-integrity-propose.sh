#!/usr/bin/env bash
# Standalone CLI regression. All review rows live only in the temporary repository.
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p target
work=$(mktemp -d "$PWD/target/propose.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
rustc --edition=2024 -Dwarnings -Adead_code -Aunused_imports scripts/check-test-integrity.rs -o "$work/gate"
cd "$work"
git init -q
path=crates/workspace_tests/tests/behavior.rs
ledger=scripts/test-integrity-justifications.tsv
mkdir -p "$(dirname "$path")" scripts
for name in first second third; do
    printf '#[test]\nfn %s() { assert!(true); }\n' "$name"
done > "$path"
git add "$path"
git -c user.name=Fixture -c user.email=test@example.org commit -qm base --no-gpg-sign
sed -i '/^fn first/i #[ignore]
/^fn second/i #[ignore = "distinct"]
/^fn third/i #[ignore]' "$path"
echo 'Fixture only' > review.md
status=0
./gate --base HEAD 2> findings || status=$?
[[ $status == 1 ]]
key="IgnoredOrSkippedTest|$path|#[ignore]"
[[ $(grep -Fxc "$key" findings) == 2 ]]
./gate --base HEAD --propose review.md vb-fixture > proposed
cp proposed "$ledger"
./gate --base HEAD > accepted
[[ $(grep -Fxc "JUSTIFIED|$key|bead=vb-fixture" accepted) == 2 ]]
grep -Fxq "JUSTIFIED|IgnoredOrSkippedTest|$path|#[ignore = \"distinct\"]|bead=vb-fixture" accepted
cat proposed >> "$ledger"
if ./gate --base HEAD 2> rejected; then exit 1; fi
grep -Fq 'duplicate record' rejected
