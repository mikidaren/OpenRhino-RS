import argparse,json,math,re
from pathlib import Path
from playwright.sync_api import expect,sync_playwright
from physical_loft_browser import Workbench,expand_canvas,dump,sha,project_bodies,meshes_for

def f(value):return {'kind':'Float','value':value}
def i(value):return {'kind':'Int','value':value}
def v(x,y,z):return {'kind':'Vec3','value':dict(x=x,y=y,z=z)}
def n(id,kind,x,y,params,preview=True):return dict(id=id,kind=kind,position=[x,y],params=params,preview=preview)
nodes=[
 n('width','input.float_slider',0,0,dict(value=f(.8),min=f(.3),max=f(1.2)),False),
 n('beam','solid.beam',340,0,dict(start=v(.15,-.23,1.1),end=v(3.15,-.23,5.1),width=f(.4),depth=f(.6),end_width=f(.8),end_depth=f(.3))),
 n('arc','curve.arc',0,570,dict(center=v(4.15,-2.23,1.1),radius=f(5),start_deg=f(30),end_deg=f(120)),False),
 n('tilt','transform.rotate_axis',340,570,dict(axis=v(1,0,0),angle_deg=f(30)),False),
 n('rim','solid.sweep_rect',680,570,dict(width=f(.4),depth=f(.6),up=v(0,-.5,math.sqrt(3)*.5))),
 n('outbeam','output.viewport',680,0,dict(r=i(230),g=i(70),b=i(60))),
 n('outrim','output.viewport',1020,570,dict(r=i(230),g=i(70),b=i(60))),
]
wires=[('width','value','beam','end_width'),('arc','curve','tilt','geometry'),('tilt','geometry','rim','curve'),
       ('beam','geometry','outbeam','geometry'),('rim','geometry','outrim','geometry')]
def topology(b,arc_count):
 assert len(b['shells'])==1 and b['shells'][0]['kind']=='outer'
 assert [len(b[x]) for x in ('vertices','edges','faces','coedges')]==[8,12,6,24]
 assert len([e for e in b['edges'] if e['curve']['kind']=='arc'])==arc_count
 twins={e['id']:e for e in b['coedges']}
 for c in twins.values():
  t=twins[c['twin']];assert t['twin']==c['id'] and t['edge']==c['edge'] and t['orientation']!=c['orientation']
 return b['id']
def run(browser,a):
 g=dict(version='1.0',name='Native tapered beam and closed circular sweep',description='Synthetic architectural mockup',nodes=nodes,wires=[])
 out=Path(a.evidence);out.mkdir(parents=True,exist_ok=True)
 w=Workbench(browser,a.url,g,True,out)
 try:
  expand_canvas(w)
  w.hover_help('beam','.bp-node__title','末端')
  w.hover_help('rim','.bp-node__title','圆弧','法向')
  for p in wires:w.wire(*p)
  trusted=w.page.evaluate('trustedLoftPointer');assert sum(p['trusted'] and p['kind']=='pin' for p in trusted)>=5
  first=w.build(2,[]);w.preview_only_save();dump(out/'first-native-worker.json',first)
  field=w.node('width').locator('.bp-num-input--slider');expect(field).to_have_value('0.8')
  field.click();field.press('Control+a');field.type('1');field.press('Enter');expect(field).to_have_value('1')
  after=w.build(2,[]);w.preview_only_save();dump(out/'changed-native-worker.json',after)
  mesh=lambda r,n:meshes_for(r,n)[0]
  assert mesh(first,'beam')['positions']!=mesh(after,'beam')['positions']
  assert mesh(first,'rim')['positions']==mesh(after,'rim')['positions']
  assert not w.page.evaluate('quantityObserverErrors')
  w.bake_and_reopen(2,1.5+.6*math.pi,[('beam',-1),('rim',-1)])
  warm=json.loads((out/'redo-native-before-cold.tomo3d.json').read_text())
  cold=json.loads((out/'cold.tomo3d.json').read_text())
  assert warm['kernelCheckpoint']==cold['kernelCheckpoint']
  bodies=[json.loads(x) for x in project_bodies(warm)]
  bake=w.page.evaluate("nativeCalls.find(c=>c.request.op==='bake_blueprint_exact').request.blueprint.outputs")
  by_id={b['id']:b for b in bodies}
  ids=[topology(by_id[outp['body']],4 if outp['node']=='rim' else 0) for outp in bake]
  assert len(ids)==2 and len(set(ids))==2
  dump(out/'all-native-receipts.json',w.page.evaluate('nativeCalls'));dump(out/'trusted-pointer.json',trusted)
  assert not w.errors and not w.page.evaluate('quantityObserverErrors')
  result=dict(head=a.head,tree=a.tree,real_pointer_wires=len(wires),preview_writes=0,actual_native_bodies=ids,
   beam_expected_m3=1.5,rim_expected_m3=.6*math.pi,cold_checkpoint_sha=sha(warm['kernelCheckpoint'].encode()),bake_count=1,revision=warm['kernelRevision'])
  dump(out/'PASS.json',result);print(json.dumps(result),flush=True)
 except BaseException as e:
  print('NATIVE_SWEEP_FAIL',str(e),flush=True)
  try:w.page.screenshot(path=str(out/'failure.png'));dump(out/'failure-native-calls.json',w.page.evaluate('nativeCalls'));dump(out/'failure-worker-packets.json',w.page.evaluate('quantityWorkerPackets'))
  except Exception:pass
  raise
 finally:w.page.close()
if __name__=='__main__':
 p=argparse.ArgumentParser();p.add_argument('url')
 for setting in ('chromium','evidence','head','tree'):p.add_argument('--'+setting,required=True)
 a=p.parse_args();assert a.url.startswith('http://127.0.0.1:')
 expect.set_options(timeout=120000)
 with sync_playwright() as pw:
  b=pw.chromium.launch(executable_path=a.chromium,headless=True,args=['--no-sandbox','--disable-dev-shm-usage','--use-angle=swiftshader','--enable-unsafe-swiftshader'])
  try:run(b,a)
  finally:b.close()
