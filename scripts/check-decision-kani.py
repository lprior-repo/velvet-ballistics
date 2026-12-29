#!/usr/bin/env python3
"""Run the production decisions under pinned standalone Kani, including mutants."""

import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
PROOFS = ROOT / 'verification/kani'
DRIVER = Path(os.getenv('KANI_BIN', Path.home() / '.kani/kani-0.69.0/bin'))
GUARDS = PROOFS / 'decision_guards.rs'
RETRY = PROOFS / 'retry_composition.rs'
CHECKPOINT = PROOFS / 'checkpoint_composition.rs'


def check(condition, message):
    if not condition:
        raise SystemExit(message)


def run(work, path, names, covers, *, mutant=False):
    args = [str(DRIVER / 'kani-driver'), '--output-format', 'terse']
    if path.name != GUARDS.name:
        for name in names:
            args.extend(['--harness', name])
    result = subprocess.run([*args, str(path)], cwd=work, stdout=subprocess.PIPE,
                            stderr=subprocess.STDOUT, text=True, timeout=300)
    log = result.stdout
    sections = re.split(r'^Checking harness (\w+)\.\.\.$', log, flags=re.M)
    cases = dict(zip(sections[1::2], sections[2::2], strict=True))
    check(set(names) == set(cases), f'Unexpected harnesses: {set(names) ^ set(cases)}\n{log[-1500:]}')
    n = len(names)
    for name, block in cases.items():
        if mutant:
            ok = 'VERIFICATION:- FAILED' in block and 'Failed Checks:' in block
            if path.name == GUARDS.name:
                ok = ok and f'Failed Checks: stringify! ({name})' in block
            else:
                ok = ok and names[name] in block
        else:
            ok = ('VERIFICATION:- SUCCESSFUL' in block and
                  f'** {covers} of {covers} cover properties satisfied' in block)
        check(ok, f'{name} did not give the expected verdict:\n{block[:1200]}')
    verified = 0 if mutant else n
    expected = f'Complete - {verified} successfully verified harnesses, {n-verified} failures, {n} total.'
    check(result.returncode == int(mutant) and expected in log, log[-1200:])
    print(f'{path.name}: {n} named mutants rejected' if mutant else
          f'{path.name}: {n} proofs, {n*covers} covers satisfied', flush=True)


def copy_sources(work, proof):
    dest = work / proof.relative_to(ROOT)
    dest.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(proof, dest)
    sources = {}
    for rel, module in re.findall(r'#\[path = "../../(crates/[^\"]+)"\]\s*mod (\w+);', proof.read_text()):
        target = work / rel
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(ROOT / rel, target)
        sources[module] = target
    return dest, sources


def plant_guards(work, rows):
    # These are independent scalar leaves. Each harness calls exactly one leaf.
    proof, sources = copy_sources(work, GUARDS)
    swap = {'<=': '<', '>=': '>', '<': '<=', '>': '>=', '==': '!=', '!=': '==',
            '&&': '||', '||': '&&', '!': ''}
    operator = re.compile(r'<=|>=|!=|==|<|>|&&|\|\||!')
    for name, module, function in rows:
        path = sources[module]
        text = path.read_text()
        pattern = rf'fn {function}\([^{{}}]*\) -> bool \{{([^{{}}]*)\}}'
        matches = list(re.finditer(pattern, text))
        check(len(matches) == 1, f'{name}: expected one flat decision')
        start, end = matches[0].span(1)
        changed, count = operator.subn(lambda m: swap[m.group()], text[start:end], count=1)
        check(count == 1, f'{name}: no boundary to mutate')
        path.write_text(text[:start] + changed + text[end:])
    return proof


def plant_decisions(work, target, mutations):
    proof, sources = copy_sources(work, target)
    for module, old, new in mutations:
        path = sources[module]
        text = path.read_text()
        check(text.count(old) == 1, f'{module} mutation site changed: {old}')
        path.write_text(text.replace(old, new))
    return proof


def plant_checkpoint(work):
    return plant_decisions(work, CHECKPOINT, [
        ('clock', 'next.saturating_add(256)', 'next.saturating_add(255)'),
        ('clock', 'rows.saturating_sub(last) >= every', 'rows.saturating_sub(last) > every'),
        ('fit', 'key == journal_last && same_digest\n', 'key == journal_last\n'),
        ('choice', 'refused && clean\n', 'refused\n'),
    ])


def plant_retry(work):
    return plant_decisions(work, RETRY, [
        ('dispatch', 'attempt < cap\n', 'attempt <= cap\n'),
        ('shard', '\n    if run_attempt != current_run {', '\n    if false {'),
    ])


def main():
    os.environ['PATH'] = str(DRIVER) + os.pathsep + os.environ['PATH']
    version = subprocess.check_output([DRIVER / 'kani-driver', '--version'], text=True)
    check(version.splitlines() == ['Kani Rust Verifier 0.69.0 (standalone)', 'CBMC 6.11.0'], version)
    print(version, end='')
    guards = re.findall(r'^guard!\((\w+), (\w+)::(\w+),', GUARDS.read_text(), re.M)
    names = {name for name, _, _ in guards}
    check(len(names) == len(guards) == 80, 'Missing or duplicate decision guards')
    retry = {'retry_successor_survives_journal_and_dispatch': 'dispatch and retry disagree',
             'redrive_invalidates_even_matching_attempt_one': 'run identity before action attempt'}
    checkpoint = {
        'checkpoint_turns_respect_sync': 'first durable slice',
        'checkpoint_restarts_interval_only_after_save': 'first pause interval',
        'checkpoint_selection_requires_matching_cut': 'prefix identity',
        'checkpoint_retry_requires_clean_install_refusal': 'cleanup authority',
    }
    (ROOT / 'target').mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=ROOT / 'target', prefix='decision-kani-') as directory:
        work = Path(directory)
        run(work, CHECKPOINT, checkpoint, 3)
        run(work, plant_checkpoint(work), checkpoint, 3, mutant=True)
        run(work, RETRY, retry, 3)
        run(work, plant_retry(work), retry, 3, mutant=True)
        run(work, GUARDS, names, 2)
        run(work, plant_guards(work, guards), names, 2, mutant=True)


if __name__ == '__main__':
    main()
