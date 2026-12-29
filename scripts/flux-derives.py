"""Recheck rustc's own derive bodies, which Flux 4d329f2 trusts by span.

The direct pass and all source mutations still compile the original files with
forbid(unsafe_code). Only the additional pass needs rustc's internal features:
printing the expansion loses the compiler privileges of built-in derives.
"""
import json
from pathlib import Path
import re
import sys


TYPES = '''account::Reserve authorization::AuthorizationInput
    authorization::AuthorizationKind authorization::AuthorizationRefusal
    connection_policy::Room decision::DigestVerdict lifetime_kernel::Deadline
    move_kernel::Moved move_kernel::Side move_kernel::Target
    ticket_kernel::AttemptVerdict ticket_kernel::Invocation
    retry_guard::Position image_identity::Identity'''.split()
CLONE_ONLY = ['parallel_capacity::Room', 'submission_policy::Requirement']
METHODS = [('fmt::Debug', 'fmt'), ('cmp::PartialEq', 'eq'),
           ('cmp::Eq', 'assert_receiver_is_total_eq')]
DERIVED = {f'<{ty} as std::{trait}>::{method}' for ty in TYPES for trait, method in METHODS}
DERIVED.update(f'<{ty} as std::clone::Clone>::clone' for ty in TYPES + CLONE_ONLY)


def require(ok, message):
    if not ok:
        raise SystemExit(f'Flux derive audit: {message}')


def expand(text):
    # The driver registers these tools again on the second invocation.
    header = '''#![feature(register_tool, custom_inner_attributes)]
#![register_tool(flux)]
#![register_tool(flux_tool)]'''
    require(text.count(header) == 1, 'unexpected driver prelude')
    text = text.replace(header, '''#![feature(coverage_attribute, trivial_clone, structural_match,
    derive_clone_copy, derive_eq, fmt_helpers_for_derive, core_intrinsics)]
#![deny(unfulfilled_lint_expectations)]''')
    # rustc emits a marker impl per Copy type and a single unreachable
    # discriminant arm. Expect those exact diagnostics, not arbitrary unsafe
    # code. No executable expressions or function bodies are replaced.
    text = text.replace('#![forbid(unsafe_code)]', '#![deny(unsafe_code)]')
    markers = re.findall(r'^    unsafe impl ::core::clone::TrivialClone for (\w+) \{ \}$', text, re.M)
    require(sorted(markers) == sorted(t.split('::')[1] for t in TYPES + CLONE_ONLY),
            'unexpected TrivialClone impls')
    arm = '                    _ => unsafe { ::core::intrinsics::unreachable() }'
    require(text.count(arm) == 1 and text.count('unsafe ') == len(markers) + 1,
            'unexpected unsafe expansion')
    text = text.replace('    unsafe impl ::core::clone::TrivialClone ',
                        '    #[expect(unsafe_code)]\n    unsafe impl ::core::clone::TrivialClone ')
    return text.replace(arm, '                    #[expect(unsafe_code)]\n' + arm)


def evidence(work, name, log):
    data = json.loads((work / 'log' / f'{name}-timings.json').read_text())
    paths = [f['def_path'] for f in data['functions']]
    summary = re.sub(r'\x1b\[[0-9;]*m', '', (work / log).read_text())
    rows = re.findall(r'^summary\. (\d+) functions processed: (\d+) checked; (\d+) trusted; (\d+) ignored\.', summary, re.M)
    require(len(rows) == 1, f'{name}: missing or ambiguous summary')
    total, checked, trusted, ignored = map(int, rows[0])
    require(total == checked + trusted and ignored == 0 and checked == len(paths) == len(set(paths)),
            f'{name}: incomplete or duplicate evidence')
    signatures = {p.name[len(name):]: p.read_bytes() for p in (work / 'log').glob(f'{name}.*.fhir')}
    # Reflected enums carry rustc-local DefIds and source coordinates. Compare
    # all variant names, order and indices, omitting only those unstable IDs.
    # Function contracts remain byte-for-byte identical across both passes.
    for enum in ('.retry_guard-Position.fhir', '.image_identity-Identity.fhir'):
        data = signatures.pop(enum).decode()
        require('refinement: Reflected,' in data, f'{enum}: missing reflected enum')
        data = re.sub(r'(?m)^            span: [^\n]+$', '            span: <source>', data)
        data = re.sub(r'DefId\(0:\d+ ~ ' + name + r'\[[0-9a-f]+\]::', 'DefId(', data)
        signatures[enum] = data.encode()
    return set(paths), trusted, signatures


def audit(work):
    direct, trusted, specs = evidence(work, 'guards', 'direct.log')
    strict, remaining, expanded_specs = evidence(work, 'expanded', 'baseline.log')
    require(trusted == len(DERIVED) and not direct.intersection(DERIVED), 'unexpected direct trust')
    require(remaining == 0 and strict == direct | DERIVED, 'expanded method inventory changed')
    require(specs and specs == expanded_specs, 'refinements changed across expansion')
    print(f'Flux checked {len(direct)} source functions and {len(DERIVED)} derive methods, '
          f'{len(specs) - 2} identical FHIR signatures and two matching reflected enums')


if __name__ == '__main__':
    if sys.argv[1:] == ['expand']:
        sys.stdout.write(expand(sys.stdin.read()))
    elif len(sys.argv) == 3 and sys.argv[1] == 'audit':
        audit(Path(sys.argv[2]))
    else:
        raise SystemExit('usage: flux-derives.py expand | audit WORK')
