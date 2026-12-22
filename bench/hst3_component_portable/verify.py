#!/usr/bin/env python3
"""Real native cold archives/STEP and independent FreeCAD geometry readback."""
import argparse, hashlib, json, math, pathlib, subprocess
import FreeCAD as App, Part
p=argparse.ArgumentParser()
p.add_argument("--cli", required=True, type=pathlib.Path)
p.add_argument("--packet", required=True, type=pathlib.Path)
p.add_argument("--out", required=True, type=pathlib.Path)
a=p.parse_args()
cli=a.cli.resolve()
assert not a.out.exists()
a.out.mkdir()
def sha(b): return hashlib.sha256(b).hexdigest()
def call(*v): return json.loads(subprocess.run([str(cli),*map(str,v)],capture_output=True,check=True).stdout)
packet=json.loads(a.packet.read_bytes())
archive={}
checkpoints={}
for name in ("seed","opening","grid","undo","redo"):
    path=a.out/f"{name}.component.json"
    path.write_text(packet[name],encoding="utf-8")
    archive[name]=call("kernel","component-session","status",path)
    assert not archive[name]["live_authoring_authorized"]
    assert archive[name]["branching_allowed"] and not archive[name]["authoritative_head"]
    cp=a.out/f"{name}.native.json"
    extract=call("kernel","component-session","extract",path,cp)
    assert extract["extracted_native_only"] and not extract["component_bindings_persisted_in_output"]
    checkpoints[name]=cp
assert [archive[n]["revision"] for n in archive]==[2,3,4,5,6]
assert [archive[n]["epoch"] for n in archive]==[0,1,2,3,4]
assert all(archive[n]["bindings"]==archive["seed"]["bindings"] and archive[n]["grids"]==archive["seed"]["grids"] for n in archive)
def bodies(path):
    cp=json.loads(path.read_bytes())
    return {json.loads(cp["snapshots"][i]["archive"])["id"]:cp["snapshots"][i]["archive"] for i in cp["current"]}
b={name:bodies(path) for name,path in checkpoints.items()}
assert b["seed"].keys()==b["grid"].keys()=={"W0",*(f"C{i}" for i in range(15))}
assert all(b["seed"][f"C{i}"]==b["opening"][f"C{i}"] for i in range(15))
assert b["opening"]["W0"]==b["grid"]["W0"] and b["undo"]==b["opening"] and b["redo"]==b["grid"]
assert b["seed"]["W0"]!=b["opening"]["W0"]
def mm(x):
    n=round(x*1000);assert n/1000==x
    return n
grid=[]
step_refused=[]
for phase,dx,dy in (("seed",0,0),("grid",1000,2000)):
    for i in range(15):
        body=json.loads(b[phase][f"C{i}"])
        origin=body["placement"]["origin"]
        x,y,z=mm(origin["x"]),mm(origin["y"]),mm(origin["z"])
        assert (x,y,z)==(20000+8000*(i%5)+dx,6000*(i//5)+dy,0)
        for schema in ("ap214","ap242"):
            target=a.out/f"{phase}-C{i}-{schema}.step"
            answer=subprocess.run([str(cli),"kernel","step",str(checkpoints[phase]),"--body-id",f"C{i}","--schema",schema,"--out",str(target)],capture_output=True)
            if answer.returncode:
                assert not target.exists()
                step_refused.append({"phase":phase,"body":f"C{i}","schema":schema,"stderr":answer.stderr.decode()})
                continue
            shape=Part.read(str(target))
            solid,=shape.Solids
            assert solid.isClosed() and solid.isValid()
            assert math.isclose(solid.Volume/1e9,0.9,abs_tol=1e-9)
            box=solid.BoundBox
            for actual,expected in zip((box.XMin,box.XMax,box.YMin,box.YMax,box.ZMin,box.ZMax),(x,x+500,y,y+500,0,3600)):
                assert abs(actual-expected)<1e-5
            for point,want in [((x+250,y+250,1800),True),((x-1,y+250,1800),False),((x+250,y+250,-1),False)]:
                assert solid.isInside(App.Vector(*point),1e-6,False)==want
            grid.append({"phase":phase,"body":f"C{i}","schema":schema,"closed":True,"volume_m3":solid.Volume/1e9,"material_probes":3,"sha256":sha(target.read_bytes())})
# Original real wall: independent canonical planar face reconstruction,
# explicitly not a claim of STEP readback. Preserve real STEP refusal if any.
wall=[]
for phase,lo,hi in (("seed",1200,2700),("opening",1800,3300)):
    w=json.loads(b[phase]["W0"])
    vertices={v["id"]:tuple(mm(v["position"][k]) for k in "xyz") for v in w["vertices"]}
    edges={e["id"]:e for e in w["edges"]};coedges={c["id"]:c for c in w["coedges"]};loops={l["id"]:l for l in w["loops"]}
    assert (len(vertices),len(edges),len(coedges),len(w["faces"]))==(16,24,48,10)
    faces=[]
    for f in w["faces"]:
        assert f["surface"]["kind"]=="plane"
        wires=[]
        for rid in [f["outer_loop"],*f["inner_loops"]]:
            seq=[]
            for cid in loops[rid]["coedges"]:
                c=coedges[cid];e=edges[c["edge"]]
                assert coedges[c["twin"]]["twin"]==cid
                seq.append((vertices[e["start"]],vertices[e["end"]]) if c["orientation"]=="forward" else (vertices[e["end"]],vertices[e["start"]]))
            assert all(seq[i][1]==seq[(i+1)%len(seq)][0] for i in range(len(seq)))
            pts=[App.Vector(*edge[0]) for edge in seq]
            wires.append(Part.makePolygon(pts+[pts[0]]))
        face=Part.Face(wires);assert face.isValid();faces.append(face)
    shell=Part.makeShell(faces);assert shell.isClosed() and shell.isValid()
    solid=Part.makeSolid(shell);assert solid.isClosed() and solid.isValid()
    assert math.isclose(abs(solid.Volume)/1e9,5.31,abs_tol=1e-9)
    if solid.Volume<0:solid.reverse()
    total=0
    for y in (1,100,199):
        for x in (500,1500,2250,3000,5000):
            for z in (800,1500,2500):
                assert solid.isInside(App.Vector(x,y,z),1e-6,False)==(not(lo<x<hi and 900<z<2400))
                total+=1
    wall.append({"phase":phase,"scope":"native planar archive reconstruction, not STEP","volume_m3":solid.Volume/1e9,"area_m2":solid.Area/1e6,"material_probes":total})
    for schema in ("ap214","ap242"):
        target=a.out/f"{phase}-W0-{schema}.step"
        answer=subprocess.run([str(cli),"kernel","step",str(checkpoints[phase]),"--body-id","W0","--schema",schema,"--out",str(target)],capture_output=True)
        if answer.returncode:
            assert not target.exists()
            step_refused.append({"phase":phase,"body":"W0","schema":schema,"stderr":answer.stderr.decode()})
        else:
            shape=Part.read(str(target));solid,=shape.Solids;assert solid.isClosed() and solid.isValid()
            wall[-1][schema]={"step_closed":True,"sha256":sha(target.read_bytes())}
print(json.dumps({"cli_sha256":sha(cli.read_bytes()),"packet_sha256":sha(a.packet.read_bytes()),
    "reader":"FreeCAD "+".".join(App.Version()[:3]),"scope":"isolated native component archives, no shared head or live UI",
    "stable_identity_count":16,"actual_native_checkpoints":5,"grid_step_cases":grid,"wall_archive_cases":wall,"step_refusals":step_refused},indent=2))
# Fail grid certification instead of treating a typed refusal as complete.
assert len(grid)==60
