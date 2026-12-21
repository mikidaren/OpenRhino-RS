import unittest
from h1_ifc_analytic import facet_polyloops,point
class Oracle(unittest.TestCase):
 def test_box(self):
  v=[point(p) for p in [(0,0,0),(2,0,0),(0,1,0),(2,1,0),(0,0,.25),(2,0,.25),(0,1,.25),(2,1,.25)]]
  f=[[v[i] for i in row] for row in [(0,2,3,1),(4,5,7,6),(0,1,5,4),(2,6,7,3),(0,4,6,2),(1,3,7,5)]]
  r=facet_polyloops(f);self.assertEqual((r["signed_volume_exact"],r["vertices"],r["edges"],r["faces"]),("1/2",8,12,6));self.assertEqual(r["area_m2"],5.5)
  with self.assertRaises(ValueError):facet_polyloops(f[:-1])
  f[0].reverse()
  with self.assertRaises(ValueError):facet_polyloops(f)
if __name__=="__main__":unittest.main()
