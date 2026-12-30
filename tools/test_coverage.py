#!/usr/bin/env python3
"""Exercise the same coverage command and exit status used by Actions."""
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path


class CoverageGate(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.reports = self.root / 'reports'
        self.reports.mkdir()
        self.sample('tests.lcov', 'src/editor/plain_compare.rs', [1])

    def sample(self, report, source, hits):
        path = self.root / source
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text('line\n' * len(hits))
        lines = ''.join(f'DA:{n},{count}\n' for n, count in enumerate(hits, 1))
        (self.reports / report).write_text(f'SF:{path}\n{lines}end_of_record\n')
        if report == 'native.lcov':
            baseline = ''.join(f'DA:{n},0\n' for n in range(1, len(hits) + 1))
            (self.reports / 'native-map.lcov').write_text(f'SF:{path}\n{baseline}end_of_record\n')

    def run_gate(self):
        tool = Path(__file__).resolve().with_name('coverage.py')
        return subprocess.run([sys.executable, tool, self.reports], cwd=self.root,
                              stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)

    def test_just_over_98_percent_passes_and_reports_the_missing_line(self):
        self.sample('rust.lcov', 'src/editor/plain_compare.rs', [1] * 48)
        self.sample('native.lcov', 'native/mac.m', [1])
        self.sample('web.lcov', 'assets/offscreen.js', [0, 1])
        result = self.run_gate()
        self.assertEqual(result.returncode, 0, result.stdout)
        self.assertIn('50/51', result.stdout)
        self.assertEqual(json.loads((self.reports / 'missing.json').read_text()),
                         {'assets/offscreen.js': [1]})
        self.assertIn('SF:assets/offscreen.js\nDA:1,0', (self.reports / 'lcov.info').read_text())

    def test_new_product_file_without_coverage_blocks_the_gate(self):
        self.sample('rust.lcov', 'src/editor/plain_compare.rs', [1])
        self.sample('native.lcov', 'native/mac.m', [1])
        self.sample('web.lcov', 'assets/offscreen.js', [1])
        (self.root / 'src/compare.rs').write_text('pub fn open() -> bool { true }')
        result = self.run_gate()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('src/compare.rs', result.stdout)

    def test_missing_web_execution_cannot_hide_behind_a_large_rust_report(self):
        self.sample('rust.lcov', 'src/editor/plain_compare.rs', [1] * 100)
        self.sample('native.lcov', 'native/mac.m', [1])
        self.sample('web.lcov', 'assets/offscreen.js', [0])
        result = self.run_gate()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('web.lcov', result.stdout)

    def test_only_production_lines_hit_by_tests_count(self):
        self.sample('rust.lcov', 'src/editor/plain_compare.rs', [1, 0])
        self.sample('tests.lcov', 'src/editor/plain_compare.rs', [0, 1, 1, 1])
        self.sample('native.lcov', 'native/mac.m', [1])
        self.sample('web.lcov', 'assets/offscreen.js', [1])
        result = self.run_gate()
        self.assertEqual(result.returncode, 0, result.stdout)
        self.assertIn('4/4', result.stdout)

    def test_compare_also_has_to_reach_98_percent_including_submodules(self):
        self.sample('rust.lcov', 'src/editor/plain_compare.rs', [1])
        self.sample('parts.lcov', 'src/editor/plain_compare/buttons.rs', [0])
        with (self.reports / 'rust.lcov').open('a') as report:
            report.write((self.reports / 'parts.lcov').read_text())
        self.sample('native.lcov', 'native/mac.m', [1] * 100)
        self.sample('web.lcov', 'assets/offscreen.js', [1])
        result = self.run_gate()
        self.assertEqual(result.returncode, 1, result.stdout)
        self.assertIn('plain_compare: 1/2', result.stdout)

    def test_compare_layout_and_its_submodules_are_part_of_the_feature(self):
        self.sample('rust.lcov', 'src/editor/plain_compare.rs', [1])
        for source in ('src/layout/compare.rs', 'src/layout/compare/selection.rs'):
            self.sample('layout.lcov', source, [0])
            with (self.reports / 'rust.lcov').open('a') as report:
                report.write((self.reports / 'layout.lcov').read_text())
        self.sample('native.lcov', 'native/mac.m', [1] * 100)
        self.sample('web.lcov', 'assets/offscreen.js', [1])
        result = self.run_gate()
        self.assertEqual(result.returncode, 1, result.stdout)
        self.assertIn('plain_compare: 1/3', result.stdout)

    def test_97_point_9996_percent_fails_despite_rounding_to_98(self):
        self.sample('rust.lcov', 'src/editor/plain_compare.rs', [1])
        self.sample('native.lcov', 'native/mac.m', [1] * 4897 + [0] * 100)
        self.sample('web.lcov', 'assets/offscreen.js', [1])
        result = self.run_gate()
        self.assertEqual(result.returncode, 1, result.stdout)
        self.assertIn('FAIL product: 4899/4999', result.stdout)

    def test_stale_line_numbers_cannot_inflate_the_product_total(self):
        self.sample('rust.lcov', 'src/editor/plain_compare.rs', [1, 1])
        self.sample('native.lcov', 'native/mac.m', [1])
        self.sample('web.lcov', 'assets/offscreen.js', [1])
        (self.root / 'src/editor/plain_compare.rs').write_text('shorter file\n')
        result = self.run_gate()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('src/editor/plain_compare.rs:2', result.stdout)

    def test_native_coverage_hooks_do_not_count_as_product_execution(self):
        self.sample('rust.lcov', 'src/editor/plain_compare.rs', [1])
        self.sample('native.lcov', 'native/mac.m', [1, 1, 1])
        self.sample('web.lcov', 'assets/offscreen.js', [1])
        (self.reports / 'native-map.lcov').write_text('SF:native/mac.m\nDA:1,0\nend_of_record\n')
        result = self.run_gate()
        self.assertEqual(result.returncode, 0, result.stdout)
        self.assertIn('product: 3/3', result.stdout)

    def test_exactly_98_percent_passes(self):
        self.sample('rust.lcov', 'src/editor/plain_compare.rs', [1] * 47)
        self.sample('native.lcov', 'native/mac.m', [1])
        self.sample('web.lcov', 'assets/offscreen.js', [0, 1])
        result = self.run_gate()
        self.assertEqual(result.returncode, 0, result.stdout)
        self.assertIn('49/50', result.stdout)

    def test_concatenated_object_exports_preserve_positive_hits_in_either_order(self):
        self.sample('rust.lcov', 'src/editor/plain_compare.rs', [1, 0, 0])
        self.sample('native.lcov', 'native/mac.m', [0, 1])
        self.sample('web.lcov', 'assets/offscreen.js', [1])
        rust = self.root / 'src/editor/plain_compare.rs'
        rust.write_text('line\n' * 4)
        native = self.root / 'native/mac.m'
        (self.reports / 'tests.lcov').write_text(
            f'SF:{rust}\nDA:2,0\nDA:3,3\nend_of_record\n'
            f'SF:{rust}\nDA:2,2\nDA:3,0\nDA:4,5\nend_of_record\n'
        )
        (self.reports / 'native.lcov').write_text(
            f'SF:{native}\nDA:1,0\nDA:2,1\nend_of_record\n'
            f'SF:{native}\nDA:1,4\nDA:2,0\nend_of_record\n'
        )
        result = self.run_gate()
        self.assertEqual(result.returncode, 0, result.stdout)
        self.assertIn('product: 6/6', result.stdout)
        self.assertIn('plain_compare: 3/3', result.stdout)


if __name__ == '__main__':
    unittest.main()
