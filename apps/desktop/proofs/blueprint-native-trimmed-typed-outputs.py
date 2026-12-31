#!/usr/bin/env python3
"""Actual browser witness: native planar holes, signed thickness, BRep groups and aliases.

Use only a matching native candidate production bundle. Reuse the sixth-wave
real Workbench observer, UI pointer wires, native Save and viewport checks.
No simulated workers or mesh-derived quantity claims. Three small independent
cases constitute the two workflows (planar; typed groups + aliases).
"""
import argparse
import json
import math
import os
import re
import runpy
import time
from pathlib import Path
from urllib.parse import urlsplit
from playwright.sync_api import expect, sync_playwright

base=runpy.run_path(str(Path(__file__).with_name('blueprint-native-curve-edit-surfaces.py')))
Workbench=base['Workbench'];p=base['p'];f=base['f'];b=base['b'];n=base['n'];line=base['line'];graph=base['graph']
near=base['near'];same_points=base['same_points'];bounds=base['bounds'];world=base['world'];receipt_curve=base['receipt_curve'];project_bodies=base['project_bodies']

def vec_list(coords):return {'kind':'Vec3List','value':[p(*q)['value'] for q in coords]}
def integer(x):return {'kind':'Int','value':x}
def text(x):return {'kind':'String','value':x}
def circle(id,pos,center,radius):return n(id,'curve.circle',pos,{'center':p(*center),'radius':f(radius)})
def turn(id,pos):return n(id,'transform.rotate_axis',pos,{'origin':p(0,0,0),'axis':p(1,0,0),'angle_deg':f(30)})
def sink(id,pos,typed=True,params=None):return n(id,'output.nurbs_brep' if typed else 'output.viewport',pos,params,preview=True)

def fixture_planar():
    c=(.15,.23,.75)
    thickness=n('thickness','input.float_slider',[20,730],{'value':f(0),'min':f(-1),'max':f(1)})
    thickness['label']='Plate thickness'
    return graph('Oblique native multi-hole plate',[
        circle('outer',[20,15],c,6),circle('hole',[20,370],c,.75),
        n('copy_a','transform.move',[340,390],{'offset':vec_list([(-2,-2,0),(2,-2,0)])}),
        n('copy_b','transform.move',[340,700],{'offset':vec_list([(-2,2,0),(2,2,0)])}),
        turn('outer_turn',[340,15]),n('collector','list.collect_curves',[680,250],preview=True),
        turn('hole_turn',[1020,15]),thickness,
        n('plate','nurbs.planar_trimmed',[1020,450],{'thickness':f(0)}),
    ])

def fixture_diagrid():
    return graph('Native diagrid typed group sinks',[
        n('profile','curve.polyline',[20,30],{'points_json':text('[[4,0,0],[3.8,0,2],[3,0,4]]'),'closed':b(False)}),
        n('revolve','nurbs.revolve',[310,30]),n('panel','panel.diagrid_brep',[620,30],{'u_divs':integer(2),'v_divs':integer(8)},preview=True),
        sink('frames',[1010,10],params={'layer':text('Frame')}),sink('glass',[1010,650],params={'layer':text('Glazing'),'opacity':f(.4)}),
        sink('frames_old',[1340,10],params={'layer':text('Frame')}),sink('glass_old',[1340,650],params={'layer':text('Glazing'),'opacity':f(.4)}),
    ])

def fixture_aliases():
    return graph('Native Sweep and Cylinder aliases',[
        line('rail',[20,15],(0,0,0),(0,3,0)),line('section',[20,340],(0,0,0),(4,0,0)),
        n('sweep','nurbs.sweep1',[330,30],preview=True),
        n('cylinder','nurbs.cylinder',[330,420],{'base':p(8,0,0),'radius':f(1),'height':f(2)},preview=True),
        sink('sweep_g',[680,10],False),sink('sweep_b',[1020,10]),
        sink('cyl_g',[680,670],False),sink('cyl_b',[1020,670]),
    ])

class Work(Workbench):
    def __init__(self,*args,**kwargs):
        self.edit_mark=0;super().__init__(*args,**kwargs)
        # Give an authored multi-column fixture room using the real user
        # splitter. Inputs/outputs cannot overlap tall parameter editors.
        handle=self.page.locator('.split-handle')
        if handle.is_visible():
            pane=self.page.locator('.pane--blueprint');before=pane.bounding_box()['width'];box=handle.bounding_box()
            x,y=box['x']+box['width']/2,box['y']+box['height']/2
            self.page.mouse.move(x,y);self.page.mouse.down();self.page.mouse.move(x-400,y,steps=8);self.page.mouse.up()
            assert pane.bounding_box()['width']>before+100,"Real splitter did not enlarge Blueprint pane"
            self.page.get_by_role('button',name=self.t('Fit View','全图缩放'),exact=True).click()
    def wire(self,a,out,dest,inp):
        # Hit-test each actual pin before dragging; do not force a click
        # through another authored node. A covered fixture fails immediately.
        for node,direction,pin in [(a,"Output",out),(dest,"Input",inp)]:
            target=self.pin(node,direction,pin);expect(target).to_be_visible()
            hit=target.evaluate("""el=>{const r=el.getBoundingClientRect(),top=document.elementFromPoint(r.x+r.width/2,r.y+r.height/2)?.closest('[data-bp-pin]');return {matches:top===el,node:top?.getAttribute('data-node-id'),pin:top?.getAttribute('data-pin-id')}}""")
            assert hit['matches'],{'covered_fixture_pin':[node,direction,pin],'actual_hit':hit}
        super().wire(a,out,dest,inp)
    def no_mutation(self):
        assert not self.page.evaluate("m=>nativeCalls.slice(m).some(c=>['bake_blueprint_exact','execute'].includes(c.request.op))",self.edit_mark),'Unexpected preview write'
    def typed(self,node,dir,pin,kind):
        expect(self.pin(node,dir,pin)).to_have_attribute('data-pin-type',kind)
    def select_sinks(self,nodes):
        for i,id in enumerate(nodes):self.node(id).locator('.bp-node__header').click(modifiers=['Shift'] if i else [])
        for id in nodes:expect(self.node(id)).to_have_class(re.compile(r'\bis-selected\b'))
    def thickness(self,value):
        control=self.node('thickness').locator('.bp-num-input--slider');control.fill(str(value));control.press('Enter')
    def commit(self,r,count,selection=None):
        self.no_mutation();self.preview_only_save();mark=self.page.evaluate('nativeCalls.length')
        if selection:self.select_sinks(selection)
        self.page.get_by_test_id('bp-bake-btn' if selection else 'bp-bake-all-btn').click()
        expect(self.page.locator('.command-bar__log-text').filter(has_text=f'Bake: {count} exact B-Rep bodies in one Rust edit.').last).to_be_visible(timeout=120000)
        self.count(count)
        calls=self.page.evaluate("m=>nativeCalls.slice(m).filter(c=>c.request.op==='bake_blueprint_exact')",mark)
        assert len(calls)==1 and calls[0]['reply']['ok'],calls
        call=calls[0];outputs=call['request']['blueprint']['outputs'];assert len(outputs)==count and len({q['body'] for q in outputs})==count
        expected=sorted((pin['node'],pin['port'],i if 'memberCount' in pin else -1) for pin in r['exactBlueprint']['pins'] for i in range(pin.get('memberCount',1)))
        assert sorted((q['node'],q['port'],q.get('item',-1)) for q in outputs)==expected,(outputs,expected)
        assert call['reply']['revision']==call['request']['expectedRevision']+1
        return call
    def quantity(self,command,count,name):
        mark=self.page.evaluate('nativeCalls.length');self.issue(command)
        self.page.wait_for_function("m=>nativeCalls.slice(m).some(c=>c.request.op==='inspect_mass_properties'&&c.reply.ok&&c.reply.result.report)",arg=mark,timeout=120000)
        call=self.page.evaluate("m=>nativeCalls.slice(m).find(c=>c.request.op==='inspect_mass_properties'&&c.reply.ok&&c.reply.result.report)",mark)
        report=call['reply']['result']['report'];assert report['rootCount']==count and not report['skipped'],report
        (self.out/f'{name}-quantity-native-reply.json').write_text(json.dumps(call,ensure_ascii=False),encoding='utf-8')
        self.page.locator('aside[aria-label="Native quantity report"]').get_by_role('button',name='Close quantity report').click()
        return report
    def undo_to_empty(self,rev,name):
        self.issue('Undo');self.count(0);undone=self.save(record_path=self.out/f'{name}-undone.tomo3d.json')
        assert undone['kernelRevision']==rev+1 and project_bodies(undone)==[]
        self.edit_mark=self.page.evaluate('nativeCalls.length');return undone
    def cold_cycle(self,before,count,tag):
        rev=before['kernelRevision'];archives=project_bodies(before);assert len(archives)==count
        self.undo_to_empty(rev,tag);redone_path=self.out/f'{tag}-original-redo.tomo3d.json'
        self.issue('Redo');self.count(count);redone=self.save(record_path=redone_path)
        assert redone['kernelRevision']==rev+2 and project_bodies(redone)==archives
        cold=self.browser.new_page(locale='zh-CN' if self.zh else 'en-US',viewport={'width':1920,'height':1200},accept_downloads=True)
        cold.set_default_timeout(120000);cold.add_init_script(base['OBSERVE']);errors=[];cold.on('pageerror',lambda e:errors.append(str(e)))
        try:
            cold.goto(self.url,wait_until='domcontentloaded',timeout=120000)
            cold.get_by_label('Open TOMO3D project').set_input_files(str(redone_path.resolve()),timeout=120000)
            deadline=time.monotonic()+120;stage=None
            while time.monotonic()<deadline:
                stage=cold.evaluate("()=>nativeCalls.find(c=>c.request.op==='stage_open'&&c.reply.ok)")
                if stage:break
                time.sleep(.25)
            assert stage and stage['request']['archive']==redone['kernelCheckpoint'] and stage['reply']['revision']==rev+2
            self.count(count,cold);saved=self.save(cold,record_path=self.out/f'{tag}-cold.tomo3d.json')
            assert saved['kernelRevision']==rev+2 and saved['kernelCheckpoint']==redone['kernelCheckpoint'] and project_bodies(saved)==archives
            assert saved['projectMetadata']['blueprint']==redone['projectMetadata']['blueprint']
            calls=cold.evaluate('nativeCalls');assert not any(c['request']['op'] in ['execute','bake_blueprint_exact'] for c in calls) and not errors and not self.errors
            (self.out/f'{tag}-cold-native-receipts.json').write_text(json.dumps(calls),encoding='utf-8');cold.screenshot(path=str(self.out/f'{tag}-cold.png'))
        finally:cold.close()
        return redone

def metric(report,key,expected):
    q=report['totals'][key]
    if 'value' in q:near(q['value'],expected,1e-7)
    else:assert q['lower']<=expected<=q['upper'],q
    return q

def body_of(project):
    archives=project_bodies(project);assert len(archives)==1;return json.loads(archives[0])

def check_plate(body,holes,thickness):
    assert body['schema']=='tomo.brep/2';assert body['shells'][0]['kind']==('open' if thickness==0 else 'outer')
    caps=[face for face in body['faces'] if face['surface']['kind']=='plane'];assert len(caps)==(1 if thickness==0 else 2)
    assert all(len(face['inner_loops'])==holes for face in caps),[(face['id'],face['inner_loops']) for face in caps]
    normal=(0,-.5,math.sqrt(3)/2);center=(.15,.23*math.sqrt(3)/2-.75*.5,.23*.5+.75*math.sqrt(3)/2)
    placement=body['placement'];same_points([[placement['normal'][k] for k in 'xyz'],[placement['origin'][k] for k in 'xyz']],[normal,center],1e-8)
    heights=[]
    for vert in body['vertices']:
        q=vert['position'];world_pos=[placement['origin'][k]+sum(q[axis]*placement[frame][k] for axis,frame in zip('xyz',['x_axis','y_axis','normal'])) for k in 'xyz']
        heights.append(sum((world_pos[i]-center[i])*normal[i] for i in range(3)))
    near(min(heights),min(0,-thickness),1e-8);near(max(heights),max(0,-thickness),1e-8)

def preview_plane(r,thickness):
    assert len(r['meshes'])==1
    center=(.15,.23*math.sqrt(3)/2-.75*.5,.23*.5+.75*math.sqrt(3)/2);normal=(0,-.5,math.sqrt(3)/2)
    heights=[sum((q[i]-center[i])*normal[i] for i in range(3)) for q in r['meshes'][0]['positions']]
    near(min(heights),min(0,-thickness),1e-6);near(max(heights),max(0,-thickness),1e-6)

def planar_case(w):
    original={q['id']:q['params'] for q in fixture_planar()['nodes'] if q['id']!='thickness'}
    w.hover_help('plate','.bp-node__title','修剪平面曲面','内孔')
    w.typed('collector','Output','curves','CurveList');w.typed('plate','Input','holes','CurveList');w.typed('plate','Output','brep','Brep')
    w.wire('hole','curve','copy_a','geometry');w.wire('hole','curve','copy_b','geometry');w.wire('copy_a','geometry','collector','c0')
    r=w.build(0,['collector']);v=receipt_curve(r,'collector','curves');assert len(v['curves'])==2 and not r['exactBlueprint']['pins']
    for c,(x,y) in zip(v['curves'],[(-1.85,-1.77),(2.15,-1.77)]):
        for px,py,pz in world(c):near(math.hypot(px-x,py-y),.75);near(pz,.75)
    w.curve_only_bake_refusal();w.preview_only_save()
    w.wire('outer','curve','outer_turn','geometry');w.wire('collector','curves','hole_turn','geometry')
    w.wire('outer_turn','geometry','plate','outer_curve');w.wire('hole_turn','geometry','plate','holes');w.wire('thickness','value','plate','thickness');w.eye('plate',True)
    r=w.build(1,[]);preview_plane(r,0);w.fit();pixels=w.visible_pixels();w.page.screenshot(path=str(w.out/'two-hole-sheet-preview.png'))
    first=w.commit(r,1);sheet=w.save(record_path=w.out/'two-hole-actual-sheet.tomo3d.json');check_plate(body_of(sheet),2,0)
    area=w.quantity('Area',1,'two-hole-sheet');metric(area,'areaM2',(36-2*.75**2)*math.pi);assert area['coverage']['volumeM3']['notApplicable']==1
    (w.out/'sheet-bake-native-reply.json').write_text(json.dumps(first));w.undo_to_empty(sheet['kernelRevision'],'two-hole-sheet')
    w.wire('copy_b','geometry','collector','c1');r=w.build(1,[]);preview_plane(r,0)
    w.thickness(.5);r=w.build(1,[]);preview_plane(r,.5)
    w.thickness(-.35);r=w.build(1,[]);preview_plane(r,-.35)
    w.thickness(.5);r=w.build(1,[]);preview_plane(r,.5)
    saved_graph=w.graph_archive();assert all(q['params']==original[q['id']] for q in saved_graph['nodes'] if q['id'] in original);assert next(q for q in saved_graph['nodes'] if q['id']=='thickness')['params']['value']==f(.5)
    w.fit();solid_pixels=w.visible_pixels();w.page.screenshot(path=str(w.out/'four-hole-solid-preview.png'))
    second=w.commit(r,1);solid=w.save(record_path=w.out/'four-hole-actual-solid.tomo3d.json');check_plate(body_of(solid),4,.5)
    report=w.quantity('Volume',1,'four-hole-solid');volume=metric(report,'volumeM3',(36-4*.75**2)*math.pi*.5);(w.out/'solid-bake-native-reply.json').write_text(json.dumps(second));w.cold_cycle(solid,1,'four-hole')
    print(json.dumps(dict(case='planar',two_hole_area=area['totals']['areaM2'],four_hole_volume=volume,sheet_pixels=pixels,solid_pixels=solid_pixels,two_explicit_atomic_bakes=True,signed_preview=[0,.5,-.35,.5],untouched_sources=True,original_native_cold=True)),flush=True)

def groups(r):return {p['port']:p.get('memberCount',1) for p in r['exactBlueprint']['pins']}

def diagrid_case(w,frames,glass,frame_volume=None):
    w.typed('revolve','Output','brep','Brep');w.typed('panel','Input','brep','Brep');w.typed('panel','Output','frames_brep','BrepList');w.typed('panel','Output','glass_brep','BrepList');w.typed('frames','Input','brep','Brep');w.typed('glass','Input','brep','Brep')
    w.wire('profile','curve','revolve','curve');w.wire('revolve','brep','panel','brep');w.wire('panel','frames_brep','frames','brep');w.wire('panel','glass_brep','glass','brep')
    r=w.build(frames+glass,[]);assert groups(r)=={'frames_brep':frames,'glass_brep':glass}
    w.wire('panel','frames','frames_old','brep');w.wire('panel','glass','glass_old','brep');r=w.build(frames+glass,[])
    gs=groups(r);assert len(gs)==2
    frame_port=next(k for k in gs if k in ['frames_brep','frames']);glass_port=next(k for k in gs if k in ['glass_brep','glass']);assert gs=={frame_port:frames,glass_port:glass}
    for port,count in gs.items():assert len([v for v in r['exactBlueprint']['visuals'] if v['node']=='panel' and v['port']==port])==count
    w.graph_archive();w.fit();pixels=w.visible_pixels();w.page.screenshot(path=str(w.out/'typed-group-preview.png'))
    call=w.commit(r,frames+glass,['frames','frames_old','glass','glass_old']);saved=w.save(record_path=w.out/'typed-groups-native.tomo3d.json');archives=[json.loads(a) for a in project_bodies(saved)];bodies={q['id']:q for q in archives};outputs=call['request']['blueprint']['outputs'];assert set(bodies)=={o['body'] for o in outputs}
    owners={o['body']:o['port'] for o in outputs};assert sum(q['shells'][0]['kind']=='outer' for q in archives)==frames and sum(q['shells'][0]['kind']=='open' for q in archives)==glass
    assert all(bodies[o['body']]['shells'][0]['kind']==('outer' if o['port']==frame_port else 'open') for o in outputs)
    report=w.quantity('Volume',frames+glass,'typed-groups');assert report['coverage']['volumeM3']['notApplicable']==glass and report['coverage']['volumeM3']['available']==frames
    measured_frames=[q['metrics']['volumeM3']['value'] for q in report['rows'] if owners[q['entityId']]==frame_port];assert len(measured_frames)==frames and min(measured_frames)>0;metric(report,'volumeM3',sum(measured_frames))
    if frame_volume is not None:metric(report,'volumeM3',frame_volume)
    (w.out/'typed-groups-bake-native-reply.json').write_text(json.dumps(call));w.cold_cycle(saved,frames+glass,'typed-groups')
    print(json.dumps(dict(case='diagrid',frames=frames,glass=glass,closed_frame_volume=report['totals']['volumeM3'],typed_legacy_alias_unique=True,real_pointer_wires=6,render_pixels=pixels,bake_requests=1,original_native_cold=True)),flush=True)

def aliases_case(w):
    for id in ['sweep','cylinder']:w.typed(id,'Output','geometry','Geometry');w.typed(id,'Output','brep','Brep')
    w.wire('rail','curve','sweep','rail');w.wire('section','curve','sweep','profile');w.wire('sweep','geometry','sweep_g','geometry');w.wire('sweep','brep','sweep_b','brep');w.wire('cylinder','geometry','cyl_g','geometry');w.wire('cylinder','brep','cyl_b','brep')
    r=w.build(2,[]);assert len(r['exactBlueprint']['pins'])==2 and {q['node'] for q in r['exactBlueprint']['pins']}=={'sweep','cylinder'}
    w.graph_archive();w.fit();pixels=w.visible_pixels();w.page.screenshot(path=str(w.out/'aliases-preview.png'))
    call=w.commit(r,2,['sweep_g','sweep_b','cyl_g','cyl_b']);saved=w.save(record_path=w.out/'aliases-native.tomo3d.json');bodies={q['id']:q for q in map(json.loads,project_bodies(saved))};outputs=call['request']['blueprint']['outputs'];assert len(outputs)==2 and set(bodies)=={o['body'] for o in outputs}
    for o in outputs:assert bodies[o['body']]['shells'][0]['kind']==('open' if o['node']=='sweep' else 'outer')
    report=w.quantity('Volume',2,'aliases');metric(report,'volumeM3',2*math.pi);assert report['coverage']['volumeM3']['notApplicable']==1
    (w.out/'aliases-bake-native-reply.json').write_text(json.dumps(call));w.cold_cycle(saved,2,'aliases')
    print(json.dumps(dict(case='aliases',real_pointer_wires=6,unique_baked_bodies=2,volume=report['totals']['volumeM3'],four_selected_sinks_two_outputs=True,render_pixels=pixels,original_native_cold=True)),flush=True)

if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('url');parser.add_argument('--chromium',default=os.getenv('CHROMIUM_PATH','/tmp/chromium'));parser.add_argument('--evidence',required=True)
    parser.add_argument('--case',choices=['planar','diagrid','aliases']);parser.add_argument('--frames',type=int);parser.add_argument('--glass',type=int);parser.add_argument('--frame-volume',type=float,help='Expected actual native mass from the separately verified candidate direct fixture')
    args=parser.parse_args();assert urlsplit(args.url).hostname in ['127.0.0.1','localhost','::1']
    if args.case in (None,'diagrid') and (not args.frames or not args.glass):parser.error('Diagrid expected member counts require the actual matching native fixture replay; supply --frames and --glass.')
    expect.set_options(timeout=120000)
    with sync_playwright() as pw:
        for name,fixture,case,zh in [('planar',fixture_planar,planar_case,True),('diagrid',fixture_diagrid,lambda w:diagrid_case(w,args.frames,args.glass,args.frame_volume),False),('aliases',fixture_aliases,aliases_case,False)]:
            if args.case and args.case!=name:continue
            browser=pw.chromium.launch(executable_path=args.chromium,headless=True,args=['--no-sandbox','--disable-dev-shm-usage','--use-angle=swiftshader','--enable-unsafe-swiftshader']);out=Path(args.evidence)/name;out.mkdir(parents=True,exist_ok=True);w=None
            try:w=Work(browser,args.url,fixture(),zh,out);case(w)
            finally:browser.close()
