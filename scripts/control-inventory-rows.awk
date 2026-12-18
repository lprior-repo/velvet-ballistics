function reject() {
    print "Malformed control inventory tuple at TLC log line " NR > "/dev/stderr"
    exit 1
}
/^<</ || row != "" {
    row = row $0
    if (row !~ />>[[:space:]]*$/) next
    sub(/^<<[[:space:]]*/, "", row)
    sub(/[[:space:]]*>>[[:space:]]*$/, "", row)
    n = split(row, field, /[[:space:]]*,[[:space:]]*/)
    if (n != 6) reject()
    for (i = 1; i <= n; i++) {
        if (field[i] !~ /^"[A-Za-z][A-Za-z0-9_]*"$/) reject()
        gsub(/"/, "", field[i])
    }
    printf "%s\t%s\t%s\t%s\t%s\t%s\n", field[1], field[2], field[3], field[4], field[5], field[6]
    row = ""
}
END { if (row != "") exit 1 }
