#!/usr/bin/env python3
"""Generic public architecture specimen, native CLI from empty project.
Records every independent process, preserves failed receipts/artifacts, never calls
Rhino or converts the building to a mesh. Run with --cli and a new --out directory.
CLI receipt is NOT an installed Windows / interactive acceptance or a real client project.
"""
import argparse
import hashlib
import json
import math
import pathlib
import subprocess
import sys
import time

def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()

def vec(xyz):
    return dict(zip("xyz", xyz))

def plane(origin=(0.,0.,0.), x=(1.,0.,0.), y=(0.,1.,0.), n=(0.,0.,1.)):
    return {"origin":vec(origin), "x_axis":vec(x), "y_axis":vec(y), "normal":vec(n)}

def ring(points):
    return [{"kind":"line","start":a,"end":b} for a,b in zip(points,points[1:]+points[:1])]

def prism(id, frame, points, displacement, holes=()):
    return {"type":"extrude_profile","id":id,"profile":{"frame":frame,"outer":ring(points),
            "holes":[ring(h) for h in holes]},"displacement":vec(displacement)}

def box(id, origin, size):
    return {"type":"box_mm","id":id,"origin_mm":origin,"size_mm":size}

def line(id, a, b):
    return {"type":"line","id":id,"start":vec(a),"end":vec(b)}

def uid(i):
    return f"12000000-0000-4000-8000-{i:012x}"

def rect(w,h):
    return [(0.,0.),(w,0.),(w,h),(0.,h)]

def near(a,b,eps=1e-8):
    assert math.isclose(a,b,rel_tol=eps,abs_tol=eps),(a,b)

class Workflow:
    def __init__(self, cli, root):
        self.cli=cli.resolve()
        self.root=root.resolve()
        self.root.mkdir(parents=True, exist_ok=False)
        self.results=[]
        self.cp=None
        self.rev=0
        self.blockers=[]
        self.layer_ids={}
        self.object_ids={}
    def json(self,name, value):
        path=self.root/name
        path.write_text(json.dumps(value,indent=2,ensure_ascii=False)+"\n")
        return path
    def run(self,label,args,required=False):
        started=time.perf_counter()
        result=subprocess.run([str(self.cli),*map(str,args)],cwd=self.root,capture_output=True)
        wall=time.perf_counter()-started
        (self.root/f"{label}.stdout").write_bytes(result.stdout)
        (self.root/f"{label}.stderr").write_bytes(result.stderr)
        row={"label":label,"args":list(map(str,args)),"exit":result.returncode,"wall_seconds":wall,
             "stdout_sha256":sha(self.root/f"{label}.stdout"),"stderr_sha256":sha(self.root/f"{label}.stderr")}
        self.results.append(row)
        if result.returncode:
            self.blockers.append({"step":label,"exit":result.returncode,
                                  "stderr":result.stderr.decode(errors="replace")[:6000]})
            self.write()
            if required: raise RuntimeError(f"{label}: {result.stderr.decode(errors='replace')}")
            return None
        try: return json.loads(result.stdout)
        except ValueError: return True
    def write(self,extra=None):
        data={"schema":"tomo.pack12.architecture-workflow/1","cli_sha256":sha(self.cli),
              "fixture":"synthetic generic studio pavilion, not a real commissioned project",
              "processes":self.results,"blockers":self.blockers,
              "installed_windows":False,"interactive_authoring":False,"rhino_dependency_claim":False,
              "roadmap_5_pass":False}
        if extra:data.update(extra)
        self.json("receipt.json",data)
    def stage(self,label,commands):
        # Every real native authored command binds its own stable object and
        # layer, using the public production DocumentEdit transaction.
        groups={"01-structure":"S-Structure","02-wall-windows":"A-Envelope",
                "03-roof-stair-rail":"A-Roof-Access","04-curved-eave":"A-Eaves",
                "05-grid":"A-Grid"}
        if label in groups:
            name=groups[label]
            layer_id=uid(200+len(self.layer_ids))
            self.layer_ids[name]=layer_id
            layer={"id":layer_id,"name":name,"parent":None,"material":None,
                   "color":[100,140,180,0],"plot_color":[0,0,0,0],"plot_weight_mm":0.25,
                   "visible":True,"locked":False,"expanded":True}
            authored=[]
            for i,g in enumerate(commands):
                oid=uid(300+len(self.object_ids))
                self.object_ids[g["id"]]=oid
                authored.append({"type":"document_edit","edit":{
                    "kind":"create_on_new_layer" if i==0 else "create_on_layer",
                    "edit":{"layer":layer if i==0 else layer_id,"object_id":oid,"geometry":g}}})
            commands=authored
        src=self.json(f"{label}-commands.json",{"schema":"tomo.cli.kernel-batch/1",
                    "expected_revision":self.rev,"commands":commands})
        dst=self.root/f"{label}.json"
        args=["kernel","apply","--commands",src,"--checkpoint-out",dst]
        if self.cp:args+=["--checkpoint-in",self.cp]
        r=self.run(label,args,required=True)
        assert r["ok"] and r["base_revision"]==self.rev and r["command_count"]==len(commands),r
        self.cp=dst
        self.rev=r["revision"]
        return r

def main():
    parser=argparse.ArgumentParser()
    parser.add_argument("--cli",type=pathlib.Path,required=True)
    parser.add_argument("--out",type=pathlib.Path,required=True)
    parser.add_argument("--bench-dir",type=pathlib.Path,default=pathlib.Path(__file__).parent)
    args=parser.parse_args()
    w=Workflow(args.cli,args.out)
    sys.path.insert(0,str(args.bench_dir.resolve()))
    from pack5_stage6 import step_info
    # Start native physical geometry from an empty project. Grid curves and
    # curved eave are attached in explicit final stages, not silently omitted.
    # Internal structure: 8x6m pavilion, 3m level, 250mm slab, 4 columns.
    rows=[]
    def physical(cmd, cls, pre, profile, volume):
        rows.append({"id":cmd["id"],"class":cls,"predefined":pre,"profile":profile,"volume":volume})
        return cmd
    structural=[physical(box("floor-slab",(0,0,-250),(8000,6000,250)),"slab","BASESLAB","strict_default",12.)]
    for i,(x,y) in enumerate(((0,0),(7500,0),(0,5500),(7500,5500))):
        structural.append(physical(box(f"column-{i}",(x,y,0),(500,500,3000)),"column","COLUMN","strict_default",.75))
    structural.append(physical(box("beam-north",(0,5500,3000),(8000,500,500)),"beam","BEAM","strict_default",2.))
    w.stage("01-structure",structural)
    # Native rectangular wall with two through-opening loops; separate
    # glazing leaves fitted within the actual holes, not wall overlap.
    front=plane((.5,.25,0),(1.,0.,0.),(0.,0.,1.),(0.,-1.,0.))
    outer=rect(7.,3.)
    holes=[[(1.,1.),(2.5,1.),(2.5,2.5),(1.,2.5)],
           [(4.5,1.),(6.,1.),(6.,2.5),(4.5,2.5)]]
    wall=physical(prism("wall-south",front,outer,(0.,.25,0.),holes),"wall","STANDARD","planar_facets",4.125)
    glazing=[physical(box("window-a",(1500,300,1000),(1500,125,1500)),"window","WINDOW","strict_default",.28125),
             physical(box("window-b",(5000,300,1000),(1500,125,1500)),"window","WINDOW","strict_default",.28125)]
    w.stage("02-wall-windows",[wall,*glazing])
    # Shed-recess roof cross-section and a real stepped stair B-Rep, rather
    # than triangular display faceting or individual unattached tread cubes.
    rise=[(0.,0.),(2.,0.5),(4.,1.)]
    roof=physical(prism("shed-roof",plane((2.,0.,3.5),(1.,0.,0.),(0.,0.,1.),(0.,-1.,0.)),
                   [(0.,0.),(4.,1.),(4.,1.25),(0.,.25)], (0.,6.,0.)),
                   "roof","SHED_ROOF","planar_facets",6.)
    step_pts=[(0.,-.25),(1.,.25),(1.,.5),(.75,.5),(.75,.375),(.5,.375),(.5,.25),(.25,.25),(.25,.125),(0.,.125)]
    stair=physical(prism("stair-flight",plane((8.5,1.,0.),(1.,0.,0.),(0.,0.,1.),(0.,-1.,0.)),
                    step_pts,(0.,1.,0.)),"stair_flight","STRAIGHT","planar_facets",.3125)
    rail=physical(prism("stair-rail",plane((8.5,1.,.75),(1.,0.,0.),(0.,0.,1.),(0.,-1.,0.)),
                   [(0.,0.),(1.,.5),(1.,.625),(0.,.125)],(0.,.125,0.)),
                   "railing","GUARDRAIL","planar_facets",.015625)
    w.stage("03-roof-stair-rail",[roof,stair,rail])
    # Exact quarter-annulus aluminium curved eave, 2 concentric arcs and
    # 2 radial ends, extruded 250mm. Native arc masters, no polyline surrogate.
    eave={"type":"extrude_profile","id":"curved-eave",
          "profile":{"frame":plane(),"outer":[
             {"kind":"arc","center":[0.,0.],"radius":2.,"start_angle":0.,"sweep_angle":math.pi/2},
             {"kind":"line","start":[2.*math.cos(math.pi/2),2.],"end":[1.75*math.cos(math.pi/2),1.75]},
             {"kind":"arc","center":[0.,0.],"radius":1.75,"start_angle":math.pi/2,"sweep_angle":-math.pi/2},
             {"kind":"line","start":[1.75,0.],"end":[2.,0.]}],"holes":[]},"displacement":vec((0.,0.,.25))}
    physical(eave,"member","NOTDEFINED","analytic_sweep",math.pi*(4.-1.75**2)/16.)
    w.stage("04-curved-eave",[eave])
    # Actual native Move, not rewriting serialized body records.
    w.stage("04b-eave-place",[{"type":"move","body":"curved-eave","world_displacement":vec((2.,2.,3.75))}])
    # Full model with grid is source of native editing/artifact witnesses.
    model=w.cp
    model_rev=w.rev
    w.stage("05-grid",[
        *(line(f"grid-x{i}",(x,-1.,0.),(x,7.,0.)) for i,x in enumerate((0.,4.,8.))),
        *(line(f"grid-y{i}",(-1.,y,0.),(9.,y,0.)) for i,y in enumerate((0.,3.,6.))),
    ])
    full=w.cp
    full_rev=w.rev
    before=sha(full)
    # Explicit stable program bindings (physical slab volume and height, no
    # floor-area claim inferred from a solid's total surface area).
    bindings=lambda *ids:[{"native":{"kind":"entity","id":i}} for i in ids]
    brief=w.json("brief.json",{"schema":"tomo.program-brief/1","id":"pavilion-brief","title":"Generic studio pavilion",
                   "requirements":[
                       {"id":"slab","label":"Foundation material volume","metric":"volumeM3","target":{"min":12.,"max":12.},"bindings":bindings("floor-slab")},
                       {"id":"height","label":"Clear structural height","metric":"heightM","target":{"min":3.,"max":3.},"bindings":bindings("column-0","column-1","column-2","column-3")}],
                   "spaceRegistry":[]})
    p=w.run("program-brief",["program-brief",full,"--brief",brief,"--out",w.root/"brief-report"])
    # Native cold graph and quantities, before any exchange.
    boq=w.run("quantities",["boq",full,"--workbench","--format","json","--out",w.root/"quantity-report.json"])
    w.run("native-context",["kernel","context",full,"--expect-revision",full_rev])
    assert p and p["ok"] and all(r["status"]=="pass" for r in p["report"]["rows"]),p
    q=json.loads((w.root/"quantity-report.json").read_text())
    native_rows={r["entityId"]:r for r in q["rows"]}
    assert q["complete"] and len(native_rows)==len(rows)+6,q
    for r in rows:
        near(native_rows[r["id"]]["metrics"]["volume"]["value"],r["volume"])
        assert native_rows[r["id"]]["objectId"]==w.object_ids[r["id"]]
    near(q["totals"]["length"]["value"],54.)

    # Genuine exact exports from the same full model; if a strict carrier
    # rejects grid curves or curvature, keep the refusal. Never pretend the
    # explicitly scoped solid-only experiment is a full-model pass.
    out3=w.root/"pavilion.3dm"
    if w.run("3dm-full-export",["kernel","3dm-export",full,"--expect-revision",full_rev,"--version",8,"--out",out3]):
        cold=w.run("3dm-full-cold",["kernel","3dm-import",out3,"--checkpoint-out",w.root/"pavilion-3dm-cold.json"])
        assert cold and cold["document"]["objects"]==len(rows)+6 and cold["document"]["layers"]==5,cold
        assert set(cold["document"]["entity_ids"])==set(native_rows)
        w.run("3dm-cold-quantities",["boq",w.root/"pavilion-3dm-cold.json","--workbench","--format","json","--out",w.root/"3dm-cold-quantities.json"])
        cq=json.loads((w.root/"3dm-cold-quantities.json").read_text())
        for r in cq["rows"]:
            original=native_rows[r["entityId"]]
            assert r["objectId"]==original["objectId"],(r,original)
            for metric in ("volume","length","area"):
                a=r["metrics"][metric]["value"]; b=original["metrics"][metric]["value"]
                if a is not None: near(a,b)
                else: assert b is None
        if cold["document"]["source_omissions"]:
            w.blockers.append({"step":"3dm-archive","actualOmissions":cold["document"]["source_omissions"],
                               "reason":"Native objects/layers/IDs/quantities preserved, archive metadata omissions retained explicitly."})
    step=w.root/"pavilion.step"
    if w.run("step-full-export",["kernel","step",full,"--schema","ap242","--out",step]):
        w.run("step-strict-inspect",["inspect",step,"--json"])
    # IFC explicitly maps every physical part; grid is reference linework.
    # No pretend IfcOpeningElement if the producer does not carry approved
    # relation IDs; wall native topology actually carries the two holes.
    occ=[]
    profiles=[]
    for i,row in enumerate(rows,10):
        occ.append({"body_id":row["id"],"uuid":uid(i*2),"name":row["id"],"storey_id":"ground","containment_uuid":uid(i*2+1),
                    "class":row["class"],"predefined_type":row["predefined"],"object_type":None,"layer":{k:native_rows[row["id"]]["layer"][k] for k in ("id","name")},"material":None,"quantity":None})
        profiles.append({"body_id":row["id"],"profile":row["profile"]})
    mapping=w.json("ifc-mapping.json",{"schema":"tomo.ifc-exact-model-mapping/1","expected_revision":model_rev,
       "mapping":{"project":{"id":"project","uuid":uid(1),"name":"Generic pavilion"},
          "spatial":[{"id":"site","uuid":uid(2),"name":"Site","parent_id":"project","aggregation_uuid":uid(3),"kind":"site","world_frame":plane()},
                     {"id":"building","uuid":uid(4),"name":"Pavilion","parent_id":"site","aggregation_uuid":uid(5),"kind":"building","world_frame":plane()},
                     {"id":"ground","uuid":uid(6),"name":"Ground","parent_id":"building","aggregation_uuid":uid(7),"kind":"storey","world_frame":plane()}],
          "materials":[],"occurrences":occ,"assemblies":[]},"profiles":profiles,"openings":[]})
    w.run("step-physical-export",["kernel","step",model,"--schema","ap242","--out",w.root/"pavilion-physical.step"])
    # CLI supports one exact STEP body at a time. Explicit per-body scope
    # is used only to identify the actual remaining unsupported geometries.
    for row in rows:
        path=w.root/f"step-{row['id']}.step"
        if w.run(f"step-{row['id']}",["kernel","step",model,"--schema","ap242","--body-id",row["id"],"--out",path]):
            # Native ImportStep invokes the strict exact reader, not the
            # generic inspect legacy mesh auto-detection shell.
            cp=w.root/f"step-{row['id']}-cold.json"
            batch=w.json(f"step-{row['id']}-cold-command.json",{"schema":"tomo.cli.kernel-batch/1","expected_revision":0,
                "commands":[{"type":"import_step","text":path.read_text()}]})
            r=w.run(f"step-{row['id']}-native-cold",["kernel","apply","--commands",batch,"--checkpoint-out",cp])
            if r:
                assert r["body_count"]==1,r
                q=w.run(f"step-{row['id']}-cold-quantity",["boq",cp,"--workbench","--format","json"])
                assert q["complete"] and q["leafCount"]==1,q
                near(q["totals"]["volume"]["value"],row["volume"])
                info=step_info(path)
                assert info["validSolids"]==1,info
                near(info["solidVolumesM3"][0],row["volume"])
                w.json(f"step-{row['id']}-ocp.json",info)

    ifc=w.root/"pavilion-physical.ifc"
    if w.run("ifc-physical-export",["ifc","export-model",model,"--mapping",mapping,"--out",ifc]):
        lint=w.run("ifc-physical-lint",["lint-ifc",ifc,"--json"])
        assert lint and lint["status"]=="verified" and not lint["issues"],lint
        assert len(lint["products"])==len(rows),lint
        lp={r["name"]:r for r in lint["products"]}
        for r in rows:near(lp[r["id"]]["geometry"]["volume_m3"],r["volume"])

        bundle=w.root/"pavilion-factorized.json"
        if w.run("ifc-physical-cold",["ifc","import-factorized",ifc,"--out",bundle]):
            cold=w.run("ifc-cold-checkpoint",["ifc","factorized-checkpoint",bundle,"--out",w.root/"pavilion-ifc-cold.json"])
            assert cold["native_checkpoint_cold_verified"]
            q=w.run("ifc-cold-quantities",["boq",w.root/"pavilion-ifc-cold.json","--workbench","--format","json"])
            assert q["complete"] and q["leafCount"]==len(rows),q
            qr={r["rootName"]:r for r in q["rows"]}
            assert set(qr)==set(lp)
            for r in rows:
                near(qr[r["id"]]["metrics"]["volume"]["value"],r["volume"])
                for a,b in zip(qr[r["id"]]["metrics"]["centroid"],native_rows[r["id"]]["metrics"]["centroid"]):near(a,b)
                assert qr[r["id"]]["layer"]["name"]==native_rows[r["id"]]["layer"]["name"],(qr[r["id"]],native_rows[r["id"]])

        # Independent ordinary strict IFC import is a separate actual
        # route; it may retain native geometry + IFC layer metadata in the
        # bundle even if the factorized graph route refuses styled layers.
        direct=w.root/"pavilion-direct-ifc.json"
        if w.run("ifc-direct-cold",["ifc","import",ifc,"--out",direct]):
            cp=w.root/"pavilion-direct-ifc-cold.json"
            d=w.run("ifc-direct-checkpoint",["ifc","checkpoint",direct,"--out",cp])
            assert d and d["geometry_only_extraction"] and d["semantic_metadata_remains_in_original_bundle"]
            q=w.run("ifc-direct-cold-quantities",["boq",cp,"--workbench","--format","json"])
            assert q["complete"] and q["leafCount"]==len(rows),q
            original=json.loads(direct.read_text())
            occ={r["name"]:r for r in original["model"]["occurrences"]}
            qr={r["entityId"]:r for r in q["rows"]}
            assert set(occ)==set(lp)
            for r in rows:
                n=occ[r["id"]]
                assert n["layer"]["name"]==native_rows[r["id"]]["layer"]["name"]
                m=qr[n["body_id"]]["metrics"]
                near(m["volume"]["value"],r["volume"])
                for a,b in zip(m["centroid"],native_rows[r["id"]]["metrics"]["centroid"]):near(a,b)
            w.run("ifc-direct-checkpoint-verify",["ifc","verify-checkpoint",direct,"--checkpoint",cp])
    for view in ("top","front","right"):
        for fmt in ("svg","dxf"):
            w.run(f"make2d-{view}-{fmt}",["make2d-exact",full,"--view",view,"--out",w.root/f"{view}.{fmt}"])
    # Native command-line drawing path does not currently publish exact PDF;
    # the installed production workbench needs to open this same source and
    # independently exercise ExportPDF/Make2DDXF (not SVG conversion).
    w.blockers.append({"step":"interactive-pdf","reason":"Requires real workbench ExportPDF on this checkpoint and independent vector PDF/DXF verification."})
    for view in ("top","front","right"):
        for fmt in ("svg","dxf"):
            w.run(f"make2d-physical-{view}-{fmt}",["make2d-exact",model,"--view",view,"--out",w.root/f"physical-{view}.{fmt}"])
    assert sha(full)==before,"read-only/export changed original checkpoint"
    w.write({"source_checkpoint":full.name,"source_revision":full_rev,"source_sha256":before,
             "physical_scope_checkpoint":model.name,"physical_scope_sha256":sha(model),"physical_scope_revision":model_rev,
             "expected_parts":rows,"grid_curve_count":6,
             "artifact_hashes":{p.name:sha(p) for p in w.root.iterdir() if p.is_file() and p.suffix in (".3dm",".ifc",".step",".svg",".dxf",".pdf")}})
    return 2 if w.blockers else 0
if __name__=="__main__":
    sys.exit(main())
