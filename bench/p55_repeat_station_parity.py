#!/usr/bin/env python3
"""Actual native and WASM checkpoint parity, fixed-count station edit.
Public synthetic boxes only; no model, project, or structural-safety claim.
"""
import hashlib,json,subprocess,sys
from pathlib import Path
native,wasm,out=map(lambda s:Path(s).resolve(),sys.argv[1:4])
mode=sys.argv[4] if len(sys.argv)>4 else "both"
assert mode in ("both","native-only","compare-only","verify-native")
if mode not in ("compare-only","verify-native"):out.mkdir()
uid=lambda i:f"00000000-0000-4000-8000-{i:012x}"
def edit(kind,v):return {"type":"document_edit","edit":{"kind":kind,"edit":v}}
layer={"id":uid(1),"name":"Public parity","parent":None,"material":None,"color":[150,150,150,0],"plot_color":[0,0,0,0],"plot_weight_mm":0.,"visible":True,"locked":False,"expanded":True}
rows=[];commands=[]
for i,(x,y,z) in enumerate([(0,0,0),(3000,0,0),(6000,0,0),(0,3000,0),(50000,0,0)]):
    name=f"station-{i}"
    commands.append({"type":"box_mm","id":name,"origin_mm":[x,y,z],"size_mm":[500,500,500]})
    rows.append({"id":uid(i+2),"name":name,"owner":{"kind":"model"},"mode":"normal","layer":uid(1),
        "material":None,"material_source":"layer","geometry":{"kind":"session_entity","id":name}})
commands += [edit("initialize",layer),edit("attach",rows)]
members=[uid(i) for i in range(2,6)]
definition={"id":uid(20),"name":"Public stations","description":"","url":"","url_tag":"","units":4,"metres_per_unit":1.,"custom_unit_name":"","members":members}
commands.append(edit("block",{"operation":"define","definition":definition,"model_objects":members}))
for i,x in [(21,0.),(22,20.)]:
    matrix=[[1.,0.,0.,x],[0.,1.,0.,0.],[0.,0.,1.,0.],[0.,0.,0.,1.]]
    commands.append(edit("block",{"operation":"insert","instance":{"id":uid(i),"name":f"instance-{i}","owner":{"kind":"model"},"mode":"normal","definition":uid(20),"layer":uid(1),"material":None,"material_source":"layer","native_transform":matrix,"metre_transform":matrix}}))
commands.append(edit("group",{"op":"group","id":uid(23),"name":"Two linked stations","members":[uid(21),uid(22)]}))
request=edit("block",{"operation":"respace_body_stations","definition":uid(20),"ordered_objects":[uid(2),uid(3),uid(4)],"axis":"x","expected_pitch_mm":3000,"new_pitch_mm":4000})
def apply(label,cmds,previous=None):
    rev=0 if previous is None else json.loads(previous.read_bytes())["revision"]
    batch=out/(label+"-batch.json")
    batch.write_text(json.dumps({"schema":"tomo.cli.kernel-batch/1","expected_revision":rev,"commands":cmds},separators=(",",":")))
    cp=out/(label+".json");args=[str(native),"kernel","apply","--commands",str(batch),"--checkpoint-out",str(cp)]
    if previous is not None:args.extend(["--checkpoint-in",str(previous)])
    r=subprocess.run(args,capture_output=True,timeout=120)
    assert r.returncode==0,r.stderr.decode()[:250]
    assert json.loads(r.stdout)["ok"] and cp.exists()
    return cp
def active(cp):
    return next(e["document"] for e in reversed(cp["edits"][:cp["cursor"]]) if e.get("document"))
def semantic_native():
    seed,edited,undo,redo=[json.loads((out/(n+".json")).read_bytes()) for n in ("seed","native-edited","native-undo","native-redo")]
    gs,ge,gu,gr=map(active,(seed,edited,undo,redo))
    assert gs==gu and ge==gr
    assert [c["revision"] for c in (edited,undo,redo)]==[seed["revision"]+i for i in (1,2,3)]
    assert edited["cursor"]==seed["cursor"]+1 and undo["cursor"]==seed["cursor"] and redo["cursor"]==edited["cursor"]
    assert len(edited["edits"])==len(seed["edits"])+1 and edited["edits"][-1]["document_mutation"] and edited["edits"][-1]["records"]==[]
    for field in ["layers","materials","groups","definitions","instances","source_omissions"]:
        assert gs[field]==ge[field]
    for field in ["allocated","allocated_topology","allocated_document","current","snapshots"]:
        assert seed[field]==edited[field] # no root geometry or new IDs
    old={o["name"]:o for o in gs["objects"]};new={o["name"]:o for o in ge["objects"]}
    assert old.keys()==new.keys()
    for name in ("station-0","station-3","station-4"):assert old[name]==new[name]
    for i in (1,2):
        k=f"station-{i}";a=json.loads(old[k]["geometry"]["entity"]["archive"]);b=json.loads(new[k]["geometry"]["entity"]["archive"])
        assert a["placement"]["origin"]["x"]==3*i and b["placement"]["origin"]["x"]==4*i
        a["placement"]["origin"]["x"]=b["placement"]["origin"]["x"]
        assert a==b # same local geometry and ID
        row=dict(old[k]);row["geometry"]=new[k]["geometry"];assert row==new[k]
    for inst in ge["instances"]:
        start=inst["metre_transform"][0][3]
        assert start in (0.,20.)
        assert [start+json.loads(new[f"station-{i}"]["geometry"]["entity"]["archive"])["placement"]["origin"]["x"] for i in range(3)]==[start,start+4.,start+8.]
    print(json.dumps({"native_semantic_oracle":True,"revision":edited["revision"],"three_stations_two_instances":True,"graph_and_root_ids_preserved":True,"single_history_edit":True}))
def native_refusal():
    edited=out/"native-edited.json";before=edited.read_bytes()
    p=out/"native-refusal-batch.json";target=out/"native-refused.json"
    assert not p.exists() and not target.exists()
    p.write_text(json.dumps({"schema":"tomo.cli.kernel-batch/1","expected_revision":json.loads(before)["revision"],"commands":[request]}))
    r=subprocess.run([str(native),"kernel","apply","--commands",str(p),"--checkpoint-in",str(edited),"--checkpoint-out",str(target)],capture_output=True,timeout=60)
    assert r.returncode!=0 and b"stale or nonuniform ordered station pitch" in r.stderr and not target.exists()
    assert edited.read_bytes()==before
    print(json.dumps({"native_stale_pitch_refused":True,"no_output":True}))
seed=out/"seed.json";edit_path=out/"edit.json"
if mode not in ("compare-only","verify-native"):
    seed=apply("seed",commands)
    edit_path.write_text(json.dumps(request,separators=(",",":")))
    edited=apply("native-edited",[request],seed)
    undo=apply("native-undo",[{"type":"undo"}],edited)
    redo=apply("native-redo",[{"type":"redo"}],undo)
semantic_native()
if mode in ("native-only","verify-native","both"):
    native_refusal()
if mode in ("native-only","verify-native"):
    for n in ["edited","undo","redo"]:
        a=(out/f"native-{n}.json").read_bytes()
        print(json.dumps({"phase":n,"bytes":len(a),"sha256":hashlib.sha256(a).hexdigest(),"native_only":True,"wasm_not_checked":True}))
    raise SystemExit(0)
subprocess.run(["node",str(Path(__file__).with_suffix(".cjs")),str(wasm),str(seed),str(edit_path),str(out)],check=True,timeout=120)
wasm_binary=wasm.with_name(wasm.stem+"_bg.wasm")
print(json.dumps({"native_binary_sha256":hashlib.sha256(native.read_bytes()).hexdigest(),"wasm_js_sha256":hashlib.sha256(wasm.read_bytes()).hexdigest(),"loaded_wasm_sha256":hashlib.sha256(wasm_binary.read_bytes()).hexdigest()}))
for n in ["edited","undo","redo"]:
    a=(out/f"native-{n}.json").read_bytes();b=(out/f"wasm-{n}.json").read_bytes()
    assert a==b,f"raw native/WASM {n} differs"
    print(json.dumps({"phase":n,"bytes":len(a),"sha256":hashlib.sha256(a).hexdigest(),"native_wasm_byte_equal":True}))
