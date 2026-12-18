BEGIN {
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
}
/^Checking harness / {
    harness = $3
    sub(/\.\.\.$/, "", harness)
    if (harness != pairs && harness != symbolic && harness != retry || headers[harness]++) bad = 1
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
/^Complete - 3 successfully verified harnesses, 0 failures, 3 total\.$/ { complete++ }
END {
    for (key in required) if (seen[key] != 1) bad = 1
    for (h in headers) if (headers[h] != 1 || passed[h] != 1) bad = 1
    if (length(headers) != 3 || complete != 1) bad = 1
    if (bad) print "Incomplete or unsuccessful Kani frame or retry properties" > "/dev/stderr"
    exit bad
}
