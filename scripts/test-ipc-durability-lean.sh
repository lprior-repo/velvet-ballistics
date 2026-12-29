#!/usr/bin/env bash
# Standalone safety projection only. Never invoke Lake or an elan download shim.
set -euo pipefail
cd -- "$(dirname -- "$0")/.."
lean="${ELAN_HOME:-$HOME/.elan}/toolchains/leanprover--lean4---v4.36.0/bin/lean"
exec python3 -I - "$lean" <<'PY'
import json
from pathlib import Path
import subprocess
import sys

lean = sys.argv[1]
version = subprocess.check_output([lean, '--version'], text=True, timeout=15)
if not version.startswith('Lean (version 4.36.0,'):
    sys.exit(f'Expected installed Lean 4.36.0, got {version!r}')

source = Path('verification/veil/IpcDurability.lean').read_text(encoding='utf-8')
anchor = 'theorem initial : inputs.all (fun i => check i 13 {}) = true := by decide +kernel'
if source.splitlines().count(anchor) != 1:
    sys.exit('Expected exactly one initial certificate')
line = source.splitlines().index(anchor) + 1


def check(text):
    # Separate processes, no generated files or changes to the original proof.
    return subprocess.run([lean, '--stdin', '--json', '-DwarningAsError=true'],
                          input=text, text=True, capture_output=True, timeout=60)


clean = check(source)
if clean.returncode or clean.stdout or clean.stderr:
    sys.exit(f'Clean proof failed ({clean.returncode}): {clean.stdout}{clean.stderr}')
print('PASS clean IpcDurability.lean', flush=True)

faults = [
    ('accept mismatch', '0 => .commandPayloadMismatch', '0 => .acceptedRun'),
    ('accept duplicate', '2 => .runAlreadyExists', '2 => .acceptedRun'),
    ('skip socket sync', '(t == 1 && !i.direct)', 'false'),
    ('commit despite refusal', 't == 5 && !refused i s', 't == 5'),
    ('retain volatile rows', 'records := s.records.take s.stable', 'records := s.records'),
    ('lose recovery queue', 'queued := if resumable s then 1 else 0', 'queued := 0'),
]
expected = ('Tactic `decide` proved that the proposition\n'
            '  (inputs.all fun i => check i 13 { }) = true\nis false')
for name, old, new in faults:
    if source.count(old) != 1 or old == new:
        sys.exit(f'{name}: expected one unique mutation site: {old}')
    result = check(source.replace(old, new))
    if result.returncode != 1 or result.stderr:
        sys.exit(f'{name}: unexpected exit {result.returncode}: {result.stderr}{result.stdout}')
    # Exactly one diagnostic. A parser error, warning or timeout is not a kill.
    error = json.loads(result.stdout)
    if (error.get('severity') != 'error' or error.get('data') != expected or
            error.get('pos') != {'line': line, 'column': anchor.index('decide')}):
        sys.exit(f'{name}: unexpected Lean diagnostic: {result.stdout}')
    print(f'PASS {name}: initial certificate refuted', flush=True)
PY
