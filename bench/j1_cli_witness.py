"""Cold production CLI J1 room and direct curve transaction, no display mesh."""
import hashlib
import json
import math
import pathlib
import subprocess
import sys

cli=pathlib.Path(sys.argv[1]).resolve()
root=pathlib.Path(sys.argv[2]).resolve()
root.mkdir(parents=True,exist_ok=False)
def xyz(x,y,z=0):
    return dict(x=x,y=y,z=z)
frame=dict(origin=xyz(0,0),x_axis=xyz(1,0),y_axis=xyz(0,1),normal=xyz(0,0,1))
def line(id,a,b):
    return dict(type="line",id=id,start=xyz(*a),end=xyz(*b))
def circle(id,r):
    return dict(type="circle",id=id,placement=dict(frame,origin=xyz(500000,4000000)),radius=r)
def batch(name,revision,commands):
    p=root/(name+".commands.json")
    p.write_text(json.dumps(dict(schema="tomo.cli.kernel-batch/1",expected_revision=revision,commands=commands),separators=(',',':')),encoding="utf8")
    return p
def run(*args,ok=True):
    p=subprocess.run([str(cli),*map(str,args)],capture_output=True,check=False)
    assert (p.returncode==0)==ok, (p.returncode,p.stderr.decode())
    return json.loads(p.stdout if ok else p.stderr)
def apply(commands,target,source=None,ok=True):
    args=["kernel","apply","--commands",commands,"--checkpoint-out",target]
    if source: args+=["--checkpoint-in",source]
    result=run(*args,ok=ok)
    if not ok:assert not target.exists()
    return result
def op(name,**fields):
    return dict(operation=name,chart=frame,**fields)
source=batch("source",0,[line("a",(0,0),(8,0)),line("b",(8,0),(8,6)),
                       line("c2",(2,-2),(2,2)),line("c6",(6,-2),(6,2)),
                       circle("rim",4),circle("hole",2),circle("island",1)])
base=root/"source.json"
r=apply(source,base);rev=r["revision"];assert rev==7 and r["curve_count"]==7
before=base.read_bytes()
edit=batch("edit",rev,[dict(type="curve_edit",edits=[
    op("offset_chain_2d",pieces=["a","b"],results=["o1","o2","o3","o4","o5"],closed=False,distance=1,corner="round",both_sides=True),
    op("split_by_cutters_2d",curve="a",cutters=["c6","c2"],results=["s1","s2","s3"]),
    op("trim_by_cutters_2d",curve="a",cutters=["c2","c6"],results=["t1","t2"],remove_at_chart_parameter=.5),
    op("extend_2d",curve="b",cutters=[],end="end",mode="line",distance=2),
    op("room_regions_2d",rings=["island","hole","rim"],results=[{"outer":"room","holes":["void"]},{"outer":"inner_room","holes":[]}])])])
a,b=root/"result-a.json",root/"result-b.json"
ra=apply(edit,a,base);rb=apply(edit,b,base)
assert ra["revision"]==rb["revision"]==rev+1 and ra["changed_count"]==1
assert a.read_bytes()==b.read_bytes() and base.read_bytes()==before
area=run("kernel","room-areas",a,"--rings","inner_room,void,room","--expect-revision",rev+1)
assert len(area["regions"])==2
for v,e in zip(area["regions"],[12*math.pi,math.pi]):
    assert v["lower"]<=e<=v["upper"] and v["upper"]-v["lower"]<1e-6
bad=batch("bad",rev+1,[dict(type="curve_edit",edits=[
    op("offset_2d",curve="a",distance=1),
    op("trim_by_cutters_2d",curve="a",cutters=["c2","c6"],results=["bad"],remove_at_chart_parameter=.25)])])
frozen=a.read_bytes()
apply(bad,root/"bad.json",a,ok=False)
assert a.read_bytes()==frozen
undo=batch("undo",rev+1,[dict(type="undo")])
up=root/"undo.json";assert apply(undo,up,a)["revision"]==rev+2
redo=batch("redo",rev+2,[dict(type="redo")])
rp=root/"redo.json";assert apply(redo,rp,up)["revision"]==rev+3
# Current is a mapping in some history schemas, so compare resolved actual records.
def records(path):
    doc=json.loads(path.read_bytes())
    current=doc["current"]
    if isinstance(current,dict):
        return {k:doc["snapshots"][v] for k,v in current.items()}
    if current and isinstance(current[0],dict):
        raise AssertionError("unexpected history record encoding")
    return {doc["snapshots"][i]["id"]:doc["snapshots"][i] for i in current}
assert records(up)==records(base) and records(rp)==records(a)
print(json.dumps(dict(gate=True,cold_processes=7,checkpoint_bytes=len(frozen),sha256=hashlib.sha256(frozen).hexdigest(),area=area,undo_redo=True,source_unchanged=True)))
