"""Offline gate regressions. No fixture output is Kani evidence."""
from pathlib import Path
import hashlib
import json
import runpy
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / 'scripts/kani-gate.py'
MANIFEST = ROOT / 'verification/kani/kani-gate.tsv'


class GateTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.api = runpy.run_path(str(SCRIPT))
        cls.raw = MANIFEST.read_bytes()

    def select(self, data, gate='fast'):
        return self.api['select'](data, gate)

    def test_inventory(self):
        self.assertEqual(len(self.select(self.raw)), 43)
        self.assertEqual(len(self.select(self.raw, 'nightly')), 511)

    def test_fast_declarations_present(self):
        self.api['preflight'](self.select(self.raw))

    def test_nightly_declarations_present(self):
        self.api['preflight'](self.select(self.raw, 'nightly'))

    def test_only_remeasured_taint_rows_changed(self):
        replacements = {
            'kani_taint_propagation::kani_secret_is_lattice_top':
                'kani_taint_propagation::kani_time_dependent_is_lattice_top\t129.55',
            'kani_taint_propagation::kani_a_join_carries_a_secret_exactly_when_an_operand_does':
                'kani_taint_propagation::kani_random_below_time_dependent\t83.79',
            'kani_vbjpq733_proofs::vbjpq733_join_taint_secret_top':
                'kani_vbjpq733_proofs::vbjpq733_join_taint_time_top\t138.96',
        }
        original = self.raw
        for row in self.select(self.raw):
            if row['harness'] in replacements:
                old = replacements.pop(row['harness'])
                current = row['harness'] + '\t' + row['seconds']
                original = original.replace(current.encode(), old.encode(), 1)
        self.assertFalse(replacements)
        self.assertEqual(hashlib.sha256(original).hexdigest(),
                         '187085ab7e2ce7904fa9078200c5ad68f343b19a5a3ed94c36bd7098ed48b030')
        with self.assertRaisesRegex(SystemExit, 'incomplete'):
            self.select(original, 'nightly')

    def test_taint_selector_and_times_are_pinned(self):
        for field, replacement in [(b'kani_secret_is_lattice_top', b'kani_time_dependent_is_lattice_top'),
                                   (b'\t13.456\t', b'\t13.455\t')]:
            with self.assertRaisesRegex(SystemExit, 'identity'):
                self.select(self.raw.replace(field, replacement, 1), 'nightly')

    def test_commands_preserve_measured_options(self):
        rows = self.select(self.raw) + self.select(self.raw, 'nightly')
        commands = list(self.api['commands'](rows))
        matrix = [cmd for cmd in commands if cmd[0] == 'cargo']
        self.assertEqual(matrix, [[
            'cargo', 'test', '--locked', '-p', 'vb_expr', '--lib',
            'expr_eval::implementation::tests::zero_division_operand_matrix', '--', '--exact',
        ]])
        proofs = [cmd for cmd in commands if cmd[0] != 'cargo']
        for row, cmd in zip(rows, proofs, strict=True):
            self.assertEqual(cmd[:8], [
                'scripts/kani-checked.sh', '--lib', '-p', row['crate'], '--all-features',
                '--exact', '--harness', row['harness'],
            ])
            flags = []
            if row['harness'] == 'engine::signals::step_budget_transition':
                flags.extend(['--unwind', '1'])
            if row['solver'] == 'z3':
                flags.extend(['--solver', 'z3'])
            if row['stubbing'] == 'yes':
                flags.extend(['-Z', 'stubbing'])
            self.assertEqual(cmd[8:], flags)

    def run_fake_gate(self, args, scoped, status):
        run = self.api['run_command']
        with tempfile.TemporaryDirectory(prefix='gate with spaces ') as directory:
            root = Path(directory).resolve()
            (root / 'scripts').mkdir()
            runner = root / 'scripts/kani-checked.sh'
            solver = root / 'z3'
            runner.write_text(f'#!{sys.executable}\n' + '''
import json, os, shutil, sys
print(json.dumps([os.getcwd(), sys.argv[1:], os.environ['PATH'], shutil.which('z3')]), flush=True)
os.execvp('z3', ['z3', '-smt2', 'query with spaces.smt2', '-st'])
''')
            solver.write_text(f'#!{sys.executable}\n' + '''
import json, os, sys
print(json.dumps(sys.argv[1:]))
sys.exit(int(os.environ['FAKE_STATUS']))
''')
            for executable in (runner, solver):
                executable.chmod(0o700)
            for shell in ('bash', 'sh'):
                (root / shell).symlink_to('/bin/' + shell)
            env = {'PATH': str(root), 'FAKE_STATUS': str(status)}
            with patch.dict(run.__globals__, ROOT=root):
                result = run(args.copy(), env)
            self.assertIsInstance(result, subprocess.CompletedProcess)
            self.assertEqual(result.args, args)
            self.assertEqual(result.returncode, status)
            self.assertIsInstance(result.stdout, str)
            self.assertEqual(env, {'PATH': str(root), 'FAKE_STATUS': str(status)})
            gate_line, solver_line = result.stdout.splitlines()
            cwd, forwarded, path, selected = json.loads(gate_line)
            self.assertEqual((cwd, forwarded), (str(root), args[1:]))
            actual = json.loads(solver_line)
            if scoped:
                actual.remove('smt.bv.solver=2')
                wrapper = Path(selected)
                self.assertEqual(path, f'{wrapper.parent}:{root}')
                self.assertFalse(wrapper.parent.exists())
            else:
                self.assertEqual((path, selected), (str(root), str(solver)))
            self.assertEqual(actual, ['-smt2', 'query with spaces.smt2', '-st'])

    def test_shard_max_z3_scope_and_cleanup(self):
        harness = 'ids::kani_shard_index_bounds::shard_index_u64_max'
        args, = [cmd for cmd in self.api['commands'](self.select(self.raw)) if harness in cmd]
        for status in (0, 37):
            with self.subTest(status=status):
                self.run_fake_gate(args, True, status)

    def test_other_gates_leave_solver_path_and_arguments_alone(self):
        harness = 'ids::kani_shard_index_bounds::shard_index_u64_max'
        args, = [cmd for cmd in self.api['commands'](self.select(self.raw)) if harness in cmd]
        for other in (args[:3] + ['vb_runtime'] + args[4:],
                      args[:7] + [harness + '_other'] + args[8:],
                      args[:5] + args[6:], args[:-2], args[:-1] + ['cadical']):
            with self.subTest(command=other):
                self.run_fake_gate(other, False, 37)

    def test_duplicate(self):
        with self.assertRaisesRegex(SystemExit, 'duplicate proof'):
            self.select(self.raw + self.raw.splitlines(keepends=True)[1])

    def test_missing_unselected_row(self):
        lines = self.raw.splitlines(keepends=True)
        del lines[1]  # nightly row, even when requesting fast
        with self.assertRaisesRegex(SystemExit, 'incomplete'):
            self.select(b''.join(lines))

    def test_empty_selection(self):
        header, slow = self.raw.splitlines(keepends=True)[:2]
        with self.assertRaisesRegex(SystemExit, 'missing fast'):
            self.select(header + slow)

    def test_same_count_changed_module_or_measurement(self):
        for old, new in [(b'idempotency_gate_parity::', b'other::'), (b'499.39', b'499.38')]:
            with self.assertRaisesRegex(SystemExit, 'identity'):
                self.select(self.raw.replace(old, new, 1))

    def test_exact_output(self):
        check = self.api['check_output']
        name = 'proof::nested::same'
        end = 'Complete - 1 successfully verified harnesses, 0 failures, 1 total.\n'
        ok = f'Checking harness {name}...\n'
        check(name, ok + end)
        for wrong in ['', 'Checking harness same...\n', 'Checking harness other::nested::same...\n',
                      'Checking harness proof::nested::same_more...\n', ok + ok]:
            with self.assertRaises(SystemExit):
                check(name, wrong + end)
        with self.assertRaises(SystemExit):
            check(name, ok)

    def test_missing_declarations_block_before_execution(self):
        with patch('subprocess.run') as command:
            with self.assertRaisesRegex(SystemExit, 'unavailable.*absent::proof'):
                self.api['preflight']([{'crate': 'vb_core', 'harness': 'absent::proof'}])
            command.assert_not_called()


if __name__ == '__main__':
    unittest.main()
