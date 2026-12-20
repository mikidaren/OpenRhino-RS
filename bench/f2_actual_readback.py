#!/usr/bin/env python3
"""Independent acceptance for F2 *actual* authored TOMO outputs, not generator.

Use explicit artifact paths. This script cannot claim kernel or Windows/WASM
success; it verifies geometry/lineage/drawing witnesses from supplied outputs.
"""
from argparse import ArgumentParser
from collections import Counter
from decimal import Decimal as D
from fractions import Fraction
import hashlib, json, math, re, sys
from pathlib import Path
import xml.etree.ElementTree as ET

VOL_KERNEL_TOL = 1e-9
VOL_EXTERNAL_TOL = 1e-5
ENDPOINT_TOL_M = 1e-9
ROOF_V = 704/9
AP = {"ap214":"AUTOMOTIVE_DESIGN",
      "ap242":"AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF"}
KINDS = ("shell","face","loop","coedge","edge","vertex")

def need(ok, msg):
    if not ok: raise ValueError(msg)

def load(path):
    return json.loads(Path(path).read_bytes())

def digest(path): return hashlib.sha256(Path(path).read_bytes()).hexdigest()

def close(actual, expected, tol, label):
    need(isinstance(actual,(int,float)) and type(actual) != bool and math.isfinite(actual)
         and abs(actual-expected) <= tol, f"{label}: expected {expected} ±{tol}, got {actual}")

def matching_volumes(actual, expected, tol, label):
    need(len(actual)==len(expected), f"{label}: wrong solid count {len(actual)}")
    for a,b in zip(sorted(actual),sorted(expected)): close(a,b,tol,label)

def case(label):
    cases={}
    for tool, i, tv, lower in [("prism",409/18,40.,8.), ("cylinder",4489*math.pi/1536,5*math.pi,math.pi)]:
        for op, volumes in [("i",[i]),("d",[ROOF_V-i]),("u",[ROOF_V+tv-i]),("reverse-d",[lower,tv-i-lower])]:
            # roof-only, shared, lower-tool-only, upper-tool-only, outside
            masks={"i":[False,True,False,False,False],"d":[True,False,False,False,False],
                   "u":[True,True,True,True,False],"reverse-d":[False,False,True,True,False]}
            cases[f"{tool}-{op}"]=(tool,op,volumes,masks[op])
    # Current bounded common-base prism family: z=[0,8], not z=[-1,4].
    # Roof floor is z=0; volume integral unchanged, but U/tool-only probes differ.
    i=409/18
    cases.update({
        "common-prism-i":("prism","i",[i],[False,True,False,False,False]),
        "common-prism-d":("prism","d",[ROOF_V-i],[True,False,False,False,False]),
        "common-prism-u":("prism","u",[ROOF_V+64-i],[True,True,False,True,False]),
    })
    if label in ("common-prism-i-reverse","common-prism-u-reverse"): label=label.removesuffix("-reverse")
    return cases[label]

def solid_files(paths, schema, label, freecad_lib):
    if freecad_lib: sys.path.insert(0,str(Path(freecad_lib).resolve(strict=True)))
    from FreeCAD import Vector, Version
    import Part
    tool,op,expected,probes_expected=case(label)
    reports=[]; solids=[]; all_faces=Counter()
    for path in paths:
        raw=Path(path).read_text(encoding="ascii")
        # STEP structural checks independent of receipt, geometric checks below.
        header=re.sub(r"/\*.*?\*/"," ",raw,flags=re.S).partition("DATA;")[0]
        schema_actual=re.search(r"(?m)^FILE_SCHEMA\s*\(\s*\('([A-Z0-9_]+)'\)\s*\)\s*;",header)
        need(schema_actual and schema_actual.group(1)==AP[schema], f"{path}: wrong STEP schema")
        clean=re.sub(r"'(?:''|[^'])*'|/\*.*?\*/"," ",raw,flags=re.S)
        need("ISO-10303-21;" in clean and "END-ISO-10303-21;" in clean, f"{path}: not complete Part 21")
        need(not re.search(r"\b(?:FACETED_BREP|TRIANGULATED_[A-Z0-9_]+|TESSELLATED_[A-Z0-9_]+)\s*\(",clean),
             f"{path}: faceted/tessellated carrier forbidden")
        shape=Part.read(str(path))
        need(shape.isValid() and shape.Solids, f"{path}: invalid/empty STEP")
        # All visible topological handles must belong to the admitted solids;
        # reject additional orphan sheet/wire geometry.
        for attr in ("Shells","Faces","Edges","Vertexes"):
            need(len(getattr(shape,attr))==sum(len(getattr(s,attr)) for s in shape.Solids),
                 f"{path}: orphan/duplicate geometry in {attr}")
        for s in shape.Solids:
            need(s.isValid() and s.isClosed() and len(s.Shells)==1, f"{path}: not one valid closed shell")
            counts=Counter(f.Surface.TypeId for f in s.Faces)
            all_faces.update(counts)
            reports.append({"file":Path(path).name,"sha256":digest(path),"volume_m3":s.Volume*1e-9,
               "surface_types":dict(counts),"vertices":len(s.Vertexes),"edges":len(s.Edges),"faces":len(s.Faces)})
            solids.append(s)
    matching_volumes([s.Volume*1e-9 for s in solids],expected,VOL_EXTERNAL_TOL,schema)
    need(all_faces["Part::GeomBSplineSurface"]>=1, "missing true spline support")
    if tool=="cylinder": need(all_faces["Part::GeomCylinder"]>=1, "missing analytic cylinder support")
    # Probe deep material/outside points; don't use a tolerance-boundary point.
    points=[(1,2,1),(4,2,1),(4,2,-.5),(4,2,7. if label.startswith("common-prism-") else 3.5),(12,12,12)]
    probe_results=[any(s.isInside(Vector(*(1000*v for v in p)),1e-4,True) for s in solids) for p in points]
    need(probe_results==probes_expected, f"{schema}: operation material probes differ {probe_results}")
    return {"reader":f"FreeCAD {'.'.join(Version()[:3])}","schema":schema,"solids":reports,
            "probe_points_m":points,"probe_inside":probe_results}

def ref(x):
    need(set(x)=={"body","entity"} and set(x["entity"])=={"kind","id"},"malformed topology ref")
    return (x["body"],x["entity"]["kind"],x["entity"]["id"])

def keys(body):
    need(body["schema"]=="tomo.brep/2","nonexact snapshot body")
    owner=body["id"]
    ans={(owner,"body",owner)}
    for name in KINDS:
        for e in body["vertices" if name=="vertex" else name+"s"]:
            new=(owner,name,e["id"])
            need(new not in ans,f"duplicate topology id {new}")
            ans.add(new)
    return ans

def final_bodies(doc):
    rows=[]
    for i in doc["current"]:
        sn=doc["snapshots"][i]
        if sn["kind"]=="body": rows.append(json.loads(sn["archive"]))
    return rows

def native_topology(body, expected_chi):
    shells=body["shells"]
    need(len(shells)==1 and shells[0]["kind"]=="outer","native result is not one outer shell")
    fs={f["id"]:f for f in body["faces"]}; loops={l["id"]:l for l in body["loops"]}
    ces={c["id"]:c for c in body["coedges"]}; edges={e["id"]:e for e in body["edges"]}
    need(set(shells[0]["faces"])==set(fs),"orphan or omitted face")
    all_rings=[r for f in fs.values() for r in [f["outer_loop"],*f["inner_loops"]]]
    need(None not in all_rings and len(set(all_rings))==len(all_rings) and set(all_rings)==set(loops),"orphan/duplicate ring")
    all_ce=[c for l in loops.values() for c in l["coedges"]]
    need(len(set(all_ce))==len(all_ce) and set(all_ce)==set(ces),"orphan/duplicate coedge")
    used=Counter(c["edge"] for c in ces.values())
    need(set(used)==set(edges) and all(v==2 for v in used.values()),"edge not shared by exactly two coedges")
    for cid,c in ces.items():
        twin=ces.get(c["twin"])
        need(twin is not None and c["twin"]!=cid and twin["twin"]==cid and twin["edge"]==c["edge"] and
           twin["orientation"]!=c["orientation"],"missing reciprocal opposite twin")
    vertices={v for e in edges.values() for v in (e["start"],e["end"])}
    need(vertices=={v["id"] for v in body["vertices"]},"orphan vertex")
    chi=len(vertices)-len(edges)+sum(1-len(f["inner_loops"]) for f in fs.values())
    need(chi==expected_chi,f"native Euler characteristic {chi} != {expected_chi}")
    return {"body_id":body["id"],"euler_characteristic":chi,"vertices":len(vertices),
       "edges":len(edges),"faces":len(fs),"free_edges":0}

def inspect_lineage(path,label,roof_id,tool_id):
    doc=load(path); need(doc["cursor"]==len(doc["edits"]),"checkpoint must be at latest edit")
    edit=doc["edits"][-1]; e=edit["evolution"]
    need(isinstance(e,dict) and set(e)=={"preserved","split","merged","created","deleted"},
         "last edit must supply full topology evolution")
    def bodies(side):
        result=[]
        for record in edit["records"]:
            i=record[side]
            if i is not None:
                sn=doc["snapshots"][i]
                need(sn["kind"]=="body","nonexact record in Boolean edit")
                b=json.loads(sn["archive"]);need(b["id"]==record["id"],"record owner mismatch")
                result.append(b)
        return result
    before,after=bodies("before"),bodies("after")
    need({b["id"] for b in before}=={roof_id,tool_id},"last edit must own both authored operands")
    need(len(after)==len(case(label)[2]),"wrong native result body count")
    expected_chi=0 if case(label)[1]=="d" else 2
    topo=[native_topology(b,expected_chi) for b in after]
    need({b["id"] for b in final_bodies(doc)}=={b["id"] for b in after},"unexpected output body outside final edit")
    original=set().union(*(keys(b) for b in before)); output=set().union(*(keys(b) for b in after))
    seen_src=set(); seen_dst=set(); face_owners=Counter()
    def grouped(srcs,dsts):
        for src in srcs:
            q=ref(src);need(q in original and q not in seen_src,f"stale/duplicate source {q}");seen_src.add(q)
        for dst in dsts:
            q=ref(dst);need(q in output and q not in seen_dst,f"stale/duplicate result {q}");seen_dst.add(q)
        if srcs and dsts:
            need(len({ref(x)[1] for x in srcs+dsts})==1,"topology lineage kind mismatch")
            if ref(dsts[0])[1]=="face":
                for b in {ref(x)[0] for x in srcs}: face_owners[b]+=len(dsts)
    for r in e["preserved"]: grouped([r["from"]],[r["to"]])
    for r in e["split"]:
        need(len(r["into"])>=2,"split needs at least two results");grouped([r["from"]],r["into"])
    for r in e["merged"]:
        need(len(r["from"])>=2,"merge needs at least two sources");grouped(r["from"],[r["into"]])
    for r in e["created"]: grouped([],[r])
    for r in e["deleted"]: grouped([r],[])
    need(seen_src==original and seen_dst==output,"incomplete source/result topology partition")
    need(not any(ref(c)[1]=="face" for c in e["created"]),"new boundary support face lacks source lineage")
    need(face_owners[roof_id]>0 and face_owners[tool_id]>0,"one operand has no surviving face support lineage")
    return {"checkpoint_sha256":digest(path),"source_topology":dict(Counter(x[1] for x in original)),
       "result_topology":dict(Counter(x[1] for x in output)),
       "evolution_rows":{kind:len(e[kind]) for kind in e},"mapped_face_targets_by_source_body":dict(face_owners),
       "result_body_ids":sorted(b["id"] for b in after),"native_topology":topo}

def verify_takeoff(path,label,lineage):
    d=load(path); need(d["schema"]=="tomo.takeoff/1","not native exact takeoff")
    rows=d["rows"]; need(all(r["is_solid"] is True for r in rows),"native non-solid result")
    need(sorted(r["entity_id"] for r in rows)==lineage["result_body_ids"],"quantity rows not final result bodies")
    matching_volumes([r["volume_m3"] for r in rows],case(label)[2],VOL_KERNEL_TOL,"native exact volume")
    return {"takeoff_sha256":digest(path),"rows":[{"body_id":r["entity_id"],"volume_m3":r["volume_m3"]} for r in rows],
            "quantity_complete":d["complete"]}

def line_key(vis, coords):
    need(vis in ("visible","hidden"),"unknown drawing layer")
    n=list(map(lambda x:D(str(x)),coords))
    need(len(n)==4 and all(x.is_finite() for x in n),"nonfinite drawing coordinate")
    a,b=sorted((tuple(n[:2]),tuple(n[2:])))
    need(a!=b,"zero-length vector stroke")
    return vis,*a,*b

def svg_lines(path):
    t=lambda name:"{http://www.w3.org/2000/svg}"+name
    root=ET.parse(path).getroot(); need(root.tag==t("svg"),"not SVG")
    out=[]
    for name,vis in [("Make2D_Visible","visible"),("Make2D_Hidden","hidden")]:
        groups=root.findall(".//"+t("g")+f"[@id='{name}']")
        need(len(groups)==1,"missing/duplicate SVG visibility group")
        group=groups[0]
        need(("stroke-dasharray" in group.attrib)==(vis=="hidden"),"wrong SVG visibility dash style")
        for el in group:
            need(el.tag==t("line") and "transform" not in el.attrib,"expected exact source line drawing only")
            out.append(line_key(vis,[el.attrib[k] for k in ("x1","y1","x2","y2")]))
    need(len(root.findall(".//"+t("line")))==len(out),"unlayered SVG line")
    need(not any(root.findall(".//"+t(k)) for k in ("path","image","polygon","polyline")), "unexpected SVG approximation primitive")
    dims=list(map(D,root.attrib["viewBox"].split()))
    for key,span in zip(("width","height"),dims[2:]):
        size=root.attrib[key]
        need(size.endswith("mm") and abs(D(size[:-2])-1000*span)<=D("1e-9"),"SVG wrong physical scale")
    return out

def dxf_lines(path):
    raw=Path(path).read_text(encoding="ascii").splitlines()
    need(len(raw)%2==0,"malformed DXF group pairs")
    pairs=[(int(raw[i]),raw[i+1].strip()) for i in range(0,len(raw),2)]
    n=pairs.index((9,"$INSUNITS"))
    need(pairs[n+1]==(70,"6"),"DXF units not metre")
    # Confirm the hidden layer actually references a non-continuous linetype.
    layers={}
    for i,p in enumerate(pairs):
        if p==(0,"LAYER"):
            j=i+1
            while j<len(pairs) and pairs[j][0]!=0: j+=1
            row=dict(pairs[i+1:j]); layers[row[2]]=row[6]
    need(layers.get("Make2D_Visible","").upper()=="CONTINUOUS","DXF bad visible linetype")
    need(layers.get("Make2D_Hidden","").upper() not in ("","CONTINUOUS"),"DXF missing hidden linetype")
    i=pairs.index((2,"ENTITIES"))+1; out=[]
    while i<len(pairs) and pairs[i]!=(0,"ENDSEC"):
        need(pairs[i]==(0,"LINE"),"DXF projected trace expected LINE entities")
        j=i+1
        while j<len(pairs) and pairs[j][0]!=0:j+=1
        row=dict(pairs[i+1:j]); layer={"Make2D_Visible":"visible","Make2D_Hidden":"hidden"}.get(row[8])
        need(layer is not None and D(row.get(30,"0"))==0 and D(row.get(31,"0"))==0,"DXF line has wrong layer/depth")
        out.append(line_key(layer,[row[k] for k in (10,20,11,21)]))
        i=j
    need(i<len(pairs),"DXF entities missing ENDSEC")
    return out

def verify_hlr(o):
    d=load(o.packet)
    need(d["ok"] is True and d["command"]=="make2d-exact" and d["view"]=="top"
         and d["model_length_unit"]=="metre" and d["chart"]["axis_length_squared"]==[1,1,1],"wrong exact HLR context")
    if o.case=="roof":
        x0,x1,y0,y1,z=-4,12,2,2,2.75; cuts=[-4,2,4,6,8,12]
    elif o.case=="roof-diagonal":
        x0,x1,y0,y1,z=-4,12,-2,6,41/16; cuts=[-4,2,4,6,8,12]
    elif o.case=="roof-four":
        x0,x1,y0,y1,z=-4,12,-2,6,10+105/256; cuts=[-4,1,2,3,5,6,7,12]
    else: x0,x1,y0,y1,z=-8,8,0,0,3; cuts=[-8,-4,2,4,6,8]
    y_at=lambda x:y0+(x-x0)*(y1-y0)/(x1-x0)
    masks=([set(),{o.curved_id},{o.curved_id,o.plane_id},{o.plane_id},{o.curved_id,o.plane_id},{o.curved_id},set()]
          if o.case=="roof-four" else [set(),{o.curved_id},{o.curved_id,o.plane_id},{o.plane_id},set()])
    natural_masks=list(masks)
    rows=[e for e in d["edges"] if e["source"]["body_id"]==o.trace_id and e["source"]["edge_id"]==o.trace_edge]
    need(len(rows)==1,"expected exactly one authored trace master")
    e=rows[0]; need(e["curve"]["kind"]=="line" and e["domain"]=={"min":0.,"max":1.},"wrong trace master/domain")
    start,end=e["curve"]["start"],e["curve"]["end"]
    forward=start==[x0,y0,z] and end==[x1,y1,z]
    reverse=start==[x1,y1,z] and end==[x0,y0,z]
    need(forward or reverse,"projected trace master does not match authored oracle")
    # Face/source IDs must exist in the actual checkpoint, not self-asserted strings.
    bodies={b["id"]:b for b in final_bodies(load(o.checkpoint))}
    need(all(k in bodies for k in (o.trace_id,o.curved_id,o.plane_id)),"source/occluder body absent")
    need(any(edge["id"]==o.trace_edge for edge in bodies[o.trace_id]["edges"]),"trace edge ID absent")
    faces={(b["id"],f["id"]):f["surface"]["kind"] for b in bodies.values() for f in b["faces"]}
    params=[(x-x0)/(x1-x0) for x in cuts]
    if reverse: params=[1-t for t in params[::-1]]; masks=masks[::-1]
    need(len(e["spans"])==len(masks),"wrong number of trace intervals")
    for k,(span,a,b,owners) in enumerate(zip(e["spans"],params,params[1:],masks)):
        need(span["domain"]=={"min":a,"max":b},f"wrong exact parameter span {k}")
        need(span["visibility"]==("hidden" if owners else "visible"),"visibility mismatch")
        refs=[(r["body_id"],r["face_id"]) for r in span["occluders"]]
        need(len(refs)==len(owners) and {p[0] for p in refs}==owners,"owner set/cardinality mismatch")
        for owner,fid in refs:
            need((owner,fid) in faces,"stale HLR occluder face ref")
            kind=("nurbs_surface" if o.case.startswith("roof") else "sphere") if owner==o.curved_id else "plane"
            need(faces[(owner,fid)]==kind,"occluder face support does not match geometry oracle")
    expected=[line_key(vis,[a,y_at(a),b,y_at(b)]) for vis,a,b in zip(["hidden" if m else "visible" for m in natural_masks],cuts,cuts[1:])]
    svg,dxf=svg_lines(o.svg),dxf_lines(o.dxf)
    need(Counter(svg)==Counter(dxf),"SVG and DXF layer/endpoints differ")
    # A thin open trace body may have other boundary edges. Compare every
    # stroke on the selected master support; retain all other line rows and
    # cross-check their equality between formats.
    on_master=lambda x,y:(y-D(y0))*D(x1-x0)==(x-D(x0))*D(y1-y0)
    target=[x for x in svg if on_master(x[1],x[2]) and on_master(x[3],x[4])]
    need(len(target)==len(expected),"missing/duplicate/extra strokes on trace master")
    err=0.
    for got,want in zip(sorted(target),sorted(expected)):
        need(got[0]==want[0],"wrong vector visibility layer")
        err=max(err,*(float(abs(a-b)) for a,b in zip(got[1:],want[1:])))
    need(err<=ENDPOINT_TOL_M,f"projected endpoint error {err} > {ENDPOINT_TOL_M}")
    need(d["visible_spans"]+d["hidden_spans"]==sum(len(edge["spans"]) for edge in d["edges"]),"packet visibility counts inconsistent")
    return {"case":o.case,"packet_sha256":digest(o.packet),"checkpoint_sha256":digest(o.checkpoint),
      "svg_sha256":digest(o.svg),"dxf_sha256":digest(o.dxf),"owner_counts":[len(s["occluders"]) for s in e["spans"]],
      "trace_intervals":len(masks),"native_total_line_strokes":len(svg),"trace_endpoint_max_error_m":err}

def main():
    p=ArgumentParser(description=__doc__)
    sub=p.add_subparsers(dest="mode",required=True)
    s=sub.add_parser("solid")
    s.add_argument("case",choices=[f"{tool}-{op}" for tool in ("prism","cylinder") for op in ("i","d","u","reverse-d")]+["common-prism-i","common-prism-d","common-prism-u","common-prism-i-reverse","common-prism-u-reverse"])
    for arg in ("ap214","ap242"): s.add_argument("--"+arg,nargs="+",required=True,type=Path)
    for arg in ("checkpoint","takeoff"): s.add_argument("--"+arg,required=True,type=Path)
    s.add_argument("--freecad-lib",type=Path)
    s.add_argument("--roof-id",required=True);s.add_argument("--tool-id",required=True)
    h=sub.add_parser("hlr")
    h.add_argument("case",choices=["roof","roof-diagonal","roof-four","sphere"])
    for arg in ("packet","checkpoint","svg","dxf"):h.add_argument("--"+arg,required=True,type=Path)
    for arg in ("curved-id","plane-id","trace-id","trace-edge"):h.add_argument("--"+arg,required=True)
    o=p.parse_args()
    if o.mode=="solid":
        lineage=inspect_lineage(o.checkpoint,o.case,o.roof_id,o.tool_id)
        result={"case":o.case,"lineage":lineage,"native":verify_takeoff(o.takeoff,o.case,lineage),
          "ap214":solid_files(o.ap214,"ap214",o.case,o.freecad_lib),
          "ap242":solid_files(o.ap242,"ap242",o.case,o.freecad_lib)}
    else: result=verify_hlr(o)
    print(json.dumps({"accepted":True,**result},allow_nan=False,indent=2))

if __name__=="__main__":
    try:main()
    except (ValueError,KeyError,TypeError,OSError,IndexError) as err:
        print(f"NOT ACCEPTED: {err}",file=sys.stderr);sys.exit(1)
