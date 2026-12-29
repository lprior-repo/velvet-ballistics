#!/usr/bin/env bash
# Adversarial location, identity and LLVM function joins. No ledger writes.
set -euo pipefail
join=$(cd "$(dirname "$0")" && pwd)/census-coverage-rows.awk
work=$(mktemp -d "${TMPDIR:-/tmp}/census-locations.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
cd "$work"
mkdir -p crates/demo/src
cat >crates/demo/src/lib.rs <<'RS'
impl Live {
    fn push(&self) {}
}
impl Shadow {
    fn push(&self) {}
}
fn unique() {}
fn left() {} fn right() {}
RS
claim() { printf 'test\tdemo/lib.rs::%s\n' "$1"; }
location() { printf 'test\tdemo/lib.rs::%s\t%s\n' "$1" "$2"; }
hit() { printf 'test\tdemo/lib.rs\t%s\t%s\n' "$1" "$2"; }
check() {
    awk -v root="$PWD" -f "$join" claims locations hits >actual
    cmp "$1" actual || { echo "unexpected join: $2" >&2; exit 1; }
}
: >empty
claim Live::push >claims
location Live::push 2 >locations
hit 2 '<demo::Live as demo::Queue>::push' >hits
check claims trait
hit 2 '<demo::Live>::push::<1: usize>' >hits
check claims inherent
for symbol in '<demo::Shadow>::push' '<demo::Live>::push_more' '<demo::Live>::push::{closure#0}' '<demo::Shadow as demo::Live>::push' '<other::Live>::push' 'demo::Live::push' ''; do
    hit 2 "$symbol" >hits
    check empty "wrong symbol $symbol"
done
hit 5 '<demo::Shadow>::push' >hits
check empty shadow
location Live::push 5 >locations
check empty stale
claim unique >claims
hit 7 demo::unique >hits
: >locations
check empty absent
location unique 7 >locations
check claims unique
location unique 7 >>locations
check empty duplicate
location unique 7 >locations
hit 7 demo::other >hits
check empty wrong_name
hit 7 demo::unique | sed 's/^test/another/' >hits
check empty wrong_replay
hit 7 demo::unique | sed 's/lib.rs/other.rs/' >hits
check empty wrong_file
claim left >claims
location left 8 >locations
hit 8 demo::left >hits
check empty same_line
cat >>crates/demo/src/lib.rs <<'RS'
pub trait DefaultQueue {
    fn offer(&self) {}
}
RS
claim DefaultQueue::offer >claims
location DefaultQueue::offer 10 >locations
hit 10 '<consumer::Client as demo::DefaultQueue>::offer' >hits
check claims default_trait
hit 10 '<demo::DefaultQueue as other::Trait>::offer' >hits
check empty wrong_default_trait
hit 10 '<consumer::Client as other::DefaultQueue>::offer' >hits
check empty wrong_trait_crate
claim Live::push >claims
location Live::push 2 >locations
hit 2 '<demo::Live>::push' >hits
hit 2 '<demo::Shadow>::push' >>hits
check empty same_line_shadow
