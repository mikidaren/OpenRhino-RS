import argparse,json,math
from pathlib import Path
from playwright.sync_api import expect,sync_playwright
from physical_loft_browser import Workbench,expand_canvas,dump,sha,project_bodies

def f(value):return {'kind':'Float','value':value}
def i(value):return {'kind':'Int','value':value}
def v(x,y,z):return {'kind':'Vec3','value':dict(x=x,y=y,z=z)}
def n(id,kind,x,y,params,preview=True):return dict(id=id,kind=kind,position=[x,y],params=params,preview=preview)
nodes=[
 n('rail1','curve.arc',0,0,dict(center=v(.15,-.23,1.1),radius=f(4),end_deg=f(90)),False),
 n('rail2','curve.arc',0,530,dict(center=v(.65,-.23,1.1),radius=f(5),end_deg=f(90)),False),
 n('strip','nurbs.sweep2',370,0,dict(thickness=f(.2))),
 n('out','output.viewport',720,0,dict(r=i(230),g=i(70),b=i(60))),
]
wires=[('rail1','curve','strip','rail1'),('rail2','curve','strip','rail2'),('strip','geometry','out','geometry')]
def run(browser,a):
 out=Path(a.evidence);out.mkdir(parents=True,exist_ok=True)
 g=dict(version='1.0',name='Closed variable-width Sweep2',description='Synthetic nonconcentric curved rail profile',nodes=nodes,wires=[])
 w=Workbench(browser,a.url,g,True,out)
 try:
  expand_canvas(w)
  w.hover_help('strip','.bp-node__title','圆弧','法向')
  for p in wires:w.wire(*p)
  trusted=w.page.evaluate('trustedLoftPointer');assert sum(p['trusted'] and p['kind']=='pin' for p in trusted)>=3
  first=w.build(1,[]);w.preview_only_save();dump(out/'first-native-worker.json',first)
  field=w.node('strip').get_by_role('textbox',name='厚度',exact=True);expect(field).to_have_value('0.2')
  w.page.evaluate("""()=>{window.unitInputReceipts=[];document.addEventListener('input',e=>{if(e.target?.closest('[data-bp-id=strip]')&&e.target?.getAttribute('aria-label')==='厚度')unitInputReceipts.push({trusted:e.isTrusted,value:e.target.value})},true)}""")
  def thickness(draft,expected,name):
   field.click();field.press('Control+a');field.type(draft);field.press('Enter');expect(field).to_have_value(expected)
   receipt=w.build(1,[]);w.preview_only_save();dump(out/(name+'-native-worker.json'),receipt)
   return receipt
  positive=thickness('350mm','0.35','positive-mm')
  negative=thickness('-350mm','-0.35','negative-mm')
  def z_range(receipt):
   return [min(p[2] for p in receipt['meshes'][0]['positions']),max(p[2] for p in receipt['meshes'][0]['positions'])]
  assert all(abs(a-b)<2e-5 for a,b in zip(z_range(positive),[1.1,1.45])),z_range(positive)
  assert all(abs(a-b)<2e-5 for a,b in zip(z_range(negative),[.75,1.1])),z_range(negative)
  assert positive['meshes'][0]['positions']!=negative['meshes'][0]['positions']
  after=thickness('0.35','0.35','positive-metres')
  assert positive['meshes'][0]['positions']==after['meshes'][0]['positions']
  unit_events=w.page.evaluate('unitInputReceipts');assert all(any(r['trusted'] and r['value']==draft for r in unit_events) for draft in ['350mm','-350mm','0.35'])
  dump(out/'trusted-unit-input.json',unit_events)
  assert first['meshes'][0]['positions']!=after['meshes'][0]['positions']
  assert not w.page.evaluate('quantityObserverErrors')
  volume=.35*(2.25*math.pi+2.25)
  w.bake_and_reopen(1,volume,[('strip',-1)])
  warm=json.loads((out/'redo-native-before-cold.tomo3d.json').read_text())
  cold=json.loads((out/'cold.tomo3d.json').read_text())
  assert warm['kernelCheckpoint']==cold['kernelCheckpoint']
  archived=json.loads((out/'graph.orbp').read_text());assert next(n for n in archived['nodes'] if n['id']=='strip')['params']['thickness']==f(.35)
  body=json.loads(project_bodies(warm)[0])
  assert len(body['shells'])==1 and body['shells'][0]['kind']=='outer'
  assert [len(body[x]) for x in ('vertices','edges','faces','coedges')]==[8,12,6,24]
  assert sorted(e['curve']['radius'] for e in body['edges'] if e['curve']['kind']=='arc')==[4,4,5,5]
  twins={e['id']:e for e in body['coedges']}
  for c in twins.values():
   t=twins[c['twin']];assert t['twin']==c['id'] and t['edge']==c['edge'] and t['orientation']!=c['orientation']
  assert not w.errors and not w.page.evaluate('quantityObserverErrors')
  dump(out/'all-native-receipts.json',w.page.evaluate('nativeCalls'));dump(out/'trusted-pointer.json',trusted)
  result=dict(head=a.head,tree=a.tree,real_pointer_wires=3,actual_typed_thicknesses=['350mm','-350mm','0.35'],preview_writes=0,first_width_m=1.5,last_width_m=math.sqrt(1.25),
   actual_native_body=body['id'],certified_target_volume_m3=volume,cold_checkpoint_sha=sha(warm['kernelCheckpoint'].encode()),revision=warm['kernelRevision'])
  dump(out/'PASS.json',result);print(json.dumps(result),flush=True)
 except BaseException as e:
  print('NATIVE_SWEEP2_FAIL',str(e),flush=True)
  try:w.page.screenshot(path=str(out/'failure.png'));dump(out/'failure-native-calls.json',w.page.evaluate('nativeCalls'));dump(out/'failure-worker-packets.json',w.page.evaluate('quantityWorkerPackets'))
  except Exception:pass
  raise
 finally:w.page.close()
if __name__=='__main__':
 p=argparse.ArgumentParser();p.add_argument('url')
 for s in ('chromium','evidence','head','tree'):p.add_argument('--'+s,required=True)
 a=p.parse_args();assert a.url.startswith('http://127.0.0.1:')
 expect.set_options(timeout=120000)
 with sync_playwright() as pw:
  b=pw.chromium.launch(executable_path=a.chromium,headless=True,args=['--no-sandbox','--disable-dev-shm-usage','--use-angle=swiftshader','--enable-unsafe-swiftshader'])
  try:run(b,a)
  finally:b.close()
