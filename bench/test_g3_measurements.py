"""Small contract tests for G3 reporting, not a CAD/benchmark measurement."""
import json,tempfile,unittest
from pathlib import Path
import g3_measurements as m
import g3_cold_start as c

class G3Contract(unittest.TestCase):
    def test_parity_requires_nonempty_equal_actual_bytes(self):
        with tempfile.TemporaryDirectory() as d:
            a,b=Path(d)/"native",Path(d)/"wasm"
            for content in (b"",b"test evidence"):
                a.write_bytes(content);b.write_bytes(content)
                if content:
                    self.assertEqual(m.parity(a,b)["native_bytes"],len(content))
                else:
                    with self.assertRaises(ValueError):m.parity(a,b)
            b.write_bytes(b"different")
            with self.assertRaises(ValueError):m.parity(a,b)
    def test_module_header_not_size_claim_for_arbitrary_file(self):
        with tempfile.TemporaryDirectory() as d:
            p=Path(d)/"sample"
            p.write_bytes(b"not wasm")
            with self.assertRaises(ValueError):m.file_size(p,"proof_wasm")
            # Minimal valid empty WASM v1 module; size extraction tests only.
            p.write_bytes(b"\0asm\1\0\0\0")
            row=m.file_size(p,"proof_wasm")
            self.assertEqual(row["raw_bytes"],8)
            self.assertEqual(row["gzip9_bytes"],m.file_size(p,"proof_wasm")["gzip9_bytes"])
    def test_nearest_rank_and_observed_rss_not_inferred(self):
        rows=[{"wall_ns":x,"peak_rss_bytes":None if x==3 else x*10} for x in range(1,31)]
        x=c.summarize(rows)
        self.assertEqual((x["samples"],x["p50_ns"],x["p95_ns"],x["peak_rss_bytes"],x["rss_supported_samples"]),(30,15,29,300,29))
        self.assertIsNone(c.summarize([dict(wall_ns=1,peak_rss_bytes=None)])["peak_rss_bytes"])
    def test_digest_mismatch_stops_report_before_metrics(self):
        with tempfile.TemporaryDirectory() as d:
            p=Path(d);r=p/"report.json";e=p/"bin";mf=p/"manifest";log=p/"build.log"
            e.write_bytes(b"not binary");mf.write_text("{}");log.write_text("debug")
            r.write_text(json.dumps({"schema":"tomo.bench.results/1","binary_sha256":"wrong","manifest_sha256":m.sha(mf)}))
            with self.assertRaisesRegex(ValueError,"mismatch"):
                m.report_proof(r,e,mf,"debug",log)
    def test_retained_artifact_absence_or_corruption_is_not_verified(self):
        with tempfile.TemporaryDirectory() as d:
            root=Path(d); p=root/"case"/"repeat-1"/"sample.step"
            p.parent.mkdir(parents=True); p.write_bytes(b"actual step")
            cases=[{"id":"case","status":"passed","runs":[{"index":1,"steps":[{"inputs":[{"name":"{out}/sample.step","bytes":p.stat().st_size,"sha256":m.sha(p)}]}]}]}]
            self.assertEqual(m.retained_case_artifacts(None,cases)["status"],"unmeasured")
            self.assertEqual(m.retained_case_artifacts(root,cases)["verified_occurrences"],1)
            p.write_bytes(b"wrong")
            with self.assertRaisesRegex(ValueError,"mismatch"):m.retained_case_artifacts(root,cases)
            p.unlink()
            with self.assertRaises(FileNotFoundError):m.retained_case_artifacts(root,cases)
    def test_summary_rejects_unmeasured_and_duplicate_repetitions(self):
        row={"runs":[{"index":1,"steps":[{"entry":"cli","wall_ns":5,"peak_rss_bytes":None}]}],
             "process_summary":[{"step":1,"samples":1,"p50_ns":5,"p95_ns":5,"peak_rss_bytes":None}]}
        m.checked_process_samples(row,1)
        with self.assertRaisesRegex(ValueError,"repeat sequence"):m.checked_process_samples(row,30)
        row["process_summary"][0]["p95_ns"]=6
        with self.assertRaisesRegex(ValueError,"summary differs"):m.checked_process_samples(row,1)
    def test_g1_external_oracle_not_product(self):
        with tempfile.TemporaryDirectory() as d:
            p=Path(d); r=p/"receipt.json"; r.write_text(json.dumps({"provenance":"EXTERNAL_ORACLE_ONLY_NOT_PRODUCT","product_passed":False}))
            with self.assertRaisesRegex(ValueError,"not product acceptance"):m.g1_actual(p,r,p/"unused")
if __name__=="__main__":unittest.main()
