BEGIN {
    if (decode != "") {
        required[decode, "digest input is the whole body"] = "SUCCESS"
        required[decode, "hash only exact physical lengths"] = "SUCCESS"
        required[decode, "only an intact body reaches the decoder"] = "SUCCESS"
        required[decode, "maximum declared length refused"] = "SATISFIED"
        required[decode, "trailing physical byte refused"] = "SATISFIED"
        required[decode, "wrong digest refused"] = "SATISFIED"
        required[decode, "empty verified body admitted"] = "SATISFIED"
        required[decode, "full verified body admitted"] = "SATISFIED"
    } else if (flags != "") {
        required[capacity, "capacity constructors preserve nonzero limits"] = "SUCCESS"
        required[capacity, "default payload cap is one MiB"] = "SUCCESS"
        required[capacity, "IPC payload limit and exact refusal"] = "SUCCESS"
        required[capacity, "maximum payload exactly fits"] = "SATISFIED"
        required[capacity, "maximum payload refused"] = "SATISFIED"
        required[header, "magic first"] = "SUCCESS"
        required[header, "version before body"] = "SUCCESS"
        required[header, "reserved before payload"] = "SUCCESS"
        required[header, "length before flags"] = "SUCCESS"
        required[header, "decode succeeds"] = "SATISFIED"
        required[header, "bad magic"] = "SATISFIED"
        required[header, "bad version"] = "SATISFIED"
        required[header, "reserved bits"] = "SATISFIED"
        required[header, "oversize"] = "SATISFIED"
        required[flags, "wire command roundtrip"] = "SUCCESS"
        required[flags, "wire tags select exactly their declared commands"] = "SUCCESS"
        required[flags, "bound decision reachable"] = "SATISFIED"
        required[flags, "pending Ask query reachable"] = "SATISFIED"
        required[flags, "differential: Valid case — model and production agree"] = "SATISFIED"
        required[flags, "differential: ReservedBitsSet case — model and production agree"] = "SATISFIED"
        required[flags, "differential: InvalidFlags case — model and production agree"] = "SATISFIED"
        required[flags, "wire flags follow reserved then command precedence"] = "SUCCESS"
    } else {
        core_properties()
    }
    for (key in required) {
        split(key, fields, SUBSEP)
        expected[fields[1]] = 1
    }
}
function core_properties() {
    required[pc, "PC disposition identifies rejected target"] = "SUCCESS"
    required[pc, "PC commit is atomic"] = "SUCCESS"
    required[pc, "checked PC respects every step count"] = "SUCCESS"
    required[pc, "checked PC preserves position on every refusal"] = "SUCCESS"
    required[pc, "last representable step commits"] = "SATISFIED"
    required[pc, "larger frame rejects upper bound"] = "SATISFIED"
    required[pc, "PC advances"] = "SATISFIED"
    required[pc, "PC exact upper bound refused"] = "SATISFIED"
    required[pc, "PC maximum refused"] = "SATISFIED"
    required[charge, "execution charge exact disposition"] = "SUCCESS"
    required[charge, "execution charge preserves rejected counter"] = "SUCCESS"
    required[charge, "single step overflow"] = "SATISFIED"
    required[charge, "aggregate overflow"] = "SATISFIED"
    required[charge, "exact maximum charge"] = "SATISFIED"
    required[write, "frame write returns exact disposition"] = "SUCCESS"
    required[write, "frame write preserves peer"] = "SUCCESS"
    required[write, "frame write commits only on acceptance"] = "SUCCESS"
    required[write, "nontrivial frame write"] = "SATISFIED"
    required[write, "frame refusal"] = "SATISFIED"
    required[dispatch, "dispatch exactly the granted prefix"] = "SUCCESS"
    required[dispatch, "dispatch accounts for stopping step"] = "SUCCESS"
    required[dispatch, "first noncontinue stops dispatch"] = "SUCCESS"
    required[dispatch, "zero budget never calls step"] = "SATISFIED"
    required[dispatch, "one step exhausts single grant"] = "SATISFIED"
    required[dispatch, "second step error preserves last grant"] = "SATISFIED"
    required[budget, "step budget exact disposition"] = "SUCCESS"
    required[budget, "only a granted step consumes one unit"] = "SUCCESS"
    required[budget, "step budget constructor clamps"] = "SUCCESS"
    required[budget, "empty budget refused"] = "SATISFIED"
    required[budget, "maximum step admitted"] = "SATISFIED"
    required[budget, "invalid budget unchanged"] = "SATISFIED"
    required[lifecycle, "workflow command matches lifecycle authority"] = "SUCCESS"
    required[lifecycle, "terminal lifecycle classification"] = "SUCCESS"
    required[lifecycle, "terminal workflow rejects every command"] = "SUCCESS"
    required[lifecycle, "workflow refuses cancelled resume"] = "SATISFIED"
    required[lifecycle, "failed workflow can retry"] = "SATISFIED"
    required[lifecycle, "pending question can be answered"] = "SATISFIED"
    required[pairs, "exhaustive 64 pairs covered"] = "SUCCESS"
    required[pairs, "all 64 pairs validated correctly"] = "SUCCESS"
    required[symbolic, "runtime StepState transition predicate matches formal contract"] = "SUCCESS"
    required[symbolic, "pending idempotent transition covered"] = "SATISFIED"
    required[symbolic, "terminal outward rejection covered"] = "SATISFIED"
    required[symbolic, "suspended resume transition covered"] = "SATISFIED"
    required[symbolic, "loop re-entry transition covered"] = "SATISFIED"
    required[retry, "ticket validation matches one-based bound"] = "SUCCESS"
    required[retry, "retry iff nonzero ticket and remaining capacity"] = "SUCCESS"
    required[retry, "retry increments once without wrapping"] = "SUCCESS"
    required[retry, "retry reaches final recorded attempt"] = "SATISFIED"
    required[retry, "exhaustion refuses retry"] = "SATISFIED"
    required[rearm, "failed step belongs to the open-ended body"] = "SUCCESS"
    required[rearm, "handler must advance without leaving the owner"] = "SUCCESS"
    required[rearm, "handler strictly decreases remaining distance"] = "SUCCESS"
    required[rearm, "failed intermediate handler stays owned"] = "SUCCESS"
    required[rearm, "maximum control is reachable"] = "SATISFIED"
    required[rearm, "foreign handler refused"] = "SATISFIED"
    required[associative, "join_taint(join_taint(a, b), c) == join_taint(a, join_taint(b, c))"] = "SUCCESS"
    required[monotonic, "join(a,b).disc >= a.disc"] = "SUCCESS"
    required[monotonic, "join(a,b).disc >= b.disc"] = "SUCCESS"
}
/^Checking harness / {
    harness = $3
    sub(/\.\.\.$/, "", harness)
    if (!(harness in expected) || headers[harness]++) bad = 1
}
/^Check [0-9]+:/ { property = $3; status = "" }
$1 == "-" && $2 == "Status:" {
    status = $3
    if (status !~ /^(SUCCESS|SATISFIED|UNREACHABLE)$/) bad = 1
}
$1 == "-" && $2 == "Description:" {
    message = $0
    sub(/^[^"]*"/, "", message)
    sub(/"$/, "", message)
    key = harness SUBSEP message
    if (key in required) {
        kind = required[key] == "SATISFIED" ? ".cover." : ".assertion."
        if (status != required[key] || index(property, harness kind) != 1) bad = 1
        seen[key]++
    }
}
/^VERIFICATION:-/ { if ($0 != "VERIFICATION:- SUCCESSFUL") bad = 1; passed[harness]++ }
/^Complete - / {
    count = length(expected)
    if ($0 != "Complete - " count " successfully verified harnesses, 0 failures, " count " total.") bad = 1
    complete++
}
END {
    for (key in required) if (seen[key] != 1) bad = 1
    for (h in headers) if (headers[h] != 1 || passed[h] != 1) bad = 1
    if (length(headers) != length(expected) || complete != 1) bad = 1
    if (bad) print "Incomplete or unsuccessful Kani transition properties" > "/dev/stderr"
    exit bad
}
