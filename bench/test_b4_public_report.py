"""Behavior tests for the reporting math; not real performance measurements."""
import unittest
from b4_public_report import distribution, gate, number, quantile, reuse_count


class PublicReportTest(unittest.TestCase):
    def test_nearest_rank_retains_slow_third_independent_run(self):
        self.assertEqual(quantile([14, 67, 19], .95), 67)
        self.assertEqual(distribution([14, 67, 19]),
                         {'samples': 3, 'min': 14, 'p50': 19, 'p95': 67, 'max': 67})

    def test_reference_gate_exposes_actual_misses(self):
        metrics = {'editWallMs': distribution([15, 12, 19]),
                   'startupMs': distribution([900, 1200, 5100])}
        result = gate(metrics, {'editWallMs': 500, 'startupMs': 5000})
        self.assertTrue(result['editWallMs']['passed'])
        self.assertEqual(result['startupMs'], {'observedP95': 5100, 'limit': 5000, 'passed': False})

    def test_resident_samples_do_not_double_count_identical_ids(self):
        self.assertEqual(reuse_count(['r1', 'r2', 'r3']), 3)
        with self.assertRaises(ValueError):
            reuse_count(['r1', 'r1'])

    def test_missing_memory_measurement_cannot_be_zero(self):
        for value in (None, float('nan'), float('inf'), -1):
            with self.assertRaises(ValueError):
                number(value, 'PSS bytes')


if __name__ == '__main__':
    unittest.main()
