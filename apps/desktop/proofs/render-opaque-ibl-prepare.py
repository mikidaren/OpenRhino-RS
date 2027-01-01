#!/usr/bin/env python3
"""Generate generic editable native fixtures with the actual tomo3d CLI.

python render-opaque-ibl-prepare.py /path/to/tomo3d /path/to/new-output-dir
Open each resulting *-native.json using render-opaque-ibl.html on the original
and candidate renderer. Never use private project data.
"""
import json
import subprocess
import sys
import uuid
from pathlib import Path

CLI=Path(sys.argv[1]).resolve()
out=Path(sys.argv[2]).resolve()
out.mkdir(parents=True,exist_ok=True)
ASPHALT="9d8dce5c-115b-5fe3-8bb8-fafa5a9d2ec1"
def pin(kind,value):return {"kind":kind,"value":value}
def node(id,kind,pos,params):return dict(id=id,kind=kind,position=pos,params=params)
def run(*args):subprocess.run([str(CLI),*map(str,args)],check=True)
def fixture(name,rows,width):
    nodes=[];wires=[]
    for label,x,t,rough,metal,alpha,texture in rows:
        nodes.extend([
            node("box-"+label,"solid.box",[x*30,0],{"width":pin("Float",width),"depth":pin("Float",4),"height":pin("Float",.15),"center":pin("Vec3",{"x":x,"y":0,"z":0})}),
            node("output-"+label,"output.viewport",[x*30,100],{"name":pin("String",label),"r":pin("Int",t),"g":pin("Int",t+2),"b":pin("Int",t+4)})])
        wires.append(dict(id="wire-"+label,from_node="box-"+label,from_pin="geometry",to_node="output-"+label,to_pin="geometry"))
    source=out/(name+".json");source.write_text(json.dumps(dict(name=name,version="1.0",description="",nodes=nodes,wires=wires)))
    base=out/(name+"-base.json");run("kernel","bake-blueprint",source,"--checkpoint-out",base)
    doc=json.loads(base.read_text())["edits"][-1]["document"]
    materials={m["id"]:m for m in doc["materials"]["upsert"]}
    definitions={row[0]:row for row in rows}
    commands=[]
    for row in doc["objects"]["upsert"]:
        _,_,_,rough,metal,alpha,texture=definitions[row["name"]]
        m=materials[row["material"]];m.update(id=str(uuid.uuid4()),reflectivity=metal,reflection_glossiness=1-rough,shine=(1-rough)*100,transparency=1-alpha,render_material_id=texture)
        commands.append(dict(type="document_edit",edit=dict(kind="paint",edit=dict(initialize=None,attach=[],material=m,targets=[dict(kind="object",id=row["id"])]))))
    manifest=out/(name+"-paint.json");manifest.write_text(json.dumps(dict(schema="tomo.cli.kernel-batch/1",expected_revision=1,commands=commands)))
    run("kernel","apply","--commands",manifest,"--checkpoint-in",base,"--checkpoint-out",out/(name+"-native.json"))
fixture("grazing-asphalt",[("light",-2.5,84,.9,0,1,ASPHALT),("dark",2.5,43,.9,0,1,ASPHALT)],4)
fixture("material-controls",[(label,x,84,rough,metal,alpha,None) for label,x,rough,metal,alpha in [
    ("rough-dielectric",-6,.93,0,1),("smooth-dielectric",-3,.06,0,1),("rough-metal",0,.93,1,1),("smooth-metal",3,.06,1,1),("glass",6,.06,0,.35)]],2.5)
