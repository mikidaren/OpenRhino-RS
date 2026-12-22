#!/usr/bin/env python3
import argparse,json,pathlib,subprocess,hashlib,uuid,math
from FreeCAD import Vector,Version
import Part
p=argparse.ArgumentParser();p.add_argument('--cli',type=pathlib.Path,required=True);p.add_argument('--out',type=pathlib.Path,required=True);a=p.parse_args();cli=a.cli.resolve();assert cli.is_file() and not a.out.exists();a.out.mkdir()
def run(args):
 r=subprocess.run([str(cli),*map(str,args)],capture_output=True,check=True)
 return json.loads(r.stdout)
def put(path,v):path.write_text(json.dumps(v));return path
def placement(x,z):return {'origin':{'x':x,'y':0.,'z':z},'x_axis':{'x':1.,'y':0.,'z':0.},'y_axis':{'x':0.,'y':1.,'z':0.},'normal':{'x':0.,'y':0.,'z':1.}}
seed=put(a.out/'seed.json',{'schema':'tomo.cli.kernel-batch/1','expected_revision':0,'commands':[{'type':'box','id':'peer','placement':placement(20.,0.),'width':1.,'depth':1.,'height':1.}]})
cp=a.out/'original.json';run(['kernel','apply','--commands',seed,'--checkpoint-out',cp]);original=cp.read_bytes()
store=a.out/'native-store';init=run(['kernel','request-store','init',store,cp])
req=put(a.out/'request.json',{'schema':'tomo.cli.durable-request/1','document_id':init['document_id'],'incarnation':init['incarnation'],'expected_revision':1,'request_id':str(uuid.uuid4()),'command':{'type':'dependent_creation','steps':[
 {'kind':'box','id':'wall','placement':placement(0.,0.),'width':8.,'depth':.25,'height':3.5},
 {'kind':'cut_planar_opening_new','source_step':0,'entry_face':'f3','exit_face':'f2','profile':[[.875,1.25],[2.375,1.25],[2.375,2.75],[.875,2.75]],'new_outer_rim':'window'},
 {'kind':'box','id':'slab','placement':placement(0.,4.),'width':8.,'depth':4.,'height':.25}]}})
r=run(['kernel','request-store','apply',store,req]);assert r['status']=='committed' and r['reply']['revision']==2
raw=(store/'terminal.json').read_bytes();assert run(['kernel','request-store','status',store,req])==r and run(['kernel','request-store','apply',store,req])==r
assert (store/'terminal.json').read_bytes()==raw and cp.read_bytes()==original
new=a.out/'committed.checkpoint.json';new.write_text(json.loads(raw)['checkpoint'])
def archives(data):
 c=json.loads(data);return {json.loads(c['snapshots'][i]['archive'])['id']:c['snapshots'][i]['archive'] for i in c['current']}
assert archives(original)['peer']==archives(new.read_bytes())['peer']
results=[]
for body,vol in [('wall',6.4375),('slab',8.)]:
 for s in ('ap214','ap242'):
  f=a.out/f'{body}-{s}.step';run(['kernel','step',new,'--body-id',body,'--schema',s,'--out',f])
  shape=Part.read(str(f));solid,=shape.Solids;assert solid.isClosed() and solid.isValid();assert math.isclose(solid.Volume/1e9,vol,abs_tol=1e-9)
  probes=0
  for pt,want in ([((.5,.125,1.5),True),((2.,.125,1.5),False),((2.,.001,1.5),False),((2.,.249,1.5),False),((2.,.125,.5),True)] if body=='wall' else [((4.,2.,4.125),True),((4.,2.,3.99),False),((4.,2.,4.26),False)]):
   assert solid.isInside(Vector(*(1000*x for x in pt)),1e-5,False)==want;probes+=1
  results.append({'body':body,'schema':s,'closed':True,'volume_m3':solid.Volume/1e9,'probes':probes,'step_sha256':hashlib.sha256(f.read_bytes()).hexdigest()})
print(json.dumps({'cli_sha256':hashlib.sha256(cli.read_bytes()).hexdigest(),'scope':'isolated native durable dependent draft, not active project','original_checkpoint_sha256':hashlib.sha256(original).hexdigest(),'terminal_sha256':hashlib.sha256(raw).hexdigest(),'revision':2,'retry_terminal_raw_unchanged':True,'protected_peer_raw_unchanged':True,'reader':'FreeCAD '+'.'.join(Version()[:3]),'results':results},indent=2))
