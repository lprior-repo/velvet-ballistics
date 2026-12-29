#!/usr/bin/env python3
"""Check OutcomeTable's two-slot transition domain without a Cargo build."""

import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
SOURCE = ROOT / 'crates/vb_runtime/src/queries'
BIN = Path(os.getenv('KANI_BIN', Path.home() / '.kani/kani-0.69.0/bin')).resolve()
DRIVER = BIN / 'kani-driver'
FULL = 'outcome::checks::bounded_ticket_full'
NAMES = {FULL, 'outcome::checks::bounded_ticket_empty', 'outcome::checks::bounded_ticket_partial'}


def require(condition, message):
    if not condition:
        raise SystemExit(message)


def verify(work, label, failure=None):
    args = [DRIVER, 'proof.rs', '--output-format', 'terse']
    if failure:
        args.extend(['--harness', FULL])
    result = subprocess.run(args, cwd=work, text=True, stdout=subprocess.PIPE,
                            stderr=subprocess.STDOUT, timeout=600)
    log = result.stdout
    parts = re.split(r'^Checking harness ([\w:]+)\.\.\.$', log, flags=re.M)
    cases = dict(zip(parts[1::2], parts[2::2], strict=True))
    names = {FULL} if failure else NAMES
    require(set(cases) == names and len(parts) == 2 * len(names) + 1, log[-2000:])
    require('** 2 of 2 cover properties satisfied' in cases[FULL], log[-2000:])
    if failure:
        require(result.returncode == 1 and 'VERIFICATION:- FAILED' in cases[FULL]
                and f'Failed Checks: assertion failed: {failure}' in cases[FULL]
                and 'Complete - 0 successfully verified harnesses, 1 failures, 1 total.' in log,
                log[-2000:])
    else:
        require(result.returncode == 0 and all('VERIFICATION:- SUCCESSFUL' in block
                                                for block in cases.values())
                and 'Complete - 3 successfully verified harnesses, 0 failures, 3 total.' in log,
                log[-2000:])
    print(label, flush=True)


def check_delegation():
    source = SOURCE.with_suffix('.rs').read_text()
    for body in [
        'pub const OUTCOME_TABLE_LIMIT: usize = 1024;',
        'pub fn record(&mut self, key: OutcomeKey, outcome: CommandOutcome) { '
        'outcome::record::<_, OUTCOME_TABLE_LIMIT>(&mut self.entries, key, outcome); }',
        'pub fn lookup(&self, key: OutcomeKey) -> CommandOutcome { '
        'outcome::lookup(&self.entries, key) }',
    ]:
        require(' '.join(source.split()).count(body) == 1, f'Review OutcomeTable binding: {body}')


def main():
    os.environ['PATH'] = f"{BIN}:{os.environ['PATH']}"
    os.environ['RUSTFLAGS'] = '--cfg feature="kani-trace-ring"'
    version = subprocess.check_output([DRIVER, '--version'], text=True)
    require('Kani Rust Verifier 0.69.0 (standalone)' in version and 'CBMC 6.11.0' in version, version)
    check_delegation()
    target = ROOT / 'target'
    target.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(prefix='outcome-kani-', dir=target) as directory:
        work = Path(directory)
        (work / 'proof.rs').write_text('mod outcome;\n')
        (work / 'outcome').mkdir()
        shutil.copyfile(SOURCE / 'outcome/checks.rs', work / 'outcome/checks.rs')
        kernel = work / 'outcome.rs'
        original = (SOURCE / 'outcome.rs').read_text()
        kernel.write_text(original)
        verify(work, 'OutcomeTable: empty, partial, full verified; both full-table covers reached')
        for old, new, assertion in [
            ('entries.pop_front()', 'entries.pop_back()', 'table.front() == Some(&(old, state(a)))'),
            ('*current = outcome;', '*current = CommandOutcome::Unknown;',
             'table.back() == Some(&(new, state(b)))'),
        ]:
            require(original.count(old) == 1, f'Expected exactly one mutation site: {old}')
            kernel.write_text(original.replace(old, new))
            verify(work, f'OutcomeTable rejected: {new}', assertion)


if __name__ == '__main__':
    main()
