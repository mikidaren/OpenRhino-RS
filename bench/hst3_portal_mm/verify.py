#!/usr/bin/env python3
"""Actual original whole-mm planar portal independent STEP roundtrip."""
import argparse,hashlib,json,math,pathlib,subprocess
import FreeCAD as App,Part
p=argparse.ArgumentParser();p.add_argument("--cli",required=True,type=pathlib.Path);p.add_argument("--before",required=True,type=pathlib.Path);p.add_argument("--after",required=True,type=pathlib.Path);p.add_argument("--out",required=True,type=pathlib.Path);a=p.parse_args()
cli=a.cli.resolve();assert not a.out.exists();a.out.mkdir()
def sha(b):return hashlib.sha256(b).hexdigest()
def run(*args):return json.loads(subprocess.run([str(cli),*map(str,args)],capture_output=True,check=True).stdout)
def archive(cp,id):
    c=json.loads(cp.read_bytes())
    return next(c["snapshots"][i]["archive"] for i in c["current"] if json.loads(c["snapshots"][i]["archive"])["id"]==id)
def apply(source,revision,command,out):
    req=out.with_suffix(".batch.json");req.write_text(json.dumps({"schema":"tomo.cli.kernel-batch/1","expected_revision":revision,"commands":[command]}))
    args=["kernel","apply","--commands",req,"--checkpoint-out",out]
    if source:args.extend(["--checkpoint-in",source])
    run(*args)
def zero_diffs(a,b):
    if isinstance(a,dict):return sum(zero_diffs(v,b[k]) for k,v in a.items())
    if isinstance(a,list):return sum(zero_diffs(x,y) for x,y in zip(a,b))
    if isinstance(a,float) and isinstance(b,float) and a==b==0.:return int(math.copysign(1,a)!=math.copysign(1,b))
    return 0
results=[]
for phase,source,id,lo,hi,y_offset in (("before",a.before,"W0",1200,2700,0),("after",a.after,"W0",1800,3300,0),("placed-peer",a.before,"W1",1200,2700,6000)):
    original=archive(source,id); origin_body=json.loads(original)
    original_revision=json.loads(source.read_bytes())["revision"]
    move_command={"type":"move_planar_wall_opening_mm","body":id,"entry_face":"f3","exit_face":"f2","outer_rim":f"{id}-window","displacement_mm":[0,100]}
    expected=a.out/f"{phase}-direct-move.json";apply(source,original_revision,move_command,expected)
    for schema in ("ap214","ap242"):
        file=a.out/f"{phase}-{schema}.step";run("kernel","step",source,"--body-id",id,"--schema",schema,"--out",file)
        shape=Part.read(str(file));solid,=shape.Solids
        assert solid.isClosed() and solid.isValid()
        assert math.isclose(solid.Volume/1e9,5.31,abs_tol=1e-9) and math.isclose(solid.Area/1e6,58.94,abs_tol=1e-9)
        total=0
        for x in (500,1500,2250,3000,5000):
            for y in (1,100,199):
                for z in (800,1500,2500):
                    assert solid.isInside(App.Vector(x,y+y_offset,z),1e-6,False)==(not(lo<x<hi and 900<z<2400))
                    total+=1
        cold=a.out/f"{phase}-{schema}-cold.json"
        apply(None,0,{"type":"import_step","text":file.read_text()},cold)
        restored=archive(cold,id);restored_body=json.loads(restored)
        assert restored_body==origin_body
        second=a.out/f"{phase}-{schema}-cold.step";run("kernel","step",cold,"--body-id",id,"--schema",schema,"--out",second)
        assert second.read_bytes()==file.read_bytes()
        cold_moved=a.out/f"{phase}-{schema}-cold-move.json";apply(cold,1,move_command,cold_moved)
        assert json.loads(archive(cold_moved,id))==json.loads(archive(expected,id))
        results.append({"phase":phase,"schema":schema,"volume_m3":solid.Volume/1e9,"area_m2":solid.Area/1e6,"material_probes":total,"closed":True,"native_structural_equal":True,"native_archive_bytes_equal":restored==original,"signed_zero_differences":zero_diffs(origin_body,restored_body),"cold_step_bytes_equal":True,"cold_mm_edit_equal":True,"step_sha256":sha(file.read_bytes())})
print(json.dumps({"scope":"exact bounded native cardinal single rectangular portal; no general STEP claim","reader":"FreeCAD "+".".join(App.Version()[:3]),"cli_sha256":sha(cli.read_bytes()),"before_sha256":sha(a.before.read_bytes()),"after_sha256":sha(a.after.read_bytes()),"results":results},indent=2))
