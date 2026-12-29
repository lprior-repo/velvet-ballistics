"""Measure three current taint proofs with standalone Kani, never edit the gate.

Run: python3 verification/kani/measure_taint.py [NEW_EVIDENCE_DIRECTORY]
The directory must not exist. It retains exact inputs and logs for review.
Only results.json marks a complete run. Durations include standalone compilation,
not Cargo linkage, and must not be substituted for crate gate measurements.
"""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

CORE = Path(__file__).resolve().parents[2] / 'crates/vb_core/src'
BIN = Path(os.getenv('KANI_BIN', Path.home() / '.kani/kani-0.69.0/bin')).resolve()
CARRIES = 'kani_taint_propagation::kani_a_join_carries_a_secret_exactly_when_an_operand_does'
CASES = {
    'kani_taint_propagation::kani_secret_is_lattice_top': 'a value joined with a secret is a secret',
    CARRIES: 'a join is refused as a secret exactly when an operand is',
    'kani_vbjpq733_proofs::vbjpq733_join_taint_secret_top': 'Secret absorbs all',
}


def extract(text, marker):
    """Keep a complete top-level Rust item, including its original proof attributes."""
    if text.count(marker) != 1:
        raise ValueError(f'expected exactly one {marker}')
    start = text.index(marker)
    return text[start:text.index('\n}', start) + 2] + '\n'


def projection():
    # Exclude serialization and unrelated SlotCell/RunFrame dependencies only.
    source = (CORE / 'value/taint.rs').read_text()
    enum = extract(source, '#[repr(u8)]\n#[non_exhaustive]')
    derive = '#[derive(Debug, Clone, Copy, PartialEq, Eq)]'
    serde = '#[cfg_attr(not(verus_keep_ghost), derive(Serialize, Deserialize))]'
    if source.count(f'{derive}\n{serde}\n{enum}') != 1:
        raise ValueError('unexpected Taint derives')
    code = derive + '\n' + enum
    for marker in ['const fn join_rank(', 'pub fn join_taint(', 'pub const fn carries_secret(']:
        code += extract(source, marker)
    modules = CORE / 'verification/kani'
    lib = (CORE / 'lib.rs').read_text()
    for module in ['kani_workflow_arbitrary', 'kani_taint_propagation', 'kani_vbjpq733_proofs']:
        if lib.count(f'#[path = "verification/kani/{module}.rs"]\npub mod {module};') != 1:
            raise ValueError(f'review vb_core module binding for {module}')
        text = (modules / f'{module}.rs').read_text()
        code += f'mod {module} {{\nuse super::*;\n'
        if module == 'kani_workflow_arbitrary':
            code += extract(text, 'impl kani::Arbitrary for Taint {')
        if module == 'kani_taint_propagation':
            code += extract(text, 'fn taint_from_u8(')
        for selector in CASES:
            owner, name = selector.split('::')
            if owner == module:
                code += extract(text, f'#[kani::proof]\n#[kani::unwind(4)]\nfn {name}()')
        code += '}\n'
    return code


def inspect_log(selector, mutant, status, log):
    lines = log.splitlines()
    def matching(prefix):
        return [line for line in lines if line.startswith(prefix)]

    summary = ('0 successfully verified harnesses, 1 failures' if mutant else
               '1 successfully verified harnesses, 0 failures')
    expected = 'FAILED' if mutant else 'SUCCESSFUL'
    if (status != int(mutant) or matching('Checking harness ') != [f'Checking harness {selector}...']
            or matching('Complete - ') != [f'Complete - {summary}, 1 total.']
            or matching('VERIFICATION:- ') != [f'VERIFICATION:- {expected}']
            or matching('Failed Checks:') != ([f'Failed Checks: {CASES[selector]}'] if mutant else [])):
        raise ValueError(f'{selector}: wrong status, selector, assertion or summary (exit {status})')
    if not mutant and selector == CARRIES:
        covers = [line.strip() for line in lines if 'cover properties satisfied' in line]
        if covers != ['** 1 of 1 cover properties satisfied']:
            raise ValueError('missing derived-secret/random witness')


def measure(directory, env, selector, source, mutant):
    directory.mkdir()
    (directory / 'taint.rs').write_text(source)
    args = [str(BIN / 'kani-driver'), 'taint.rs', '--exact', '--harness', selector,
            '--output-format', 'terse']
    start = time.monotonic_ns()
    result = subprocess.run(args, cwd=directory, env=env, text=True, timeout=180,
                            stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    seconds = (time.monotonic_ns() - start) / 1e9
    (directory / 'output.log').write_text(result.stdout)
    inspect_log(selector, mutant, result.returncode, result.stdout)
    return {'selector': selector, 'case': directory.name, 'exit': result.returncode,
            'wall_seconds': seconds, 'source_sha256': hashlib.sha256(source.encode()).hexdigest()}


def main():
    if len(sys.argv) > 2:
        sys.exit(__doc__)
    if len(sys.argv) == 2:
        work = Path(sys.argv[1]).resolve()
        work.mkdir()
    else:
        work = Path(tempfile.mkdtemp(prefix='taint-measure-', dir=os.getenv('JCODE_SCRATCH_DIR'))).resolve()
    print(f'Evidence: {work}', flush=True)
    env = dict(os.environ, PATH=f"{BIN}:{os.environ['PATH']}", TMPDIR=str(work))
    version = subprocess.check_output([BIN / 'kani-driver', '--version'], env=env, text=True)
    if not {'Kani Rust Verifier 0.69.0 (standalone)', 'CBMC 6.11.0'} <= set(version.splitlines()):
        sys.exit(f'unexpected toolchain: {version}')
    source = projection()
    results = []
    for selector in CASES:
        # Make time outrank secret, or independently let random erase derived secrecy.
        old, new = (('Taint::DerivedFromSecret => 3,', 'Taint::DerivedFromSecret => 0,')
                    if selector == CARRIES else ('Taint::TimeDependent => 2,', 'Taint::TimeDependent => 5,'))
        if source.count(old) != 1:
            sys.exit(f'review mutation binding: {old}')
        name = selector.split('::')[1]
        results.append(measure(work / f'{name}-mutant', env, selector, source.replace(old, new), True))
        results.append(measure(work / f'{name}-clean', env, selector, source, False))
    report = json.dumps({'scope': 'standalone vb_core taint projection only',
                         'version': version.strip(), 'runs': results}, indent=2)
    pending = work / 'results.pending'
    pending.write_text(report + '\n')
    pending.rename(work / 'results.json')
    print(report)


if __name__ == '__main__':
    main()
