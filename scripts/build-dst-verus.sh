#!/usr/bin/env bash
# The workspace pins nightly. Copy only the finished helper out of Cargo's
# build directory, which may be scoped to a single invocation on CI hosts.
build_dst_verus() {
    local manifest=$1 out=$2
    cargo build --quiet --locked --manifest-path "$manifest" \
        -p velvet-ballistics-workspace-tests --bin dst-verus \
        -Z unstable-options --artifact-dir "$out"
    [[ -x "$out/dst-verus" ]]
}
