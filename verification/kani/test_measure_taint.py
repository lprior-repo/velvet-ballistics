"""Negative controls for the standalone measurement parser, not proof evidence."""
import unittest

from measure_taint import CARRIES, CASES, extract, inspect_log, projection


class MeasurementTests(unittest.TestCase):
    def test_extraction_refuses_duplicate_or_missing_item(self):
        for text in ['', 'fn a() {\n}\n' * 2]:
            with self.assertRaises(ValueError):
                extract(text, 'fn a()')

    def test_production_projection(self):
        source = projection()
        self.assertEqual(source.count('#[kani::proof]'), 3)
        for selector in CASES:
            self.assertIn('fn ' + selector.split('::')[1] + '()', source)

    def test_exact_success_requires_cover_and_one_identity(self):
        start = f'Checking harness {CARRIES}...\n'
        cover = ' ** 1 of 1 cover properties satisfied\n'
        end = 'VERIFICATION:- SUCCESSFUL\nComplete - 1 successfully verified harnesses, 0 failures, 1 total.\n'
        inspect_log(CARRIES, False, 0, start + cover + end)
        for bad in [start + end, start * 2 + cover + end,
                    start.replace('kani_taint_propagation', 'other') + cover + end,
                    start + cover + end + end, start + cover]:
            with self.assertRaises(ValueError):
                inspect_log(CARRIES, False, 0, bad)

    def test_mutation_requires_expected_assertion_not_tool_error(self):
        log = (f'Checking harness {CARRIES}...\nFailed Checks: unrelated\nVERIFICATION:- FAILED\n'
               'Complete - 0 successfully verified harnesses, 1 failures, 1 total.\n')
        for code, text in [(1, log), (1, 'compile failed'), (0, log), (124, log)]:
            with self.assertRaises(ValueError):
                inspect_log(CARRIES, True, code, text)


if __name__ == '__main__':
    unittest.main()
