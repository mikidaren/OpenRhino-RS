"""Independent correctness panels. Never combines preflight with release timing."""
import argparse,hashlib,json,math,re
from pathlib import Path
def need(ok,msg):
 if not ok:raise ValueError(msg)
def sha(p):return hashlib.sha256(Path(p).read_bytes()).hexdigest()
def load(p):return json.loads(Path(p).read_text())
def file(p):return {"name":p.name,"bytes":p.stat().st_size,"sha256":sha(p)}
def survey(path,external=None):
 p=Path(path);rows=[];v={}
 for family in ("cylinder","cone"):
  for datum in ("local","survey1e7","survey1e8"):
   for op in ("intersection","difference","union"):
    id=f"{family}-{datum}-{op}";a=load(p/(id+".json"));need(a["case"]==id and a["datum_m"]=={"local":0,"survey1e7":1e7,"survey1e8":1e8}[datum],"survey case mismatch")
    volume=a["result_volume_m3"];need(math.isfinite(volume) and volume>0,"invalid volume")
    key=(family,op)
    if datum=="local":v[key]=volume
    else:need(abs(volume-v[key])<1e-9,"survey local volume changed")
    step=[]
    for schema in ("ap214","ap242"):
     f=p/(id+"-"+schema+".step");data=f.read_bytes()
     need(b"'TOMO3D'" in data[:1024] and (b"AUTOMOTIVE_DESIGN" if schema=="ap214" else b"AP242") in data[:4096],"missing/wrong STEP schema")
     step.append({"schema":schema,**file(f)})
    rows.append({"id":id,"native_volume_m3":volume,"native_centroid_m":a["result_centroid_m"],"archive_sha256":sha(p/(id+".json")),"step":step})
 ext=external_records(p,external,{f["name"] for r in rows for f in r["step"]})
 return {"profile":"survey level-circle kernel native test/internal STEP readback","cases":rows,"operation_count":18,"native_step_count":36,"external":ext}
def external_records(root,receipt,expected):
 if receipt is None:return {"status":"unmeasured","count":0}
 d=load(receipt);rows=d["cases"] if isinstance(d,dict) else d
 need(len(rows)==len(expected) and {x["file"] for x in rows}==expected,"independent external coverage incomplete")
 for x in rows:
  need(sha(Path(root)/x["file"])==x["sha256"],"independent external artifact mismatch")
  need(x.get("closed") is True and x.get("valid") is True,"external closure/validity not established")
 return {"status":"verified","count":len(rows),"receipt_sha256":sha(receipt)}
def building(path,binary):
 p=Path(path);a=load(p/"apply.stdout.json");t=load(p/"takeoff.stdout.json");group,=t["groups"];lint=load(p/"pair-budget.stdout.json")
 need(a["created_body_count"]==13 and a["revision"]==1 and a["associative_graph_persisted"] is False and t["complete"] and group["volume_m3"]==72.9609375 and group["surface_area_analytic_m2"]==636.53125,"actual building receipt mismatch")
 need(len(lint["bodies"])==13 and all(x["watertight"] for x in lint["bodies"]) and lint["status"]=="unverified" and not lint["intersections"],"pair budget not explicitly unverified")
 c=load(p/"clearance.stdout.json");drawing=load(p/"drawing.stderr.json")
 need(c["distance_m"]==1.5 and c["threshold"]=="meets" and drawing["ok"] is False and not (p/"building.svg").exists(),"clearance/drawing scope")
 return {"profile":"separate isolated actual CLI debug building","cli_sha256":sha(binary),"checkpoint_sha256":sha(p/"model.json"),"body_count":13,"revision":1,"volume_m3":group["volume_m3"],"area_m2":group["surface_area_analytic_m2"],"all_pair_status":"unverified","drawing_status":"typed_refusal","clearance_m":1.5,"external":external_records(p,p/"freecad-independent.json",{"wall-ap214.step","wall-ap242.step","roof-ap242.step"}),"live_associative_graph":False}
def graph(path):
 p=Path(path);a=load(p/"rhino-authored/rhino-author-manifest.json");b=load(p/"tomo-authored/independent-verification.json")
 need(len(a)==len(b)==4,"missing m/mm v7/v8 cases")
 by={x["file"]:x for x in b};rows=[]
 log=(p/"native-harness.log").read_text()
 need(log.count("external direct strict write=refused omissions=10")==4 and log.count("native authored projection accepted")==4,"strict rewrite/refusal witness differs")
 for x in a:
  f=p/"rhino-authored"/x["file"];need(sha(f)==x["sha256"] and f.stat().st_size==x["size"],"external input digest mismatch")
  name=x["file"].replace("rhino-authored","tomo-authored");y=by[name];q=p/"tomo-authored"/name
  need(sha(q)==y["sha256"] and q.stat().st_size==y["bytes"] and y["definition"]==x["definition"] and set(y["occurrences"])=={i["id"] for i in x["occurrences"]},"3DM independent geometry identity mismatch")
  rows.append({"source":file(f),"native_authored":file(q),"independent_local_vertices":len(y["local_vertices"]),"occurrences":len(y["occurrences"])})
 return {"profile":"external authored 3DM import + separate native-authored projection","cases":rows,"strict_direct_rewrite_refused":4,"independent_native_authored_readback":4,"lossless_external_roundtrip":False,"native_harness_log_sha256":sha(p/"native-harness.log")}
def regular(log):
 p=Path(log);s=p.read_text();need("real_door_height_2m_in_wall_375m_metric_rail ... ok" in s and "1 passed; 0 failed; 0 ignored" in s,"2m doorway focused test absent")
 return {"profile":"isolated native kernel focused test","log_sha256":sha(p),"focused_passed":1,"actual_cli_external_status":"unmeasured"}
def g1_prior(path):
 d=load(path);need(d["pr"]==818 and d["raw_bytes_each"]==2286220 and d["frames"]==98 and d["material_probes"]==55368 and all(f in d["families"] for f in ("cylinder","cone")),"invalid prior G1 receipt")
 return {"profile":"prior exact G1 candidate receipt (not G3 performance)","receipt_sha256":sha(path),"families":list(d["families"]),"raw_bytes_each":d["raw_bytes_each"],"frames":d["frames"],"independent_probe_count":d["material_probes"]}
def survey_layers(path,receipts,strict_log,strict_patch):
 p=Path(path);r=Path(receipts);base=survey(p)
 files={f["name"]:f["sha256"] for row in base["cases"] for f in row["step"]}
 def verify_rows(rows):
  need(len(rows)==36 and {x["file"] for x in rows}==set(files),"survey external coverage mismatch")
  need(all(files[x["file"]]==x["sha256"] for x in rows),"survey external SHA mismatch")
 def stream(name):
  rows=[json.loads(x) for x in (r/name).read_text().splitlines()]
  summary=rows.pop();need(summary["all"]==rows,"stream summary differs");verify_rows(rows);return rows,summary
 a,b=stream("survey-occurrence-and-world.jsonl");orig,oo=stream("survey-heightfield-independent.jsonl")
 na=sum(x["A_pass"] is True for x in a);nb=sum(x["B_pass"] is True for x in a)
 ma=sum(len(x["A_mismatches"]) for x in a);mb=sum(len(x["B_mismatches"]) for x in a);probes=sum(x["probes"] for x in a)
 need(all(x["actual_location_exact"] and x["local_definition_matches_datum0"] for x in a) and (na,nb,ma,mb,probes)==(36,18,0,8084,166104),"survey A/B evidence mismatch")
 need((b["A_passed"],b["B_passed"],b["A_mismatch_sum"],b["B_mismatch_sum"],b["probes_per_arm"])==(na,nb,ma,mb,probes),"A/B summary mismatch")
 need(sum(x["pass_"] is True for x in orig)==oo["passed"]==16 and oo["failed"]==20,"combined classification mismatch")
 shape=load(r/"survey-external-shape-diagnostic.json");verify_rows(shape["files"])
 need(all(x["valid"] and x["closed"] for x in shape["files"]) and shape["valid_closed_count"]==36,"shape-only invalid")
 text=Path(strict_log).read_text();patch=Path(strict_patch).read_text()
 need("survey_exact_roof_cylinder_and_cone_keep_actual_boolean_placement_and_lineage ... ok" in text and "10 passed; 0 failed; 0 ignored" in text and "outside externally verified exchange precision scope" in patch and "read_step(&mapped)" in patch and "write_step(body,schema)" in patch,"strict far refusal witness absent")
 base["external"]={"status":"split_acceptance_not_blanket_pass","shape_valid_closed":36,"A_located_geometry_pass":na,"B_world_classifier_pass":nb,"A_mismatches":ma,"B_mismatches":mb,"probes_per_arm":probes,"original_combined_pass":16,"original_combined_fail":20,"receipt_hashes":{x:sha(r/x) for x in ("survey-occurrence-and-world.jsonl","survey-heightfield-independent.jsonl","survey-external-shape-diagnostic.json")}}
 base["strict_scope"]={"profile":"separate stricter exchange candidate","far_reader_refusals":24,"far_writer_refusals":24,"local_dual_schema":12,"compiled_test_log_sha256":sha(strict_log),"strict_patch_sha256":sha(strict_patch),"counts_from_executed_nested_test_cases":True,"old_36_files_not_strict_export_success":True}
 return base
def real_building(path,binary):
 p=Path(path);a=load(p/"bake.stdout.json");t=load(p/"takeoff.stdout.json");g,=t["groups"];summary=load(p/"summary.json")
 need(summary["binary_sha256"]==sha(binary) and summary["checkpoint_sha256"]==sha(p/"model.json"),"2m building provenance mismatch")
 need(a["created_body_count"]==13 and a["revision"]==1 and not a["associative_graph_persisted"] and t["complete"] and g["volume_m3"]==73.875 and g["surface_area_analytic_m2"]==642.625,"2m building metrics mismatch")
 lint=load(p/"all-pairs.stdout.json");need(lint["status"]=="unverified" and len(lint["bodies"])==13 and all(x["watertight"] for x in lint["bodies"]),"2m topology/budget mismatch")
 need(load(p/"drawing.stderr.json")["ok"] is False and load(p/"pair.stdout.json")["distance_m"]==1.5,"2m drawing/clearance mismatch")
 need(summary["mcp_19_rejected"] and summary["mcp_stateless_equal"] and summary["mcp_16_edits_10_bodies"]["body_count"]==10,"MCP scope mismatch")
 return {"profile":"actual separate 2m doorway 13-body bake candidate","binary_sha256":sha(binary),"checkpoint_sha256":sha(p/"model.json"),"volume_m3":g["volume_m3"],"area_m2":g["surface_area_analytic_m2"],"body_count":13,"revision":1,"fully_certified_all_pairs":False,"drawing_status":"typed_refusal","mcp":summary,"external":external_records(p,p/"freecad.json",{"wall-ap214.step","wall-ap242.step","roof-ap242.step"})}
def pair_budget(path,binary,source):
 p=Path(path);s=load(p/"summary.json");need(s["binary_sha256"]==sha(binary) and s["source_sha256"]==sha(source),"pair provenance mismatch")
 for tag,key in (("all-78","original_scope"),("collision-all-78","collision_scope")):
  d=load(p/(tag+".stdout.json"));q=d["pair_scope"];need(q==s[key] and len(d["intersections"])==78 and len({tuple(sorted((x["a"],x["b"]))) for x in d["intersections"]})==78,"pair enumeration mismatch")
  need(q["unverified"]==33 and not q["all_pairs_certified"] and q["complete_enumeration"] and q["disjoint"]+q["contact"]+q["intersecting"]==45,"not all pairs certified")
 need(s["collision_scope"]["intersecting"]==1 and s["collision_status"]=="invalid","collision absent")
 need((p/"legacy-before.stdout.json").read_bytes()==(p/"legacy-after.stdout.json").read_bytes(),"legacy changed")
 return {"profile":"separate explicit pair budget CLI","summary":s,"certified_pairs":45,"unverified_pairs":33,"summary_sha256":sha(p/"summary.json")}
def footprint(path,binary,source):
 p=Path(path);s=load(p/"summary.json");need(s["binary_sha256"]==sha(binary) and s["building_source_sha256"]==sha(source),"directional witness provenance mismatch")
 need(s["originals_unchanged"] and s["concave_wall_and_curved_source_refused"] and len(s["cases"])==3 and all(x["all_exact_fraction_projection_and_containment"] for x in s["cases"]),"Fraction witness absent")
 n=0
 for c in s["cases"]:
  prefix=c["body_id"]+"-"+str(c["ray"][0])
  for suffix,status in (("interior","inside"),("boundary","boundary"),("outside","outside")):
   d=load(p/(prefix+"-"+suffix+".stdout.json"));need(d["ok"] and d["point"]["classification"]==status and d["ray_direction"]==c["ray"] and len(d["ring"])==c["ring_vertices"] and d["astronomical_model"] is False,"footprint mismatch");n+=1
 for tag in ("wall_1","g1-stock"):
  d=load(p/(tag+"-refused.stdout.json"));need(d["status"]=="unverified" and d["ring"] is None,"unsupported footprint not refused")
 return {"profile":"directional ground footprint, separate actual CLI + Fraction oracle receipts","point_classifications":n,"typed_refusals":2,"summary":s,"summary_sha256":sha(p/"summary.json"),"astronomical_model":False}
def metric_door(log,artifacts,receipt):
 p=Path(artifacts);d=load(receipt);s=Path(log).read_text()
 need("5 passed; 0 failed; 0 ignored" in s and "real_door_height_2m_in_wall_375m_metric_rail ... ok" in s,"metric focused test missing")
 need(len(d["files"])==2 and all(x["closed"] and x["V"]==24 and x["A"]==75.5 and sha(p/x["file"])==x["sha256"] for x in d["files"]),"metric STEP mismatch")
 need(sum(x["probes"] for x in d["files"])==294 and sum(len(x["sections"]) for x in d["files"])==4,"metric probes mismatch")
 return {"profile":"real metric rail isolated kernel 5 tests plus 2 independent STEP","log_sha256":sha(log),"external_receipt_sha256":sha(receipt),"files":d["files"],"external_probes":294,"sections":4,"focused_passed":5}
def graph_external(path,receipt):
 d=graph(path);p=Path(path);r=load(receipt);need(r["reader"]=="9.2.0" and len(r["files"])==4,"independent McNeel receipt missing")
 for row in r["files"]:need(sha(p/"tomo-authored"/row["file"])==row["sha256"] and row["occurrences"]==3 and row["external_world_bound_error_m"]==0,"native graph external mismatch")
 d["mcneel_cold_readback"]={"count":4,"receipt_sha256":sha(receipt),"reader":r["reader"]};return d

def main():
 p=argparse.ArgumentParser(description=__doc__)
 for k in ("survey","survey-external","building","building-binary","graph","regular-log","g1-receipt","out","survey-receipts","strict-log","strict-patch","real-building","real-building-binary","pair-budget","pair-binary","shadow","shadow-binary","metric-log","metric-artifacts","metric-receipt","graph-external"):p.add_argument("--"+k,type=Path)
 a=p.parse_args();need(a.out is not None,"output required");need(bool(a.building)==bool(a.building_binary),"building requires binary");need(not a.survey_external or a.survey,"external without survey")
 d={"schema":"tomo.g3.preflight-profiles/1","integrated_release_performance":"unmeasured","profiles":{}}
 for name,fn,args in (("survey",survey,(a.survey,a.survey_external)),("building",building,(a.building,a.building_binary)),("native_3dm",graph,(a.graph,)),("regular_doorway",regular,(a.regular_log,)),("prior_g1",g1_prior,(a.g1_receipt,))):
  d["profiles"][name]=fn(*args) if args[0] else {"status":"unmeasured"}
 if a.survey_receipts:
  need(a.survey and a.strict_log and a.strict_patch,"layered survey requires actual strict witness")
  d["profiles"]["survey"]=survey_layers(a.survey,a.survey_receipts,a.strict_log,a.strict_patch)
 if a.real_building:
  need(a.real_building_binary,"actual 2m binary required")
  d["profiles"]["real_building"]=real_building(a.real_building,a.real_building_binary)
 if a.pair_budget:
  need(a.real_building and a.pair_binary,"pair receipt requires actual source and binary")
  d["profiles"]["pair_budget"]=pair_budget(a.pair_budget,a.pair_binary,a.real_building/"model.json")
 if a.shadow:
  need(a.real_building and a.shadow_binary,"shadow receipt requires actual source and binary")
  d["profiles"]["shadow"]=footprint(a.shadow,a.shadow_binary,a.real_building/"model.json")
 if a.metric_log:
  need(a.metric_artifacts and a.metric_receipt,"metric STEP evidence required")
  d["profiles"]["metric_doorway"]=metric_door(a.metric_log,a.metric_artifacts,a.metric_receipt)
 if a.graph_external:
  need(a.graph,"actual graph required")
  d["profiles"]["native_3dm"]=graph_external(a.graph,a.graph_external)
 a.out.mkdir(parents=True,exist_ok=True);need(not any(a.out.iterdir()),"refusing overwrite")
 (a.out/"receipt.json").write_text(json.dumps(d,indent=2)+"\n")
 lines=["# G3 independent preflight profiles","","Different isolated versions; no integrated release speed/RSS or product acceptance."]
 for key,row in d["profiles"].items():lines.append(f"- {key}: {row.get('profile',row.get('status'))}")
 (a.out/"receipt.md").write_text("\n".join(lines)+"\n")
if __name__=="__main__":main()
