"""Physical native Split Front / Back into independent facade workstreams."""
import argparse,json,math,types
from pathlib import Path
from playwright.sync_api import expect,sync_playwright
from physical_loft_browser import Workbench,expand_canvas,dump,sha,project_bodies,world
F=lambda value:dict(kind='Float',value=value)
I=lambda value:dict(kind='Int',value=value)
V=lambda x,y,z:dict(kind='Vec3',value=dict(x=x,y=y,z=z))
B=lambda value:dict(kind='Bool',value=value)
def n(id,kind,x,y,params,preview=False):return dict(id=id,kind=kind,position=[x,y],params=params,preview=preview)
def wire(a,p,b,q):return dict(id=f'{a}.{p}>{b}.{q}',from_node=a,from_pin=p,to_node=b,to_pin=q)
t=math.pi/6;plane=dict(origin=V(.15,.23,.75)['value'],x_axis=V(1,0,0)['value'],y_axis=V(0,math.cos(t),math.sin(t))['value'],normal=V(0,-math.sin(t),math.cos(t))['value'])
def rect(id,x,y,w,d):return n(id,'curve.rectangle_plane',x,y,dict(plane=dict(kind='Plane',value=plane),width=F(w),depth=F(d)))
nodes=[rect('outer',0,0,4,3),rect('hole',0,300,1,1),n('sheet','nurbs.planar_trimmed',300,0,dict(thickness=F(0))),n('cut','solid.brep_split_plane',600,0,dict(cap=B(False),origin=V(.9,.23,.75),normal=V(1,0,0)))]
seed=[('outer','curve','sheet','outer_curve'),('hole','curve','sheet','holes'),('sheet','geometry','cut','geometry')]
physical=[('cut','front','front','brep'),('cut','back','back','brep')]
for i,side in enumerate(('front','back')):
 nodes.append(n(side,'panel.diagrid_brep',900,i*440,dict(u_divs=I(2),v_divs=I(2),inset_glass=F(0)),True))
 for j,port in enumerate(('frames','glass')):
  dest=side+'-'+port;nodes.append(n(dest,'output.viewport',1200,i*440+j*210,dict(r=I(230),g=I(70),b=I(60)),True));seed.append((side,port,dest,'geometry'))
def measure(self,ignored,count,open_count):
 mark=self.page.evaluate('nativeCalls.length');self.issue('Volume')
 self.page.wait_for_function("m=>nativeCalls.slice(m).some(c=>c.request.op==='inspect_mass_properties'&&c.reply.ok&&c.reply.result.report)",arg=mark,timeout=120000)
 call=self.page.evaluate("m=>nativeCalls.slice(m).find(c=>c.request.op==='inspect_mass_properties'&&c.reply.ok&&c.reply.result.report)",mark)
 r=call['reply']['result']['report'];assert r['rootCount']==count and not r['skipped'];assert r['coverage']['volumeM3']['notApplicable']==open_count
 assert r['totals']['volumeM3']['value']>0
 outputs=self.page.evaluate("nativeCalls.find(c=>c.request.op==='bake_blueprint_exact').request.blueprint.outputs")
 for side,want in [('front',3.75),('back',7.25)]:
  ids={o['body'] for o in outputs if o['node']==side and o['port'] in ('glass','glass_brep')};assert ids
  total=sum(row['metrics']['areaM2']['value'] for row in r['rows'] if row['entityId'] in ids)
  assert abs(total-want)<1e-8,(side,total,want)
 dump(self.out/'quantity-native-reply.json',call);self.page.locator('aside[aria-label="Native quantity report"]').get_by_role('button',name='Close quantity report').click();return r
def run(browser,a):
 out=Path(a.evidence);out.mkdir(parents=True,exist_ok=True)
 graph=dict(version='1.0',name='Native planar Split to two facades',description='Independent perforated planar front/back with direct physical wires',nodes=nodes,wires=[wire(*e) for e in seed])
 w=Workbench(browser,a.url,graph,True,out);w.wires=seed[:]
 try:
  expand_canvas(w);w.hover_help('front','.bp-node__title','前侧或后侧','玻璃')
  for edge in physical:w.wire(*edge)
  trusted=w.page.evaluate('trustedLoftPointer');assert sum(p['trusted'] and p['kind']=='pin' for p in trusted)>=len(physical)
  mark=w.page.evaluate('curveReceipts.length');w.issue('Build');w.page.wait_for_function('m=>curveReceipts.length>m',arg=mark,timeout=120000)
  r=w.page.evaluate('curveReceipts.at(-1)');assert r['exactBlueprint']['complete'] and not r['diagnostics'] and not r['curves'],r['diagnostics']
  pins={(p['node'],p['port']):p['memberCount'] for p in r['exactBlueprint']['pins'] if p['status']=='ready'}
  assert set(pins)=={(s,p) for s in ('front','back') for p in ('frames','glass')} and all(pins.values()),pins
  count=sum(pins.values());open_count=sum(v for (s,p),v in pins.items() if p=='glass')
  assert len(r['meshes'])==count and len({m['id'] for m in r['meshes']})==count;w.count(0);w.no_mutation();w.preview_only_save()
  dump(out/'actual-native-worker.json',r);w.measure=types.MethodType(measure,w)
  w.bake_and_reopen(count,0.,[(s,i) for (s,p),v in pins.items() for i in range(v)],open_count)
  warm=json.loads((out/'redo-native-before-cold.tomo3d.json').read_text());cold=json.loads((out/'cold.tomo3d.json').read_text());assert warm['kernelCheckpoint']==cold['kernelCheckpoint']
  bodies={b['id']:b for b in map(json.loads,project_bodies(warm))};outputs=json.loads((out/'bake-native-reply.json').read_text())['request']['blueprint']['outputs']
  assert len(bodies)==len(outputs)==count
  for o in outputs:
   b=bodies[o['body']];glass=o['port'] in ('glass','glass_brep');assert b['shells'][0]['kind']==('open' if glass else 'outer')
   if glass:
    for vertex in b['vertices']:
     x,y,z=world(vertex['position'],b['placement']);u=x-.15;v=(y-.23)*math.cos(t)+(z-.75)*math.sin(t)
     assert (u>=.75-1e-8 if o['node']=='front' else u<=.75+1e-8)
     assert abs((y-.23)*(-math.sin(t))+(z-.75)*math.cos(t))<1e-8
     assert abs(u)>=.5-1e-8 or abs(v)>=.5-1e-8
  assert not w.errors and not w.page.evaluate('quantityObserverErrors');dump(out/'all-native-receipts.json',w.page.evaluate('nativeCalls'));dump(out/'trusted-pointer.json',trusted)
  result=dict(head=a.head,tree=a.tree,physical_wires=len(physical),imported_wires=len(seed),bodies=count,glass=open_count,front_glass_m2=3.75,back_glass_m2=7.25,cold_checkpoint_sha=sha(warm['kernelCheckpoint'].encode()))
  dump(out/'PASS.json',result);print(json.dumps(result),flush=True)
 except BaseException:
  try:w.page.screenshot(path=str(out/'failure.png'),timeout=15000);dump(out/'failure-native-calls.json',w.page.evaluate('nativeCalls'))
  except Exception:pass
  raise
 finally:w.page.close()
if __name__=='__main__':
 p=argparse.ArgumentParser();p.add_argument('url')
 for s in ('chromium','evidence','head','tree'):p.add_argument('--'+s,required=True)
 a=p.parse_args();assert a.url.startswith('http://127.0.0.1:');expect.set_options(timeout=120000)
 with sync_playwright() as pw:
  b=pw.chromium.launch(executable_path=a.chromium,headless=True,args=['--no-sandbox','--disable-dev-shm-usage','--use-angle=swiftshader','--enable-unsafe-swiftshader'])
  try:run(b,a)
  finally:b.close()
