# awk -v root=DIR -f census-coverage-rows.awk CLAIMS LOCATIONS HITS
# CLAIMS: replay TAB id. LOCATIONS adds the original fn line from dst.
# HITS: replay TAB crate/file.rs TAB start line TAB demangled Rust FN.
BEGIN { FS = OFS = "\t" }

# Strip balanced generic arguments, not an arbitrary suffix: a closure or
# another method after a specialization must not become its parent.
function plain(path) {
    while (sub(/<[^<>]*>/, "", path)) {}
    sub(/::$/, "", path)
    return path
}

function matches(id, symbol, trait,   crate, name, owner, method, self) {
    crate = id; sub(/\/.*/, "", crate)
    name = id; sub(/.*::/, "", name)
    owner = id; sub(/^[^:]+::/, "", owner); sub(/[^:]+$/, "", owner)
    sub(/::$/, "", owner); sub(/ <.*/, "", owner); sub(/.*:: */, "", owner)
    gsub(/\[[[:xdigit:]]+\]/, "", symbol)
    if (!owner) {
        symbol = plain(symbol)
        return index(symbol, crate "::") == 1 && symbol ~ ("::" name "$")
    }
    if (symbol !~ /^</ || !match(symbol, />::[[:alnum:]_]+(::|$)/)) return 0
    self = substr(symbol, 2, RSTART - 2)
    method = substr(symbol, RSTART + 3)
    # A trait default executes under the caller's concrete self type. An
    # implementation, conversely, must never inherit the trait's identity.
    if (trait != "") {
        if (owner != trait || !sub(/^.* as /, "", self)) return 0
    } else sub(/ as .*/, "", self)
    return index(self, crate "::") == 1 && plain(self) ~ ("::" owner "$") && plain(method) == name
}

# Check the physical source too. Never let a second fn on the same line
# inherit a count, even when only one of the two was a census claim.
function load(file,   path, text, line, name, trait) {
    if (file in loaded) return
    loaded[file] = 1
    path = file; sub(/\//, "/src/", path); path = root "/crates/" path
    while ((getline text < path) > 0) {
        line++
        sub(/\/\/.*/, "", text)
        if (text ~ /^}/) trait = ""
        if (match(text, /^(pub )?trait [[:alnum:]_]+/)) {
            trait = substr(text, 1, RLENGTH); sub(/^.* /, "", trait)
        }
        if (match(text, /(^|[^[:alnum:]_])fn[[:space:]]+[[:alnum:]_]+/)) {
            name = substr(text, RSTART, RLENGTH); sub(/^.*fn[[:space:]]+/, "", name)
            defaults[file, line] = trait
            if (substr(text, RSTART + RLENGTH) !~ /fn[[:space:]]+[[:alnum:]_]+/)
                named[file, line] = name
        }
    }
    close(path)
}

FILENAME == ARGV[1] { claims[++count] = $0; next }
FILENAME == ARGV[2] {
    key = $1 FS $2
    if (++occurrences[key] != 1 || NF != 3 || $3 !~ /^[1-9][0-9]*$/) next
    file = $2; sub(/::.*/, "", file)
    load(file)
    name = $2; sub(/.*::/, "", name)
    if (named[file, $3] == name) {
        id[$1, file, $3] = $2
        owners[$1, file, $3]++
    }
    next
}
NF == 4 && owners[$1, $2, $3] == 1 {
    target = id[$1, $2, $3]
    if (matches(target, $4, defaults[$2, $3])) ran[$1 FS target] = 1
    else conflict[$1 FS target] = 1
}
END {
    for (i = 1; i <= count; i++)
        if (occurrences[claims[i]] == 1 && claims[i] in ran && !(claims[i] in conflict)) print claims[i]
}
