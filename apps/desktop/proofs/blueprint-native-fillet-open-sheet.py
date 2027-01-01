#!/usr/bin/env python3
"""Actual native Fillet Corners witness: editable line/arc profile and open sheet.

The reusable .orbp is wired. For the browser witness load a copy with only
its wires and two terminal preview flags cleared, then rebuild via real
pointer drags. No simulated worker, force-click or mesh-derived quantities.
The script requires a candidate that has native Fillet Corners enabled.
"""
import argparse
import copy
import json
import math
import os
import re
import runpy
from pathlib import Path
from urllib.parse import urlsplit
from playwright.sync_api import expect, sync_playwright
base=runpy.run_path(str(Path(__file__).with_name('blueprint-native-curve-edit-surfaces.py')))
Workbench=base['Workbench'];near=base['near'];same_points=base['same_points'];world=base['world'];receipt_curve=base['receipt_curve'];project_bodies=base['project_bodies']
START=(0,0,0);END=(4,3,0)
def fixture():return json.loads(Path(__file__).with_name('fixtures').joinpath('native-fillet-open-sheet.orbp').read_text())
def graph_for_wiring():
    g=fixture();g['wires']=[]
    for node in g['nodes']:
        if node['id'] in ['divide','sheet']:node['preview']=False
    return g
def path_witness(pts,r):
    assert len(pts)>6
    same_points([pts[0],pts[-1]],[START,END],1e-6)
    arc=[]
    for x,y,z in pts:
        near(z,0,1e-6)
        if abs(y)<=1e-6 and -1e-6<=x<=4-r+1e-6:continue
        if abs(x-4)<=1e-6 and r-1e-6<=y<=3+1e-6:continue
        assert 4-r-1e-6<=x<=4+1e-6 and -1e-6<=y<=r+1e-6,(x,y)
        near(math.hypot(x-(4-r),y-r),r,1e-6);arc.append((x,y,z))
    assert len(arc)>2,'An actual sampled native arc is required'
    targets=[(4-r,0,0),(4,r,0)]
    # A display sampler need not emit exact knots. Assert both analytical
    # tangencies lie on actual rendered line/arc segment junctions to the
    # native chord tolerance; exact knots/control representation are separately
    # certified by the native Rust regression, not invented from these samples.
    def segdist(q,a,b):
        ab=[bv-av for av,bv in zip(a,b)];d=sum(t*t for t in ab)
        t=max(0,min(1,sum((q[i]-a[i])*ab[i] for i in range(3))/d)) if d else 0
        return math.dist(q,[a[i]+t*ab[i] for i in range(3)])
    contact=[min(segdist(t,a,b) for a,b in zip(pts,pts[1:])) for t in targets]
    assert max(contact)<=.00101,contact
    return {'radius_m':r,'analytic_tangent_points':targets,'actual_display_tangent_distance_m':contact,'actual_arc_samples':len(arc)}
def stations(r):
    v=[v for v in r.get('blueprintVisuals',[]) if v['node']=='divide']
    assert len(v)==1 and v[0]['kind']=='points'
    pts=[[p[k] for k in 'xyz'] for p in v[0]['points']]
    assert len(pts)==9
    same_points([pts[0],pts[-1]],[START,END])
    return pts
class Work(Workbench):
    def __init__(self,*args,**kwargs):
        super().__init__(*args,**kwargs)
        handle=self.page.locator('.split-handle')
        if handle.is_visible():
            pane=self.page.locator('.pane--blueprint');width=pane.bounding_box()['width'];bb=handle.bounding_box()
            x,y=bb['x']+bb['width']/2,bb['y']+bb['height']/2
            self.page.mouse.move(x,y);self.page.mouse.down();self.page.mouse.move(x-400,y,steps=8);self.page.mouse.up()
            assert pane.bounding_box()['width']>width+100
            self.page.get_by_role('button',name='全图缩放',exact=True).click()
    def wire(self,a,out,dest,inp):
        for id,direction,pin in [(a,'Output',out),(dest,'Input',inp)]:
            el=self.pin(id,direction,pin);expect(el).to_be_visible()
            assert el.evaluate("el=>{const r=el.getBoundingClientRect();return document.elementFromPoint(r.x+r.width/2,r.y+r.height/2)?.closest('[data-bp-pin]')===el}"),('covered fixture pin',id,pin)
        super().wire(a,out,dest,inp)
    def refuse_selected_curve_bake(self,has_body):
        self.node('fillet').locator('.bp-node__header').click()
        expect(self.node('fillet')).to_have_class(re.compile(r'\bis-selected\b'))
        self.page.get_by_test_id('bp-bake-btn').click()
        message='Bake: no unambiguous current exact outputs for this selection.' if has_body else 'Bake: compile a current supported exact Blueprint output first.'
        expect(self.page.locator('.command-bar__log-text').filter(has_text=message).last).to_be_visible()
        self.count(0);self.no_mutation()
    def measure(self,expected_volume,count,open_count=0):
        mark=self.page.evaluate('nativeCalls.length');self.issue('Area')
        self.page.wait_for_function("m=>nativeCalls.slice(m).some(c=>c.request.op==='inspect_mass_properties'&&c.reply.ok&&c.reply.result.report)",arg=mark,timeout=120000)
        call=self.page.evaluate("m=>nativeCalls.slice(m).find(c=>c.request.op==='inspect_mass_properties'&&c.reply.ok&&c.reply.result.report)",mark)
        report=call['reply']['result']['report'];assert report['rootCount']==1 and not report['skipped']
        assert report['coverage']['volumeM3']['notApplicable']==1 and report['totals']['volumeM3']['method']=='not_applicable'
        area=report['totals']['areaM2'];expected=2*(7-2*.75+math.pi*.75/2)
        # Check the actual numerical value/interval where available. Record a
        # native unavailable result as such, never promote it to a mesh area.
        if 'value' in area:near(area['value'],expected,1e-5)
        elif 'lower' in area and 'upper' in area:assert area['lower']<=expected<=area['upper'],area
        else:assert report['coverage']['areaM2']['unavailable']==1,area
        (self.out/'area-native-reply.json').write_text(json.dumps(call));self.page.locator('aside[aria-label="Native quantity report"]').get_by_role('button',name='Close quantity report').click()
        return report
def main(w):
    for id,direction,pin,kind in [('source','Output','curve','Curve'),('fillet','Input','curve','Curve'),('fillet','Input','radius','Float'),('fillet','Output','curve','Curve'),('divide','Input','curve','Curve'),('sheet','Input','curve','Curve')]:
        expect(w.pin(id,direction,pin)).to_have_attribute('data-pin-type',kind)
    # Fresh nodes expose only the two physical inputs; old graphs keep their
    # saved samples wire under the compatibility metadata.
    active=w.node('fillet').locator('[data-bp-pin][data-pin-dir="Input"]').evaluate_all("els=>els.map(el=>el.getAttribute('data-pin-id'))")
    assert active==['curve','radius'],active
    w.hover_help('fillet','.bp-node__title','曲线圆角','半径')
    w.wire('source','curve','fillet','curve');w.wire('radius','value','fillet','radius')
    low=w.build(0,['fillet']);actual_low=world(receipt_curve(low,'fillet'));wlow=path_witness(actual_low,.5)
    (w.out/'radius-0.5-native-receipt.json').write_text(json.dumps(low));w.fit();pixels=w.visible_pixels();w.page.screenshot(path=str(w.out/'radius-0.5-native-preview.png'))
    w.refuse_selected_curve_bake(False)
    control=w.node('radius').locator('.bp-num-input--slider');control.fill('0.75');control.press('Enter')
    high=w.build(0,['fillet']);actual_high=world(receipt_curve(high,'fillet'));whigh=path_witness(actual_high,.75)
    assert actual_high!=actual_low
    (w.out/'radius-0.75-native-receipt.json').write_text(json.dumps(high));w.fit();pixels75=w.visible_pixels();w.page.screenshot(path=str(w.out/'radius-0.75-native-preview.png'))
    w.eye('fillet',False);w.build(0,[]);w.eye('fillet',True);restored=w.build(0,['fillet'])
    assert world(receipt_curve(restored,'fillet'))==actual_high
    w.preview_only_save()
    w.wire('fillet','curve','divide','curve');w.eye('divide',True);r=w.build(0,['divide']);pts=stations(r)
    (w.out/'divide-native-receipt.json').write_text(json.dumps(r));w.page.screenshot(path=str(w.out/'divide-native-preview.png'))
    w.wire('fillet','curve','sheet','curve');w.eye('sheet',True);r=w.build(1,['divide'])
    assert stations(r)==pts and r['exactBlueprint']['pins'][0]['node']=='sheet'
    w.refuse_selected_curve_bake(True)
    g=w.graph_archive();expected=fixture();nodes={n['id']:n['params'] for n in expected['nodes']};nodes['radius']['value']['value']=.75
    assert {n['id']:n['params'] for n in g['nodes']}==nodes
    w.preview_only_save()
    w.bake_and_reopen(1,None,[('sheet',-1)],1)
    p=json.loads((w.out/'redo-native-before-cold.tomo3d.json').read_text());archives=project_bodies(p)
    assert len(archives)==1 and json.loads(archives[0])['shells'][0]['kind']=='open'
    cold=json.loads((w.out/'cold.tomo3d.json').read_text())
    assert cold['kernelCheckpoint']==p['kernelCheckpoint'] and cold['projectMetadata']['blueprint']==p['projectMetadata']['blueprint']
    (w.out/'all-native-receipts.json').write_text(json.dumps(w.page.evaluate('nativeCalls')))
    print(json.dumps(dict(case='fillet-open-sheet',real_pointer_wires=len(w.wires),radius_controls=[.5,.75],actual_curve_witnesses=[wlow,whigh],real_pixels=[pixels,pixels75],stations=9,curve_selected_bake_refused=True,open_shell=True,original_download_cold_archive_equal=True)),flush=True)
if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('url');parser.add_argument('--evidence',required=True);parser.add_argument('--chromium',default=os.getenv('CHROMIUM_PATH','/tmp/chromium'));args=parser.parse_args()
    assert urlsplit(args.url).hostname in ['127.0.0.1','localhost','::1']
    expect.set_options(timeout=120000);out=Path(args.evidence);out.mkdir(parents=True,exist_ok=True)
    with sync_playwright() as pw:
        browser=pw.chromium.launch(executable_path=args.chromium,headless=True,args=['--no-sandbox','--disable-dev-shm-usage','--use-angle=swiftshader','--enable-unsafe-swiftshader']);w=None
        try:w=Work(browser,args.url,graph_for_wiring(),True,out);main(w)
        except Exception:
            if w:w.page.screenshot(path=str(out/'actual-failure.png'));(out/'actual-failure-native-receipts.json').write_text(json.dumps(w.page.evaluate('nativeCalls')))
            raise
        finally:browser.close()
