BEGIN { FS = "\t" }
$1 == "ShardSource" && NF == 3 && $2 ~ /^[a-zA-Z0-9_\/]+[.]rs$/ && $3 ~ /^[0-9a-f]+$/ && length($3) == 64 && !sources[$2]++ { next }
NF != 3 || $2 !~ /^[A-Za-z_][A-Za-z0-9_]*$/ || seen[$0]++ { bad = 1; exit 1 }
$1 == "ShardGateSite" && $3 ~ /^[a-zA-Z_][a-zA-Z_0-9]*$/ && !gate[$2]++ {
    sites = sites (sites ? " @@\n" : "") "\"" $2 "\" :> \"" $3 "\""
    next
}
$1 == "ShardHandlerEdge" && $3 ~ /^[A-Za-z_][A-Za-z0-9_]*$/ {
    calls[$2] = calls[$2] (calls[$2] ? "," : "") "\"" $3 "\""
    targets[$3] = 1
    next
}
$1 == "ShardHandlerNode" && !defined[$2]++ && length($3) { names[++n] = $2; next }
{ bad = 1; exit 1 }
END {
    if (bad || !n || !sites) exit 1
    for (key in calls) if (!defined[key]) exit 1
    for (key in targets) if (!defined[key]) exit 1
    print "---- MODULE ShardGraph ----"
    print "EXTENDS TLC"
    print "GateSites == (" sites ")"
    printf "Children == ("
    for (i = 1; i <= n; ++i) {
        key = names[i]
        printf "%s\"%s\" :> {%s}\n", (i == 1 ? "" : " @@ "), key, calls[key]
    }
    print ")\n===="
}
