#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
fixture="$root/crates/workspace_tests/tests/fixtures/nested_repeat_retry.json"
if [[ -n ${TLA2TOOLS_JAR:-} ]]; then
    jar=$(realpath "$TLA2TOOLS_JAR")
    [[ -f "$jar" && -r "$jar" ]] || { echo "Unreadable jar: $jar" >&2; exit 1; }
    checker=(java -XX:+UseParallelGC -Xmx384m -cp "$jar" tlc2.TLC)
else
    command -v tlc >/dev/null || { echo 'Install tlc or set TLA2TOOLS_JAR' >&2; exit 1; }
    checker=(tlc)
fi
[[ $# -eq 0 || ( $# -eq 1 && $1 == --update-fixture ) ]] || { echo "Usage: $0 [--update-fixture]" >&2; exit 2; }
cp "$root"/specs/NestedRepeatRetry.{tla,cfg} "$work/"
cd "$work"
"${checker[@]}" -workers 1 -seed 0 -fp 0 -config NestedRepeatRetry.cfg NestedRepeatRetry | tee tlc.log
grep -Fxq 'Model checking completed. No error has been found.' tlc.log
grep -Fxq '313 states generated, 190 distinct states found, 0 states left on queue.' tlc.log
grep -Fq 'Finished checking temporal properties' tlc.log
awk '/^<< *"NESTED_REPEAT_RETRY",/ {active=1; tuple=""}
active {
    opens=gsub(/<</,"["); closes=gsub(/>>/,"]"); depth+=opens-closes
    gsub(/TRUE/,"true"); gsub(/FALSE/,"false"); tuple=tuple " " $0
    if (!depth) {print tuple; active=0}
}
END {if(active) exit 1}' tlc.log |
    jq -e -s '
        unique as $rows |
        ($rows | map(select(.[1] == "trace"))) as $trace |
        ($rows | map(select(.[1] == "cut"))) as $cuts |
        ($rows | map(select(.[1] == "batch"))) as $batches |
        ($rows | map(select(.[1] == "handler")) | group_by(.[2])) as $handlers |
        if ($batches | map(.[2])) != ["Issued", "Timer"] or ($trace | length) != 1 or ($cuts | length) != 6 or
           ($handlers | map(.[0][2])) != ["abandoned","foreign_backedge","foreign_handler","owned","unhandled"] or
           any($handlers[];
               map(.[3]) != ["Done","Reopened"] or .[0][4:] != .[1][4:] or
               .[0][4] != (.[0][2] == "owned") or
               (((.[0][6] + (if .[0][7] == [] then [] else [.[0][7]] end)) | length) !=
                   (if .[0][2] == "owned" then 3 else 2 end)) or
               ((.[0][5] | index("FreshTicket") != null) != (.[0][2] == "owned")) or
               (.[0][2] == "abandoned" and .[0][5] != ["RetryIssued","Abandoned","RunCancelled"]) or
               (.[0][2] == "foreign_backedge" and .[0][5] != ["RetryIssued","CapacityFailure","HandlerStart","HandlerWrite","HandlerSucceeded","JoinStart","JoinWrite","JoinSucceeded","CopyStart","CopyWrite","CopySucceeded","ForeignCheck"]) or
               (.[0][2] == "foreign_handler" and .[0][5] != ["RetryIssued","CapacityFailure","ForeignStart"]) or
               (.[0][2] != "owned" and (.[0][5] | index("FreshTicket") != null)) or
               (.[0][2] == "unhandled" and .[0][5] != ["RetryIssued","CapacityFailure","RunFailed","RetryCheckpoint"]) or
               (.[0][2] == "owned" and .[0][5] != ["RetryIssued","CapacityFailure","HandlerStart","HandlerWrite","HandlerSucceeded","JoinStart","JoinWrite","JoinSucceeded","CopyStart","CopyWrite","CopySucceeded","RepeatStart","RepeatWrite","Backedge","BodyStart","FreshTicket"])) then
            error("expected one trace, six cuts, and exact authorized/blocked handler histories across two reopens")
        else {
            batches: ($batches | map({key: .[2], value: .[3]}) | from_entries),
            tickets: $trace[0][2],
            final_charge: $trace[0][3],
            cuts: ($cuts | map({cut: .[2][0], proposal: .[2][1], accepted: .[2][2], charge: .[3]})),
            handler_cases: ($handlers | map(.[0] | {case: .[2], accepted: .[4], events: .[5], tickets: (.[6] + (if .[7] == [] then [] else [.[7]] end))}))
        } end' > fixture.json
if [[ $# -eq 1 ]]; then
    cp fixture.json "$fixture"
else
    diff -u "$fixture" fixture.json
fi
