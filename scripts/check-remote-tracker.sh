#!/usr/bin/env bash
set -euo pipefail

fail() {
    printf 'remote tracker check failed: %s\n' "$1" >&2
    exit 1
}

for path in .beads/metadata.json .beads/config.yaml .beads/redirect config.yaml; do
    [[ ! -e "$path" && ! -L "$path" ]] || fail "local configuration: $path"
done

[[ -n ${BEADS_DIR:-} && -d $BEADS_DIR ]] || fail 'set BEADS_DIR to a provisioned tracker workspace'
tracker=$(realpath -e -- "$BEADS_DIR")
case "$tracker/" in
    "$(pwd -P)/.beads/"*) fail 'tracker state must be separate from issue evidence' ;;
esac

context=$(bd --readonly context --json)
backend=$(jq -er --arg tracker "$tracker" '
    select(.beads_dir == $tracker and .database == "velvet_ballistics" and
           .project_id == "3265bb22-ec7c-4f87-b1a5-6001b941b612" and
           .[.backend + "_mode"] == "server") | .backend | select(test("^[a-z]+$"))
' <<< "$context") || fail 'expected the project server workspace'

bd --readonly "$backend" remote list --json | jq -e '
    [.[] | select(.name == "origin")] | length == 1 and
    (.[0] | .status == "ok" and .cli_url == .sql_url and
     (.cli_url | test("^https://[a-z0-9.-]+/priorlewis43/velvet-ballistics$")))
' >/dev/null || fail 'expected matching HTTPS project origins'

printf 'remote tracker check passed\n'
