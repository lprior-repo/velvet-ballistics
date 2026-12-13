#!/usr/bin/env bash
set -euo pipefail

checker="$PWD/scripts/check-remote-tracker.sh"
fixture=$(mktemp -d)
trap 'rm -rf "$fixture"' EXIT
mkdir "$fixture/.beads"
cd "$fixture"

reject() {
    local reason=$1
    if bash "$checker" >out 2>err; then
        printf 'unexpected success: %s\n' "$reason" >&2
        exit 1
    fi
    [[ ! -s out && $(<err) == "remote tracker check failed: $reason" ]]
}

bash "$checker" >out
[[ $(<out) == 'remote tracker check passed' ]]
BEADS_DIR='' reject 'set BEADS_DIR to a provisioned tracker workspace'
BEADS_DIR="$fixture/.beads" reject 'tracker state must be separate from issue evidence'
for path in .beads/metadata.json .beads/config.yaml .beads/redirect config.yaml; do
    printf '{}\n' >"$path"
    reject "local configuration: $path"
    rm -f "$path"
done
ln -s missing .beads/metadata.json
reject 'local configuration: .beads/metadata.json'
