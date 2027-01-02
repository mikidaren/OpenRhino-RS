#!/usr/bin/env python3
"""Physical Chromium acceptance against a verified local standard build. No mock or injected geometry."""
import argparse,hashlib,json,math,pathlib,runpy
from playwright.sync_api import expect,sync_playwright
HERE=pathlib.Path(__file__).resolve().parent;BASE=runpy.run_path(str(HERE/'blueprint-native-curve-edit-surfaces.py'));Workbench=BASE['Workbench'];project_bodies=BASE['project_bodies'];meshes_for=BASE['meshes_for']
# Same transparent full/delta observer contract used by proven Wave14 browser replay.
OBSERVE=r'''
window.curveReceipts=[];window.nativeCalls=[];window.quantityWorkerPackets=[];window.quantityObserverErrors=[];window.trustedLoftPointer=[];
document.addEventListener('pointerdown',e=>{const pin=e.target?.closest?.('[data-bp-pin]');if(pin)trustedLoftPointer.push({kind:'pin',trusted:e.isTrusted,t:performance.now(),pin:pin.getAttribute('data-pin-id')})},true);
document.addEventListener('input',e=>{if(e.target?.closest?.('.bp-num-input--slider'))trustedLoftPointer.push({kind:'slider',trusted:e.isTrusted,t:performance.now(),value:e.target.value})},true);
const OriginalWorker=window.Worker;window.Worker=class extends OriginalWorker{constructor(url,opts){super(url,opts);
 if(String(url).includes('evaluation.worker')){let generation,prevMeshes=new Map();this.addEventListener('message',e=>{const packet=e.data;quantityWorkerPackets.push(packet);
  if(packet.result){generation=packet.generation;prevMeshes=new Map(packet.result.meshes.map(m=>[m.id,m]));curveReceipts.push(packet.result);return;}
  if(packet.delta){const d=packet.delta;if(d.baseGeneration!==generation){quantityObserverErrors.push('wrong evidence base generation');return;}const changed=new Map(d.result.meshes.map(m=>[m.id,m]));const meshes=d.order.map(id=>changed.get(id)??prevMeshes.get(id));if(meshes.some(m=>!m)){quantityObserverErrors.push('missing evidence mesh');return;}generation=d.generation;prevMeshes=new Map(meshes.map(m=>[m.id,m]));curveReceipts.push({...d.result,meshes});}});}
 if(String(url).includes('kernelSessionV2.worker')){const pending=new Map(),post=this.postMessage.bind(this);this.postMessage=(message,...rest)=>{if(typeof message?.input==='string')pending.set(message.id,JSON.parse(message.input));return post(message,...rest);};this.addEventListener('message',e=>{const request=pending.get(e.data.id);if(request&&typeof e.data.output==='string'){pending.delete(e.data.id);nativeCalls.push({request,reply:JSON.parse(e.data.output)});}});}}
};'''
Workbench.__init__.__globals__['OBSERVE']=OBSERVE;Workbench.bake_and_reopen.__globals__['OBSERVE']=OBSERVE
sha=lambda x:hashlib.sha256(x).hexdigest()
def dump(path,data):path.write_text(json.dumps(data,ensure_ascii=False,indent=2),'utf8')
def expand_canvas(w):
 handle=w.page.locator('.split-handle')
 if handle.is_visible():
  box=handle.bounding_box();x,y=box['x']+box['width']/2,box['y']+box['height']/2;w.page.mouse.move(x,y);w.page.mouse.down();w.page.mouse.move(x-400,y,steps=8);w.page.mouse.up()
 w.page.get_by_role('button',name=w.t('Fit View','全图缩放'),exact=True).click()
def world(p,frame):
 d=[p[k] for k in 'xyz'];return [frame['origin'][k]+d[0]*frame['x_axis'][k]+d[1]*frame['y_axis'][k]+d[2]*frame['normal'][k] for k in 'xyz']
def corner_error(points,expected,tol):
 assert points and all(all(math.isfinite(x) for x in p) for p in points);distances=[min(math.dist(p,q) for q in points) for p in expected];assert max(distances)<tol,('Missing authored station corner(s)',distances);return max(distances)
def topology_witness(body,expected):
 assert body['schema'].startswith('tomo.brep/') and len(body['shells'])==1 and body['shells'][0]['kind']=='outer';faces=body['faces'];assert len(faces)==expected['total_faces'];assert sum(f['surface']['kind']=='nurbs_surface' for f in faces)==expected['side_band_faces'];assert sum(f['surface']['kind']=='plane' for f in faces)==expected['caps']
 maps={k:{x['id']:x for x in body[k]} for k in ['shells','faces','loops','coedges','edges','vertices']};assert all(len(maps[k])==len(body[k]) for k in maps);assert set(body['shells'][0]['faces'])==set(maps['faces'])
 for f in faces:assert f['outer_loop'] in maps['loops'] and all(l in maps['loops'] for l in f['inner_loops'])
 for l in body['loops']:assert all(c in maps['coedges'] for c in l['coedges'])
 for e in body['edges']:assert e['start'] in maps['vertices'] and e['end'] in maps['vertices']
 for c in body['coedges']:
  assert c['twin'] in maps['coedges'] and c['edge'] in maps['edges'];t=maps['coedges'][c['twin']];assert t['twin']==c['id'] and t['edge']==c['edge']
 err=corner_error([world(v['position'],body['placement']) for v in body['vertices']],expected['corners'],1e-8)
 return {'id':body['id'],'actual_native_counts':{k:len(body[k]) for k in maps},'native_corner_error_m':err,'closed':True,'side_bands':expected['side_band_faces'],'planar_caps':expected['caps'],'topology_sha':sha(json.dumps({k:sorted(v) for k,v in maps.items()},sort_keys=True).encode())}
def hover_check(w):
 title=w.node('loft').locator('.bp-node__title');title.hover();tip=w.page.locator('.bp-component-help[role=tooltip]');expect(tip).to_have_attribute('data-stage','detail',timeout=120000);text=tip.inner_text();assert ('截面' in text or 'section' in text.lower()),text;assert title.get_attribute('aria-describedby');tip.screenshot(path=str(w.out/'loft-native-hover.png'));w.page.mouse.move(5,5);expect(tip).to_have_count(0);return text
def build_stage(w,name,expected):
 r=w.build(1,[]);rows=meshes_for(r,'loft');assert len(rows)==1 and len(r['exactBlueprint']['pins'])==1;pin=r['exactBlueprint']['pins'][0];assert pin['node']=='loft' and pin['port']=='geometry' and pin['status']=='ready',pin;m=rows[0];assert m['indices'] and len(m['indices'])%3==0 and len(m['positions'])==len(m['normals']);assert all(0<=i<len(m['positions']) for i in m['indices']);err=corner_error(m['positions'],expected['corners'],2e-5)
 assert not w.page.evaluate('quantityObserverErrors');w.no_mutation();w.fit();pixels=w.visible_pixels();assert pixels>25;w.canvas.screenshot(path=str(w.out/f'{name}-native-viewport.png'));w.page.screenshot(path=str(w.out/f'{name}-real-workbench.png'));dump(w.out/f'{name}-actual-worker.json',r)
 return {'id':m['id'],'native_meshes':len(r['meshes']),'viewport_pixels':pixels,'preview_corner_error_m':err,'display_geometry_sha':sha(json.dumps([m[k] for k in ['positions','normals','indices','edges']],separators=(',',':')).encode()),'preview_only':True}
def main(browser,args):
 fixture=HERE/'fixtures/gui-loft-inclined-slider.orbp';exp=HERE/'fixtures/gui-loft-inclined-slider-expected.json';g=json.loads(fixture.read_text());expected=json.loads(exp.read_text());wires=g['wires'];g['wires']=[];out=pathlib.Path(args.evidence);out.mkdir(parents=True,exist_ok=True);w=Workbench(browser,args.url,g,args.locale=='zh',out)
 progress={'scope':'Real native browser; generic authored graph; no AI image/geometry, no product changes','provided_candidate_head':args.head,'provided_candidate_tree':args.tree,'fixtureSHA':sha(fixture.read_bytes()),'analyticExpectationSHA':sha(exp.read_bytes()),'locale':args.locale,'stages':[]}
 def stage(name,details=None):progress['stages'].append({'stage':name,'details':details});dump(out/'progress.json',progress);print('P0_LOFT',name,json.dumps(details,ensure_ascii=False),flush=True)
 try:
  expand_canvas(w);stage('actual-file-open',{'CAD_objects':0});stage('native-hover',hover_check(w))
  for wire in wires:w.wire(wire['from_node'],wire['from_pin'],wire['to_node'],wire['to_pin'])
  pointer=w.page.evaluate('trustedLoftPointer');assert sum(r['trusted'] and r['kind']=='pin' for r in pointer)>=len(wires),pointer;stage('physical-five-wires',{'wires':w.wires,'trusted_pointer_receipts':pointer})
  field=w.node('width').locator('.bp-num-input--slider');expect(field).to_have_value('4');before=build_stage(w,'width4',expected['before']);w.preview_only_save();stage('first-native-preview',before)
  field.click();field.press('Control+a');field.type('5.5');field.press('Enter');expect(field).to_have_value('5.5');after=build_stage(w,'width55',expected['after']);assert before['display_geometry_sha']!=after['display_geometry_sha'];w.preview_only_save();stage('physical-slider-recompute',after)
  w.bake_and_reopen(1,expected['after']['volume_m3'],[('loft',-1)])
  saved=json.loads((out/'redo-native-before-cold.tomo3d.json').read_text());cold=json.loads((out/'cold.tomo3d.json').read_text());assert saved['kernelCheckpoint']==cold['kernelCheckpoint'];(raw,)=project_bodies(saved);body=json.loads(raw);stage('native-one-bake-undo-redo-cold',topology_witness(body,expected['after']))
  authored=json.loads((out/'graph.orbp').read_text());slider=next(n for n in authored['nodes'] if n['id']=='width');assert slider['params']['value']['value']==5.5 and len(authored['wires'])==len(wires);native=w.page.evaluate('nativeCalls');assert len([c for c in native if c['request']['op']=='bake_blueprint_exact'])==1;assert not w.errors and not w.page.evaluate('quantityObserverErrors');dump(out/'all-native-receipts.json',native);dump(out/'worker-wire-packets.json',w.page.evaluate('quantityWorkerPackets'));dump(out/'trusted-pointer-receipts.json',w.page.evaluate('trustedLoftPointer'))
  stage('PASS',{'physical_wires':len(w.wires),'before_analytic_volume_m3':expected['before']['volume_m3'],'after_analytic_volume_m3':expected['after']['volume_m3'],'committed_native_body_id':body['id'],'one_native_bake':True,'preview_writes':0,'cold_checkpoint_sha':sha(saved['kernelCheckpoint'].encode()),'page_errors':[]})
 except BaseException as e:
  stage('FAIL',str(e))
  try:dump(out/'failure-native-receipts.json',w.page.evaluate('nativeCalls'));dump(out/'failure-worker-packets.json',w.page.evaluate('quantityWorkerPackets'));w.page.screenshot(path=str(out/'failure.png'))
  except Exception:pass
  raise
 finally:w.page.close()
if __name__=='__main__':
 p=argparse.ArgumentParser(description=__doc__);p.add_argument('url');p.add_argument('--chromium',required=True);p.add_argument('--evidence',required=True);p.add_argument('--head',required=True);p.add_argument('--tree',required=True);p.add_argument('--locale',choices=['zh','en'],default='zh');a=p.parse_args();assert a.url.startswith('http://127.0.0.1:');expect.set_options(timeout=120000)
 with sync_playwright() as pw:
  browser=pw.chromium.launch(executable_path=a.chromium,headless=True,args=['--no-sandbox','--disable-dev-shm-usage','--use-angle=swiftshader','--enable-unsafe-swiftshader'])
  try:main(browser,a)
  finally:browser.close()
