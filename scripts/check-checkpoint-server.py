#!/usr/bin/env python3
"""Check the checkpoint server traces and require each planted fault to break its invariant."""
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
MODEL = ROOT / 'specs/tla/CheckpointServer.tla'
ROWS = ROOT / 'crates/velvet_ballistics/tests/fixtures/checkpoint_server.txt'
FAULTS = [
    ('lose retry policy', 'Report(policy, image)', 'Report("off", image)', 'Outcomes'),
    ('drop cap', 'p = "tiny" -> "large"', 'p = "tiny" -> "selected"', 'Outcomes'),
    ('ignore zero', 'Mode(c) == IF c \\in {"default", "zeroOn"}', 'Mode(c) == IF c \\in {"default"}', 'Outcomes'),
    ('lose shadow', 'p = "shadow" -> "match"', 'p = "shadow" -> "selected"', 'Outcomes'),
    ('count blocked attempt',
     'UNCHANGED <<policy, held, waiting, pending, first, second>>',
     r"pending' = Report(policy, image) /\ UNCHANGED <<policy, held, waiting, first, second>>",
     'Drained'),
    ('reset policy at finish',
     'UNCHANGED <<policy, waiting, pending, first, second>>',
     r"""policy' = "off" /\ UNCHANGED <<waiting, pending, first, second>>""", 'Sticky'),
    ('repeat drained batch', 'second\' = pending /\\ pending\' = "quiet"', 'second\' = pending /\\ pending\' = pending', 'Drained'),
    ('forget failed attempt', 'ELSE \"refused\"\n             /', 'ELSE \"quiet\"\n             /', 'Outcomes'),
    ('retain waiter', "waiting' = FALSE", "waiting' = TRUE", 'Capacity'),
]


def check(model, invariant=None):
    jar = os.getenv('TLA2TOOLS_JAR')
    runner = ['java', '-Xmx384m', '-cp', str(Path(jar).resolve()), 'tlc2.TLC'] if jar else ['tlc']
    with tempfile.TemporaryDirectory(dir=os.getenv('JCODE_SCRATCH_DIR')) as tmp:
        (Path(tmp) / MODEL.name).write_text(model)
        shutil.copy(MODEL.with_suffix('.cfg'), tmp)
        run = subprocess.run([*runner, '-workers', '1', '-seed', '0', '-fp', '0', 'CheckpointServer'], cwd=tmp,
                             stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                             text=True, timeout=90)
    if invariant:
        if not run.returncode or f'Invariant {invariant} is violated' not in run.stdout:
            raise SystemExit(run.stdout)
        return
    if run.returncode or 'No error has been found' not in run.stdout:
        raise SystemExit(run.stdout)
    rows = re.findall(r'^<<"SERVERCP", (.+)>>$', run.stdout, re.M)
    actual = sorted(row.replace('"', '').replace(', ', '|') for row in rows)
    if len(set(actual)) != 10 or actual != ROWS.read_text().splitlines():
        raise SystemExit(f'TLC fixture mismatch: {actual}')
    print(next(line for line in run.stdout.splitlines() if 'states generated,' in line))


if __name__ == '__main__':
    text = MODEL.read_text()
    check(text)
    for name, old, new, invariant in FAULTS:
        if text.count(old) != 1:
            raise SystemExit(f'nonunique mutant: {name}')
        check(text.replace(old, new), invariant)
        print(f'{name}: {invariant} violated')
