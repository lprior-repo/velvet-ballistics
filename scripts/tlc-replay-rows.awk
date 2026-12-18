/VBROW:/ {
    if ($0 !~ /^"VBROW:[^"]+"$/) {
        print "Malformed replay row at " FILENAME ":" FNR > "/dev/stderr"
        exit 1
    }
    print substr($0, 8, length($0) - 8)
    seen = 1
}
END {
    if (!seen) {
        print "No replay rows in " FILENAME > "/dev/stderr"
        exit 1
    }
}
