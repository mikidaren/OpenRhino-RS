"""Independent oracle checks, not a claim of running native CAD processes."""
import unittest
from fractions import Fraction as F
from h4_cold_workloads import expected_wall,source_files
from g3_cold_start import summarize
class H4Oracles(unittest.TestCase):
 def test_three_real_expected_rings(self):
  for k in range(3):
   cuts,hatch=expected_wall(k);self.assertEqual((sum(cuts.values()),sum(hatch.values())),(12,32))
   self.assertEqual(sum((abs(a[0]-b[0])+abs(a[1]-b[1]))*n for (a,b),n in hatch.items()),98)
 def test_fresh_process_nearest_rank(self):
  m=summarize([{'wall_ns':i,'peak_rss_bytes':i*1000}for i in range(1,31)]);self.assertEqual((m['samples'],m['p50_ns'],m['p95_ns'],m['peak_rss_bytes']),(30,15,29,30000))
 def test_source_manifest(self):self.assertEqual(len(source_files()),20)
if __name__=='__main__':unittest.main()
