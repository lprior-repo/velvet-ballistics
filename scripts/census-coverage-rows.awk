# Turns executed source lines into census ledger rows.
# usage: awk -v root=DIR -f census-coverage-rows.awk CLAIMS HITS
#   CLAIMS: replay TAB function id, from `cargo dst census-claims`
#   HITS:   replay TAB crate/file.rs TAB line where an executed function starts
# A name that a file defines more than once counts only when every one ran.
BEGIN { FS = OFS = "\t" }

function source(file,   slash) {
    slash = index(file, "/")
    return root "/crates/" substr(file, 1, slash - 1) "/src/" substr(file, slash + 1)
}

# Records the name of the function that starts on each line of a file.
function load(file,   path, text, line, name) {
    if (file in loaded) return
    loaded[file] = 1
    path = source(file)
    while ((getline text < path) > 0) {
        line++
        sub(/\/\/.*/, "", text)
        # A required trait method has no executable body. Neither count its
        # declaration as an implementation nor accept a hit there as one.
        if (text ~ /^[[:space:]]*fn [A-Za-z0-9_]+\([^{};]*\)[^{};]*;[[:space:]]*$/) continue
        if (match(text, /(^|[ (])fn [A-Za-z0-9_]+/)) {
            name = substr(text, RSTART, RLENGTH)
            sub(/.*fn /, "", name)
            named[file, line] = name
            defined[file, name]++
        }
    }
    close(path)
}

FNR == NR { claims[++count] = $0; next }
{
    load($2)
    if (($2, $3) in named && !(($1, $2, $3) in seen)) {
        seen[$1, $2, $3] = 1
        ran[$1, $2, named[$2, $3]]++
    }
}
END {
    for (i = 1; i <= count; i++) {
        split(claims[i], claim, FS)
        file = claim[2]; sub(/::.*/, "", file)
        name = claim[2]; sub(/.*::/, "", name); sub(/#.*/, "", name)
        if (ran[claim[1], file, name] > 0 && ran[claim[1], file, name] == defined[file, name])
            print claims[i]
    }
}
