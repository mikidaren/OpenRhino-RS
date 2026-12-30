"""Harness contract only; no generated values are reported as viewport evidence."""
import copy
import json
from pathlib import Path
import runpy
import tempfile
import unittest

SCRIPT = runpy.run_path(str(Path(__file__).with_name('fixed_architecture_viewport.py')))


class HarnessTest(unittest.TestCase):
    def test_envelope_does_not_normalize_or_truncate_checkpoint(self):
        opaque = '{\r\n"unicode":"门窗 💡", "data":' + json.dumps('α' * (1024*1024) + '\\"') + '\r\n}'
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            source, dest = (root / name for name in ('source.json', 'actual.tomo3d.json'))
            source.write_bytes(opaque.encode())
            template = {'schemaVersion': 'tomo3d.project.kernel-session/2', 'app': 'TOMO3D',
                        'projectMetadata': {'displayMode':'shaded'}, 'kernelCheckpoint':'old', 'kernelRevision':3}
            SCRIPT['source_envelope'](source, template, 7, dest)
            actual = json.loads(dest.read_bytes())
            self.assertEqual(actual['kernelRevision'], 7)
            self.assertEqual(actual['projectMetadata'], template['projectMetadata'])
            self.assertEqual(actual['kernelCheckpoint'].encode(), source.read_bytes())

    def test_nearest_rank_keeps_slowest_repeat_and_missing_pss_not_green(self):
        record = {'errors':[], 'startupMs':50,
                  'load':{'wallMs':1}, 'save':{'wallMs':2}, 'reopen':{'wallMs':3},
                  'memory':{'chromiumTreePssBytes':120},
                  'orbit':{'rendererCadence':{'p95':5}, 'frameMs':[5]}}
        tier = {'count':200,'repeats':[copy.deepcopy(record) for _ in range(3)]}
        tier['repeats'][-1]['save']['wallMs'] = 3000
        tier['repeats'][-1]['memory']['chromiumTreePssBytes'] = None
        summary = SCRIPT['tier_summary'](tier)
        self.assertFalse(summary['allGatesPassed'])
        self.assertEqual(summary['gates']['saveWallMs']['status'],'MISS')
        self.assertEqual(summary['gates']['saveWallMs']['stats']['p95'],3000)
        self.assertEqual(summary['gates']['chromiumTreePssMiB']['status'],'UNVERIFIED')
        tier['repeats'][-1]['errors'] = ['failed to cold-reopen']
        self.assertEqual(SCRIPT['tier_summary'](tier)['gates']['startupMs']['status'],'UNVERIFIED')


if __name__ == '__main__':
    unittest.main()
