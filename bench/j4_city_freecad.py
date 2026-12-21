#!/usr/bin/env python3
"""Read actual city checkpoint, export actual native STEP, independently probe FreeCAD solids."""
import hashlib,json,math,sys,subprocess
from pathlib import Path
import FreeCAD as App
import Part
cli,portable,out=map(lambda s:Path(s).resolve(),sys.argv[1:4])
out.mkdir(parents=True,exist_ok=False)
raw=(portable/'native.bin').read_bytes();data=json.loads(raw)
cp=out/'city.json';cp.write_text(data['initial_checkpoint'])
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def run(*args):
 p=subprocess.run([str(cli),'kernel',*map(str,args)],capture_output=True)
 assert p.returncode==0,(args,p.returncode,p.stderr.decode(errors='replace'))
 return json.loads(p.stdout)
d=json.loads(cp.read_text());before=sha(cp)
# CLI whole-city intake has its own explicit bounded limit. Export selected
# original live body archives without altering or re-creating their geometry.
archives={}
for idx in d["current"]:
    entry=d["snapshots"][idx]
    if entry["kind"]=="body":
        body=json.loads(entry["archive"]);archives[body["id"]]=entry["archive"]
assert len(archives)==1000 and sha(cp)==before
def grid(i):return (500000+(i%10)*8,4000000+((i//10)%10)*8,(i//100)*8)
cases={
'b0000':(24,[(1,1,2,True),(4,1,2,False)]),
'b0997':(math.pi*3,[(0,0,1.5,True),(1.5,0,1.5,False)]),
'b0998':(74,[(3,2,3.1,True),(3,2,3.3,False),(1,1,1,True),(7,1,1,False)]),
'b0999':(48,[(.5,.5,2,True),(2,2,2,False),(4.5,2,2,False)])}
rows=[]
for name,(volume,probes) in cases.items():
 origin=grid(int(name[1:]));body_file=out/(name+'.json');body_file.write_text(archives[name])
 for schema in ('ap214','ap242'):
  f=out/f'{name}-{schema}.step';run('step',body_file,'--input-format','brep-v2','--body-id',name,'--schema',schema,'--out',f)
  shape=Part.read(str(f))
  assert shape.isValid() and len(shape.Solids)==1 and shape.Solids[0].isClosed(),name
  solid=shape.Solids[0];error=abs(solid.Volume/1e9-volume);assert error<1e-6,(name,solid.Volume,volume)
  for x,y,z,inside in probes:
   point=App.Vector(1000*(origin[0]+x),1000*(origin[1]+y),1000*(origin[2]+z))
   assert solid.isInside(point,1e-4,False)==inside,(name,x,y,z)
  rows.append({'body':name,'schema':schema,'expected_volume':volume,'actual_volume_m3':solid.Volume/1e9,'volume_error':error,'material_probes':len(probes),'sha256':sha(f)})
report={'passed':True,'freecad':'.'.join(App.Version()[:3]),'native_raw_sha256':hashlib.sha256(raw).hexdigest(),'source_checkpoint_sha256':before,'source_body_archives':{name:sha(out/(name+'.json')) for name in cases},'cli_sha256':sha(cli),'closed_solids':len(rows),'material_probes':sum(r['material_probes']for r in rows),'rows':rows}
(out/'freecad.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report))
