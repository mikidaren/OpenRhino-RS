"""No compiler or product artifacts needed for framing and scope contract tests."""
import json,struct,tempfile,unittest
from pathlib import Path
from g3_bounded_cylinder import decode_frames,collect
def frame(tag,data):
    return struct.pack("<Q",len(tag))+tag+struct.pack("<Q",len(data))+data
class BoundedCylinderTest(unittest.TestCase):
    def test_raw_frames(self):
        x=frame(b"section",b"data");self.assertEqual(decode_frames(x),{"section":b"data"})
    def test_duplicate_or_truncated_frames(self):
        x=frame(b"section",b"data")
        for y in (x+x,x[:-1],x[:7],frame(b"section",b""),frame(b"",b"data")):
            with self.subTest(y=y),self.assertRaises(ValueError):decode_frames(y)
    def test_rejects_full_g1_or_external_oracle(self):
        with tempfile.TemporaryDirectory() as tmp:
            p=Path(tmp);g=p/"gate.json";s=p/"summary.json";s.write_text("{}")
            for d in ({"provenance":"EXTERNAL_ORACLE_ONLY_NOT_PRODUCT","product_passed":False,"bounded_family_passed":"cylinder"},
                      {"provenance":"NATIVE_TOMO3D_CLI_ARTIFACTS","product_passed":True,"bounded_family_passed":"cylinder"},
                      {"provenance":"NATIVE_TOMO3D_CLI_ARTIFACTS","product_passed":False,"bounded_family_passed":"cone"}):
                g.write_text(json.dumps(d))
                with self.subTest(d=d),self.assertRaisesRegex(ValueError,"bounded cylinder"):collect(p,p/"no-cli",g,p,s)
if __name__=="__main__":unittest.main()
