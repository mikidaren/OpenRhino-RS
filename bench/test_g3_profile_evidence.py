import json,tempfile,unittest
from pathlib import Path
from g3_profile_evidence import external_records,sha,regular,g1_prior,pair_budget,footprint
class ProfileTests(unittest.TestCase):
 def test_missing_external_explicitly_unmeasured(self):
  self.assertEqual(external_records(".",None,{"missing.step"}),{"status":"unmeasured","count":0})
 def test_false_or_corrupt_external_receipt_rejected(self):
  with tempfile.TemporaryDirectory() as d:
   p=Path(d);f=p/"one.step";f.write_text("test only");r=p/"receipt.json"
   x={"file":f.name,"sha256":sha(f),"closed":True,"valid":True}
   r.write_text(json.dumps([x]));self.assertEqual(external_records(p,r,{f.name})["count"],1)
   with self.assertRaisesRegex(ValueError,"coverage"):external_records(p,r,{f.name,"two.step"})
   x["closed"]=False;r.write_text(json.dumps([x]))
   with self.assertRaisesRegex(ValueError,"closure"):external_records(p,r,{f.name})
   x["closed"]=True;f.write_text("changed")
   with self.assertRaisesRegex(ValueError,"mismatch"):external_records(p,r,{f.name})
 def test_regular_test_is_not_cli_external(self):
  with tempfile.TemporaryDirectory() as d:
   p=Path(d)/"log";p.write_text("unmeasured")
   with self.assertRaises(ValueError):regular(p)
   p.write_text("real_door_height_2m_in_wall_375m_metric_rail ... ok\n1 passed; 0 failed; 0 ignored")
   self.assertEqual(regular(p)["actual_cli_external_status"],"unmeasured")
 def test_prior_incomplete_g1_not_accepted(self):
  with tempfile.TemporaryDirectory() as d:
   p=Path(d)/"r";p.write_text(json.dumps({"pr":818,"raw_bytes_each":1,"frames":98,"material_probes":55368,"families":{"cylinder":{}}}))
   with self.assertRaises(ValueError):g1_prior(p)
 def test_pair_and_shadow_refuse_unbound_source(self):
  with tempfile.TemporaryDirectory() as d:
   p=Path(d);b=p/"cli";b.write_bytes(b"binary");source=p/"source";source.write_text("source")
   s={"binary_sha256":sha(b),"source_sha256":"wrong","building_source_sha256":"wrong"}
   (p/"summary.json").write_text(json.dumps(s))
   for fn in (pair_budget,footprint):
    with self.assertRaisesRegex(ValueError,"provenance"):fn(p,b,source)
if __name__=="__main__":unittest.main()
