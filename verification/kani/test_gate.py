"""Offline gate regressions. No fixture output is Kani evidence."""
from pathlib import Path
import runpy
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
        self.assertEqual(len(self.select(self.raw)), 40)
        self.assertEqual(len(self.select(self.raw, 'nightly')), 514)

    def test_fast_declarations_present(self):
        self.api['preflight'](self.select(self.raw))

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
