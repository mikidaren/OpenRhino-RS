"""Runner contract only. These small tests do not measure a TOMO3D corpus."""
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

import run_e3 as runner


class RunnerTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.fixtures = self.root/"fixtures"
        self.fixtures.mkdir()

    def test_untrusted_args_are_local_cli_only(self):
        for bad in [["sh","-c","echo"],["kernel","other"],["mcp"],["lint","/etc/passwd"],
                    ["make2d-exact","p","--out","{fixture}/x"],["kernel","step","--out","../x"],
                    ["lint","{fixture}/../../etc/passwd"],["lint","file;other"],["lint","--out=/etc/bad"]]:
            with self.subTest(args=bad), self.assertRaises(ValueError):
                runner.cli_argv(bad,self.fixtures,self.root)
        ok=runner.cli_argv(["kernel","apply","--commands","{fixture}/sample.json",
                            "--checkpoint-out","{out}/new.json"],self.fixtures,self.root)
        self.assertEqual(ok[-1],str(self.root/"new.json"))

    def test_does_not_count_blocked_or_unasserted_or_failed_as_pass(self):
        base={"id":"p","title":"p","kind":"p","status":"supported","steps":[{"entry":"cli","args":["lint","x"]}]}
        with patch.object(runner,"run_process",return_value=(b'{"watertight":true}',b'',
            {"exit_code":0,"wall_ns":3500,"peak_rss_bytes":None,"peak_rss_method":None})) as proc:
            def run(c): return runner.case_run(c,Path("tomo3d"),self.fixtures,self.root,1,2,None)
            self.assertEqual(run(dict(base,status="blocked_prerequisite"))["status"],"blocked")
            proc.assert_not_called()
            self.assertEqual(run(base)["status"],"failed")
            self.assertEqual(run(dict(base,expected={"json":{"watertight":1}}))["status"],"failed")
            verified=run(dict(base,expected={"json":{"watertight":True}}))
            self.assertEqual(verified["status"],"passed")
            self.assertEqual(runner.summary([verified]),{"passed":1})
            self.assertIsNone(verified["process_summary"][0]["peak_rss_bytes"])

    def test_metric_intervals_and_numeric_absolute_errors(self):
        spec={"intervals":[{"lower":"a.0.lo","upper":"a.0.hi","contains":2.5,"max_width":1}],
              "approx":{"a.0.mass":{"value":17,"tolerance":.25}}}
        value={"a":[{"lo":2,"hi":3,"mass":17.125}]}
        self.assertEqual(runner.assert_result(spec,value,0,self.root),2)
        for key,num in [("hi",2.25),("hi",3.25),("mass",18)]:
            wrong={"a":[dict(value["a"][0],**{key:num})]}
            with self.assertRaises(ValueError):
                runner.assert_result(spec,wrong,0,self.root)

    def test_exact_skp_arguments_and_source_cardinalities(self):
        for verb, option in [("skp-export","--out"),("skp-import","--checkpoint-out")]:
            args=["kernel",verb,"{fixture}/source.skp",option,"{out}/result.json"]
            self.assertEqual(runner.cli_argv(args,self.fixtures,self.root)[-1],str(self.root/"result.json"))
            for forbidden in ["{fixture}/overwrite","../outside"]:
                with self.assertRaises(ValueError):
                    runner.cli_argv(args[:-1]+[forbidden],self.fixtures,self.root)
        self.assertEqual(runner.assert_result({"lengths":{"maps":2}},{"maps":{"a":"1","b":"2"}},0,self.root),1)
        for invalid in [[],{"a":"1"},"ab",True]:
            with self.assertRaises(ValueError):
                runner.assert_result({"lengths":{"maps":2}},{"maps":invalid},0,self.root)

    def test_missing_independent_reader_remains_blocked(self):
        case={"id":"twist","title":"twist","kind":"architecture","status":"supported",
              "steps":[{"entry":"cli","args":["lint","x"]},
                       {"entry":"witness","args":["freecad-step","{out}/twist.step"]}]}
        with patch.object(runner,"run_process") as proc:
            obs=runner.case_run(case,Path("tomo3d"),self.fixtures,self.root,1,2,None)
            self.assertEqual(obs["status"],"blocked")
            self.assertIn("--freecad-python",obs["detail"])
            self.assertEqual(obs["runs"],[])
            proc.assert_not_called()

    def test_independent_readback_is_required_to_be_valid_and_closed(self):
        path=self.root/"shape.step"
        path.write_bytes(b"STEP")
        args={"args":["freecad-step","{out}/shape.step"],"section_planes_m":[9.6]}
        valid={"reader":"FreeCAD","reader_version":"1.0.0","valid":True,"closed":True,
               "solid_count":1,"shell_count":1}
        def wire(row):
            return b"TOMO_FREECAD_OBSERVATION="+json.dumps(row).encode()+b"\n"
        metrics={"exit_code":0}
        with patch.object(runner,"run_process",return_value=(wire(valid),b"",metrics)) as proc:
            obs=runner.witness(args,self.root,Path("/local/python"))
            self.assertEqual(obs,valid)
            argv=proc.call_args.args
            self.assertEqual(argv[1][1],str(path))
            self.assertEqual(json.loads(argv[2]),{"sections_m":[9.6],"probes_m":[]})
        for bad in [dict(valid,closed=False),dict(valid,valid=False),
                    dict(valid,solid_count=2),{"reader":"FreeCAD","valid":True}]:
            with patch.object(runner,"run_process",return_value=(wire(bad),b"",metrics)), self.assertRaises(ValueError):
                runner.witness(args,self.root,Path("/local/python"))
        with patch.object(runner,"run_process",return_value=(wire(valid),b"fail",{"exit_code":1})), self.assertRaises(ValueError):
            runner.witness(args,self.root,Path("/local/python"))

    def test_mcp_byte_budget_not_token_estimate(self):
        request=runner.request_bytes([{"id":1,"method":"tools/list"},
                                      {"id":2,"method":"tools/call","params":{"name":"算量"}}])
        wire=runner.request_bytes([{"id":1,"result":{"tools":[{"name":"算量"}]}},{"id":2,"result":{}}])
        _,b=runner.mcp_receipt(request,wire,None)
        self.assertEqual(b["request_wire"],{"bytes_utf8":len(request),"tokens":None})
        self.assertEqual(b["tool_schema_compact_utf8"]["bytes_utf8"],len('[{"name":"算量"}]'.encode()))
        self.assertEqual(b["tool_call_count"],1)
        for broken in [b"",wire+wire,b'{"id":2,"error":{}}\n']:
            with self.assertRaises(ValueError):
                runner.mcp_receipt(request,broken,None)

    def test_true_per_child_metrics_success_and_timeout(self):
        _,_,m=runner.run_process(Path(sys.executable),["-c","print(3)"],b"",self.root,10)
        self.assertEqual(m["exit_code"],0)
        self.assertGreater(m["wall_ns"],0)
        if sys.platform.startswith("linux") or sys.platform=="darwin":
            self.assertGreater(m["peak_rss_bytes"],0)
        with self.assertRaisesRegex(ValueError,"timed out"):
            runner.run_process(Path(sys.executable),["-c","import time; time.sleep(20)"],b"",self.root,.05)

    def test_step_structural_witness_not_a_geometric_oracle(self):
        target=self.root/"shape.step"
        target.write_text("ISO-10303-21;\n/*#50=MANIFOLD_SOLID_BREP();*/\n"
                          "#1=MANIFOLD_SOLID_BREP('fake #2=PLANE()',#5);\n#2=CYLINDRICAL_SURFACE();\n"
                          "#3=(BOUNDED_SURFACE() RATIONAL_B_SPLINE_SURFACE(((1.0,1.0))) "
                          "REPRESENTATION_ITEM('fake TYPE()'));\nEND-ISO-10303-21;")
        w=runner.witness({"args":["step-solid","{out}/shape.step"]},self.root)
        self.assertEqual(w["solid_count"],1)
        self.assertNotIn("PLANE",w["surface_types"])
        self.assertEqual(w["surface_types"]["CYLINDRICAL_SURFACE"],1)
        self.assertEqual(w["surface_types"]["RATIONAL_B_SPLINE_SURFACE"],1)
        self.assertIsNone(w["independent_geometric_mass"])

    def test_input_snapshot_is_content_addressed_without_machine_paths(self):
        (self.fixtures/"metric.json").write_bytes(b"data")
        (self.root/"derived.json").write_bytes(b"derived")
        rows=runner.file_inputs({"args":["kernel","apply","--commands","{fixture}/metric.json",
            "--checkpoint-in","{out}/derived.json","--checkpoint-out","{out}/new.json"]},self.fixtures,self.root)
        self.assertEqual([r["bytes"] for r in rows],[4,7])
        self.assertEqual(rows[0]["sha256"],"3a6eb0790f39ac87c94f3856b2dd2c5d110e6811602261a9a923d3bb23adc8b7")
        inputs=runner.provenance([{"id":"x","runs":[{"steps":[{"inputs":rows}]}]*3}])
        self.assertEqual(len(inputs),2)
        self.assertTrue(all(len(v["versions"])==1 for v in inputs))
        self.assertNotIn(str(self.root),json.dumps(inputs))

    def test_csv_witness_matches_numeric_cells_not_just_embedded_record(self):
        import csv
        p=self.root/"takeoff.csv"
        def write(upper):
            with p.open("w",newline="") as file:
                w=csv.writer(file)
                w.writerow(["record_kind","record_json","report_or_group_complete","entity_id",
                            "volume_m3","curtain_lower_m2","curtain_upper_m2"])
                w.writerow(["report",json.dumps({"schema":"tomo.takeoff/1","complete":True}),"true","","","",""])
                w.writerow(["entity",json.dumps({"volume_m3":None,"curtain_area_m2":{"lower":3,"upper":4}}),
                            "","sheet, with comma","",3,upper])
        write(4)
        step={"args":["takeoff-csv","{out}/takeoff.csv"]}
        self.assertEqual(runner.witness(step,self.root)["rows"][0]["entity_id"],"sheet, with comma")
        write(3)
        with self.assertRaisesRegex(ValueError,"disagree"):
            runner.witness(step,self.root)

    def test_native_document_witness_counts_graph_not_mesh(self):
        graph={k:[{}]*n for k,n in {"layers":2,"materials":1,"groups":1,"definitions":1,"objects":5,"instances":2}.items()}
        graph["metres_per_unit"]=.001
        p=self.root/"doc.json"
        p.write_text(json.dumps({"schema":"tomo.session-history/4","edits":[{"document":graph}]}))
        row=runner.witness({"args":["checkpoint-native3dm","{out}/doc.json"]},self.root)
        self.assertEqual((row["instances"],row["objects"],row["metres_per_unit"]),(2,5,.001))

    def test_svg_layers_and_exact_endpoint_multiplicity(self):
        p=self.root/"plan.svg"
        p.write_text('<svg xmlns="http://www.w3.org/2000/svg" width="2000mm" height="1000mm" viewBox="0 0 2 1">'
                     '<g id="Make2D_Visible"><line x1="0" y1="0" x2="1" y2="0"/></g>'
                     '<g id="Make2D_Hidden" stroke-dasharray="1 2"><line x1="1" y1="0" x2="2" y2="0"/></g></svg>')
        spans=[["visible",1,0,0,0],["hidden",1,0,2,0]]
        self.assertEqual(runner.vector_oracle("svg-opening",p,spans)["max_endpoint_error_m"],0)
        for wrong in [spans[:1],spans+spans, [["visible",0,0,1.01,0],spans[1]]]:
            with self.assertRaises(ValueError):
                runner.vector_oracle("svg-opening",p,wrong)


if __name__=="__main__":
    unittest.main()
