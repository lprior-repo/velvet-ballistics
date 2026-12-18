#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
jar=$(realpath "${TLA2TOOLS_JAR:?Set TLA2TOOLS_JAR to a local tla2tools.jar}")
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cp "$root"/specs/tla/RecoveryInventory.{tla,cfg} "$work/"
cd "$work"
diff -u <(printf '%s\n' 'SPECIFICATION Spec' 'INVARIANTS FlagsSafe IdentitySafe BoundarySafe SeedSafe Export' 'PROPERTIES Classified ReadOnly Stable') RecoveryInventory.cfg
java -XX:+UseParallelGC -Xmx384m -cp "$jar" tlc2.TLC -workers 1 -seed 0 -fp 0 -config RecoveryInventory.cfg RecoveryInventory > tlc.log || { tail -60 tlc.log >&2; exit 1; }
grep -Fx 'Model checking completed. No error has been found.' tlc.log
grep -Fx '57036 states generated, 38024 distinct states found, 0 states left on queue.' tlc.log
grep -Fx 'The depth of the complete state graph search is 2.' tlc.log
grep -F 'Finished checking temporal properties' tlc.log
awk '/^<<"(Flags|Boundary|Identity|Seed)",/ {
    gsub(/[<>,"]/ , ""); if (NF != 3 || $2 !~ /^[0-9]+$/ || $3 !~ /^[0-9]+$/ || seen[$1,$2]++) exit 1
    value[$1,$2]=$3
} END {
    for (t=0;t<3;t++) {
        k=t==0?"Flags":t==1?"Boundary":"Identity"; n=t==0?8192:t==1?420:32
        for(i=0;i<n;i++) {if(!((k,i) in value) || value[k,i]>(t==0?13:t==1?7:4)) exit 1; printf "%x", value[k,i]}
        print ""
    }
    for(i=0;i<10368;i++) {
        mask=value["Seed",i]
        if(mask<8128 || mask>8191) exit 1
        printf "%04x", mask
    }
    print ""
    if(length(value)!=19012) exit 1
}' tlc.log > rows
fixture="$root/crates/vb_runtime/tests/fixtures/recovery_inventory.hex"
case ${1:-} in
    --update-fixture) cp rows "$fixture" ;;
    '') diff -u "$fixture" rows ;;
    *) exit 2 ;;
esac
