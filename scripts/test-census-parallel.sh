#!/usr/bin/env bash
# Exercise the full measurement script in a throwaway repository. Supply only
# Cargo's claims and binary inventory, not libtest output or coverage data.
set -euo pipefail
source_dir=$(cd "$(dirname "$0")" && pwd)
fixture=$(mktemp -d "${TMPDIR:-/tmp}/census-parallel.XXXXXXXX")
trap 'rm -rf -- "$fixture"' EXIT
cd "$fixture"
unset CENSUS_PACKAGES CENSUS_REPLAY_JOBS REQUIRE_OVERLAP GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE
export TMPDIR=$PWD/tmp
ledger=crates/workspace_tests/src/bin/dst/census_executed.tsv
mkdir -p tmp scripts crates/demo/src "$(dirname "$ledger")"
cp "$source_dir"/{measure-census-coverage.sh,census-coverage-run.sh,census-coverage-rows.awk} scripts/
cat >crates/demo/src/lib.rs <<'RS'
fn overlap(own: &str, other: &str) {
    if std::env::var_os("REQUIRE_OVERLAP").is_none() { return; }
    std::fs::write(own, b"ready").unwrap();
    for _ in 0..1500 {
        if std::path::Path::new(other).exists() { return; }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    panic!("selectors did not overlap");
}
#[test] fn first() { overlap("a", "b"); }
#[test] fn second() { overlap("b", "a"); }
#[test] fn third() {}
#[test] fn failed() { panic!("planted failure"); }
#[test] #[ignore] fn skipped() {}
struct Live;
struct Shadow;
impl Live {
    fn record(&self) { std::hint::black_box(self); }
}
impl Shadow {
    fn record(&self) { std::hint::black_box(self); }
}
#[test] fn live_only() { Live.record(); }
#[test] fn shadow_only() { Shadow.record(); }
RS
rustc --test --crate-name demo -Cinstrument-coverage "$PWD/crates/demo/src/lib.rs" -o "$PWD/demo tests"
cp 'demo tests' duplicate
printf 'untouched\n' >original
cp original "$ledger"
storage=terminal_checkpoint_batch_replays_tlc_cuts
workspace=collect_checkpoint_replays_only_the_unconsumed_slot_evidence
pending=pending_output_replays_tlc_recovery
for name in "$storage" "$workspace" "$pending"; do
    printf '#[test] fn %s() {}\n#[test] fn %s_extra() {}\n' "$name" "$name" >"crates/demo/src/$name.rs"
    rustc --test --crate-name demo -Cinstrument-coverage "$PWD/crates/demo/src/$name.rs" -o "$name"
    printf '%s\tdemo/%s.rs::%s\t1\n' "$name" "$name" "$name" >>integration-locations
done
git init -q
git add crates
git -c user.name=fixture -c user.email=fixture@example.org -c commit.gpgSign=false commit -qm fixture
cat >cargo <<'SH'
#!/usr/bin/env bash
set -eu
case $1 in
    run)
        case ${!#} in
            census-claims) cat claims ;;
            census-locations) cat locations ;;
            *) exit 1 ;;
        esac ;;
    test)
        cat inventory
        if [[ -n ${CHECK_TARGETS:-} ]]; then
            case " $* " in
                *' -p vb_storage '*' --test terminal_checkpoint_batch '*) cat storage-inventory ;;
                *' -p velvet-ballistics-workspace-tests '*)
                    previous=
                    for arg in "$@"; do
                        case "$previous $arg" in
                            '--test collect_checkpoint_replay') cat workspace-inventory ;;
                            '--test runtime_fjall_pending_action_recovery') cat pending-inventory ;;
                        esac
                        previous=$arg
                    done ;;
            esac
        fi ;;
    *) exit 1 ;;
esac
SH
chmod +x cargo
export PATH="$PWD:$PATH"
artifact() { printf '{"profile":{"test":true},"executable":"%s/%s"}\n' "$PWD" "$1"; }
claim() { printf '%s\tdemo/lib.rs::%s\n' "$1" "$1"; }
measure() { bash scripts/measure-census-coverage.sh --write; }
reject() {
    if measure >stdout 2>stderr; then echo "unexpected publication: $1" >&2; exit 1; fi
    grep -Fq "$1" stderr || { cat stderr >&2; exit 1; }
    cmp original "$ledger"
}
artifact 'demo tests' >inventory
for replay in first second third; do claim "$replay"; done >good
cp good claims
awk '/^#\[test\] fn / { sub(/\(.*/, "", $3); print $3 "\tdemo/lib.rs::" $3 "\t" NR }' crates/demo/src/lib.rs >locations
measure
tail -n +2 "$ledger" | cmp good -
cp "$ledger" serial
cp original "$ledger"
# Each integration executable appears only if requested from its own package.
cp locations base-locations
cp integration-locations locations
cut -f1,2 locations >claims
artifact "$storage" >storage-inventory
artifact "$workspace" >workspace-inventory
artifact "$pending" >pending-inventory
export CHECK_TARGETS=1
measure
tail -n +2 "$ledger" | cmp - <(LC_ALL=C sort claims)
cp original "$ledger"
: >storage-inventory
reject "No test binary holds the census replay $storage"
artifact "$storage" >storage-inventory
: >workspace-inventory
reject "No test binary holds the census replay $workspace"
artifact "$workspace" >workspace-inventory
: >pending-inventory
reject "No test binary holds the census replay $pending"
unset CHECK_TARGETS
mv base-locations locations
cp good claims
for jobs in 0 9 01 '' bad; do CENSUS_REPLAY_JOBS=$jobs reject CENSUS_REPLAY_JOBS; done
CENSUS_REPLAY_JOBS=1 measure
cmp serial "$ledger"
cp original "$ledger"
REQUIRE_OVERLAP=1 CENSUS_REPLAY_JOBS=2 measure
cmp serial "$ledger"
cp original "$ledger"
CENSUS_REPLAY_JOBS=8 measure
cmp serial "$ledger"
cp original "$ledger"
# Both owners are compiled. A count on one must not leak to the other.
live=$(awk '/fn record/ {print NR; exit}' crates/demo/src/lib.rs)
shadow=$(awk '/fn record/ {n=NR} END {print n}' crates/demo/src/lib.rs)
printf 'live_only\tdemo/lib.rs::Live::record\n' >claims
printf 'live_only\tdemo/lib.rs::Shadow::record\n' >>claims
cp locations saved-locations
paste claims <(printf '%s\n' "$live" "$shadow") >locations
measure
tail -n +2 "$ledger" | cmp - <(head -1 claims)
cp original "$ledger"
paste claims <(printf '%s\n' "$shadow" "$live") >locations
reject 'no measured claims'
: >locations
reject 'no measured claims'
mv saved-locations locations
cp good claims
export CENSUS_REPLAY_JOBS=3
claim failed >>claims
claim skipped >>claims
reject 'Failed census replays'
tail -n2 stderr | cmp - <(printf 'failed\nskipped\n')
cp good claims
claim missing >>claims
reject 'No test binary holds the census replay missing'
cp good claims
artifact duplicate >>inventory
reject 'ambiguous replay: first'
# A successful libtest is insufficient: break the raw profile, then leave
# it intact but give llvm-cov a shell script instead of an object file.
cat >driver <<'SH'
#!/usr/bin/env bash
set -eu
./demo\ tests "$@"
if [[ $1 == --exact ]]; then
    case $FAULT in
        missing) rm "$LLVM_PROFILE_FILE" ;;
        corrupt) printf 'invalid profile' >"$LLVM_PROFILE_FILE" ;;
    esac
fi
SH
chmod +x driver
artifact driver >inventory
for fault in missing corrupt object; do
    FAULT=$fault reject 'Failed census replays'
    tail -n3 stderr | cmp - <(printf 'first\nsecond\nthird\n')
done
echo 'parallel census checks passed'
