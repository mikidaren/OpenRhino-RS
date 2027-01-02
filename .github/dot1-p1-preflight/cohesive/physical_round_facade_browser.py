"""Real browser UI: oblique native planar face with actual circular aperture."""
import argparse,json,math,types
from pathlib import Path
from playwright.sync_api import expect,sync_playwright
from physical_loft_browser import Workbench,expand_canvas,dump,sha,project_bodies
def f(value):return {'kind':'Float','value':value}
def i(value):return {'kind':'Int','value':value}
def v(x,y,z):return dict(x=x,y=y,z=z)
def n(id,kind,x,y,params,preview=False):return dict(id=id,kind=kind,position=[x,y],params=params,preview=preview)
t=math.radians(30);plane=dict(origin=v(.15,.23,.75),x_axis=v(1,0,0),y_axis=v(0,math.cos(t),math.sin(t)),normal=v(0,-math.sin(t),math.cos(t)))
def rect(id,x,y,w,d):return n(id,'curve.rectangle_plane',x,y,dict(plane={'kind':'Plane','value':plane},width=f(w),depth=f(d)))
nodes=[rect('outer',0,0,4,3),n('hole','curve.circle_plane',0,300,dict(plane={'kind':'Plane','value':plane},radius=f(.7))),n('sheet','nurbs.planar_trimmed',300,0,dict(thickness=f(0))),
       n('clearance','input.float_slider',300,300,dict(value=f(0),min=f(0),max=f(.1))),
       n('grid','panel.diagrid_brep',600,0,dict(u_divs=i(4),v_divs=i(4),inset_glass=f(0)),True),
       n('frames','output.viewport',900,0,dict(r=i(230),g=i(70),b=i(60)),True),
       n('panes','output.viewport',900,330,dict(r=i(230),g=i(70),b=i(60)),True)]
wires=[('outer','curve','sheet','outer_curve'),('hole','curve','sheet','holes'),('sheet','brep','grid','brep'),('clearance','value','grid','inset_glass'),('grid','frames','frames','geometry'),('grid','glass','panes','geometry')]
def measure(self,ignored,count,open_count):
    mark=self.page.evaluate('nativeCalls.length');self.issue('Volume')
    self.page.wait_for_function("m=>nativeCalls.slice(m).some(c=>c.request.op==='inspect_mass_properties'&&c.reply.ok&&c.reply.result.report)",arg=mark,timeout=120000)
    call=self.page.evaluate("m=>nativeCalls.slice(m).find(c=>c.request.op==='inspect_mass_properties'&&c.reply.ok&&c.reply.result.report)",mark)
    report=call['reply']['result']['report'];assert report['rootCount']==count
    b=self.page.evaluate("nativeCalls.find(c=>c.request.op==='bake_blueprint_exact').request.blueprint.outputs")
    glass={o['body'] for o in b if o['port'] in ('glass','glass_brep')}
    rows=report['rows'];assert len(glass)==open_count
    total=sum(r['metrics']['areaM2']['value'] for r in rows if r['entityId'] in glass)
    assert abs(total-8.501960720134406)<1e-8,total
    assert report['coverage']['volumeM3']['notApplicable']==open_count
    assert report['totals']['volumeM3']['value']>0
    dump(self.out/'quantity-native-reply.json',call)
    self.page.locator('aside[aria-label="Native quantity report"]').get_by_role('button',name='Close quantity report').click()
    return report
def run(browser,a):
    out=Path(a.evidence);out.mkdir(parents=True,exist_ok=True)
    w=Workbench(browser,a.url,dict(version='1.0',name='Native planar facade',description='Synthetic circular aperture with actual annular rails',nodes=nodes,wires=[]),True,out)
    try:
        expand_canvas(w);w.hover_help('grid','.bp-node__title','圆弧','玻璃')
        for wire in wires:w.wire(*wire)
        before=w.build(58,[]);w.preview_only_save();dump(out/'zero-inset-native-worker.json',before)
        slider=w.node('clearance').locator('.bp-num-input--slider');expect(slider).to_have_value('0')
        slider.click();slider.press('Control+a');slider.type('0.04');slider.press('Enter');expect(slider).to_have_value('0.04')
        r=w.build(a.frames+a.glass,[]);w.preview_only_save();dump(out/'actual-native-worker.json',r)
        assert before['meshes']!=r['meshes']
        trusted=w.page.evaluate('trustedLoftPointer');assert sum(p['trusted'] and p['kind']=='pin' for p in trusted)>=len(wires)
        w.measure=types.MethodType(measure,w)
        w.bake_and_reopen(a.frames+a.glass,0.,[('grid',i) for i in range(a.frames)]+[('grid',i) for i in range(a.glass)],a.glass)
        warm=json.loads((out/'redo-native-before-cold.tomo3d.json').read_text());cold=json.loads((out/'cold.tomo3d.json').read_text());assert warm['kernelCheckpoint']==cold['kernelCheckpoint']
        bodies=[json.loads(body) for body in project_bodies(warm)]
        assert sum(b['shells'][0]['kind']=='open' for b in bodies)==a.glass and sum(b['shells'][0]['kind']=='outer' for b in bodies)==a.frames
        circular_glass=[edge for b in bodies if b['shells'][0]['kind']=='open' for edge in b['edges'] if edge['curve']['kind']=='arc']
        assert len(circular_glass)>2 and all(abs(e['curve']['radius']-.74)<1e-8 for e in circular_glass)
        curved_rods={b['id'] for b in bodies if b['shells'][0]['kind']=='outer' and any(e['curve']['kind']=='arc' for e in b['edges'])}
        report=json.loads((out/'quantity-native-reply.json').read_text())['reply']['result']['report']
        volume=sum(r['metrics']['volumeM3']['value'] for r in report['rows'] if r['entityId'] in curved_rods)
        assert curved_rods and abs(volume-2*math.pi*.7*.12*.18)<1e-8
        dump(out/'analytic-witness.json',dict(glass_arc_edges=len(circular_glass),annular_rods=len(curved_rods),native_annular_volume_m3=volume))

        archived=json.loads((out/'graph.orbp').read_text());clearance=next(n for n in archived['nodes'] if n['id']=='clearance')
        assert abs(clearance['params']['value']['value']-.04)<1e-12
        dump(out/'all-native-receipts.json',w.page.evaluate('nativeCalls'));dump(out/'trusted-pointer.json',trusted)
        assert not w.errors and not w.page.evaluate('quantityObserverErrors')
        result=dict(head=a.head,tree=a.tree,physical_wires=len(wires),frames=a.frames,glass=a.glass,glass_area_m2=8.501960720134406,physical_inset_m=.04,cold_checkpoint_sha=sha(warm['kernelCheckpoint'].encode()))
        dump(out/'PASS.json',result);print(json.dumps(result),flush=True)
    except BaseException:
        try:w.page.screenshot(path=str(out/'failure.png'));dump(out/'failure-native-calls.json',w.page.evaluate('nativeCalls'))
        except Exception:pass
        raise
    finally:w.page.close()
if __name__=='__main__':
    p=argparse.ArgumentParser();p.add_argument('url')
    for setting in ['chromium','evidence','head','tree']:p.add_argument('--'+setting,required=True)
    for setting in ['frames','glass']:p.add_argument('--'+setting,required=True,type=int)
    a=p.parse_args();assert a.url.startswith('http://127.0.0.1:');expect.set_options(timeout=120000)
    with sync_playwright() as pw:
        b=pw.chromium.launch(executable_path=a.chromium,headless=True,args=['--no-sandbox','--disable-dev-shm-usage','--use-angle=swiftshader','--enable-unsafe-swiftshader'])
        try:run(b,a)
        finally:b.close()
