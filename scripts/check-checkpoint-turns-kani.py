#!/usr/bin/env python3
"""Standalone Kani gate for actual checkpoint clock and progress decisions."""

import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
BIN = Path(os.environ.get('KANI_BIN', Path.home() / '.kani/kani-0.69.0/bin')).resolve()
DRIVER = BIN / 'kani-driver'
PROOF = Path('verification/kani/checkpoint_turns.rs')
CLOCK = Path('crates/vb_runtime/src/shard/checkpoint_due.rs')
PROGRESS = Path('crates/vb_runtime/src/runtime/checkpoint_worker/progress.rs')
PAUSE = 'checkpoint_pause_gate'
SLICE = 'checkpoint_three_slices'
MARKS = 'checkpoint_worker_watermarks'
SAVE = 'checkpoint_next_save'
HARNESSES = {PAUSE, SLICE, MARKS, SAVE}

# Each mutant changes one real kernel expression and must fail its named assertion.
CONTROLS = [
    ('ignore_pause', CLOCK, 'paused && every != 0', 'every != 0', PAUSE, 'pause interval'),
    ('enable_zero', CLOCK, 'every != 0 && rows >= last', 'rows >= last', PAUSE, 'pause interval'),
    ('wrap_cursor', CLOCK, 'next.saturating_add(256)', 'next.wrapping_add(256)', SLICE, 'durable fence'),
    ('past_fence', CLOCK, 'limit < synced', 'limit > synced', SLICE, 'durable fence'),
    ('stale_rewinds', PROGRESS, 'high_water(self.saved, rows)', 'rows', MARKS, 'independent watermarks'),
    ('repeat_attempt', PROGRESS, 'rows > self.attempted', 'rows >= self.attempted', MARKS, 'attempt suppression'),
    ('false_publication', PROGRESS, 'self.too_large = high_water(self.too_large, rows);',
     'self.saved = high_water(self.saved, rows);', SAVE, 'save disposition'),
    ('skip_backoff', PROGRESS, 'high_water(self.saved, self.too_large)', 'self.saved', SAVE, 'next save eligibility'),
]


def require(ok, reason):
    if not ok:
        raise SystemExit(reason)


def check(work, harness=None, assertion=None):
    args = [DRIVER, '--output-format', 'terse']
    if harness:
        args.extend(['--harness', harness])
    result = subprocess.run([*args, PROOF], cwd=work, text=True, stdout=subprocess.PIPE,
                            stderr=subprocess.STDOUT, timeout=300)
    log = result.stdout
    parts = re.split(r'^Checking harness ([\w:]+)\.\.\.$', log, flags=re.M)
    cases = dict(zip(parts[1::2], parts[2::2], strict=True))
    names = {harness} if harness else HARNESSES
    require(set(cases) == names and len(parts) == 1 + 2 * len(names), log[-2000:])
    if harness:
        require(result.returncode == 1 and 'VERIFICATION:- FAILED' in cases[harness]
                and f'Failed Checks: "{assertion}"\n' in cases[harness]
                and 'Complete - 0 successfully verified harnesses, 1 failures, 1 total.' in log,
                log[-2000:])
    else:
        require(result.returncode == 0 and
                'Complete - 4 successfully verified harnesses, 0 failures, 4 total.' in log,
                log[-2000:])
        for name, block in cases.items():
            require('VERIFICATION:- SUCCESSFUL' in block and
                    '** 3 of 3 cover properties satisfied' in block, block[-1400:])
            print(f'{name}: verified, 3/3 covers', flush=True)


def main():
    os.environ['PATH'] = f"{BIN}:{os.environ['PATH']}"
    version = subprocess.check_output([DRIVER, '--version'], text=True, stderr=subprocess.STDOUT)
    require(version.splitlines() == ['Kani Rust Verifier 0.69.0 (standalone)', 'CBMC 6.11.0'], version)
    print(version.strip(), flush=True)
    with tempfile.TemporaryDirectory(prefix='checkpoint-turns-', dir=os.getenv('JCODE_SCRATCH_DIR')) as scratch:
        work = Path(scratch).resolve()
        os.environ['TMPDIR'] = str(work)
        for path in [PROOF, CLOCK, PROGRESS]:
            (work / path).parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT / path, work / path)
        check(work)
        for name, path, before, after, harness, assertion in CONTROLS:
            source = (ROOT / path).read_text()
            require(source.count(before) == 1, f'{name}: ambiguous mutation site')
            (work / path).write_text(source.replace(before, after))
            check(work, harness, assertion)
            (work / path).write_text(source)
            print(f'{name}: rejected by {harness}: {assertion}', flush=True)


if __name__ == '__main__':
    main()
