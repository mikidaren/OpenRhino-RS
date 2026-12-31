#!/usr/bin/env python3
"""Actual candidate browser regression using the shipped roof fixture.

No CAD writes until explicit Bake. Chinese mode help and one physical
parameter change drive the native curves, Divide and three open BReps.
"""
import argparse
from contextlib import redirect_stdout
import io
import re
import json
import os
import runpy
from pathlib import Path
from urllib.parse import urlsplit
from playwright.sync_api import expect, sync_playwright

base=runpy.run_path(str(Path(__file__).with_name('blueprint-native-curve-edit-surfaces.py')))
Workbench=base['Workbench'];near=base['near'];same_points=base['same_points'];project_bodies=base['project_bodies']
NODES=['cat_loft','para_sheet','hyper_sheet']
def fixture():return json.loads(Path(__file__).with_name('fixtures').joinpath('parametric-roof-curves.orbp').read_text())
def stations(r):
    v=[v for v in r.get('blueprintVisuals',[]) if v['node']=='stations']
    assert len(v)==1 and v[0]['kind']=='points'
    pts=[[p[k] for k in 'xyz'] for p in v[0]['points']]
    assert len(pts)==9
    same_points([pts[0],pts[-1]],[[.15,.23,5],[12.15,.23,5]])
    return pts
def meshes(r):
    owners={v['entityId']:v['node'] for v in r['exactBlueprint']['visuals']}
    by_node={owners[m['id']]:m for m in r['meshes']}
    assert set(by_node)==set(NODES)
    return by_node

class Work(Workbench):
    def __init__(self,browser,url,g,zh,out):
        super().__init__(browser,url,g,zh,out)
        self.wires=[(w['from_node'],w['from_pin'],w['to_node'],w['to_pin']) for w in g['wires']]
        handle=self.page.locator('.split-handle')
        if handle.is_visible():
            pane=self.page.locator('.pane--blueprint');width=pane.bounding_box()['width'];bb=handle.bounding_box()
            x,y=bb['x']+bb['width']/2,bb['y']+bb['height']/2
            self.page.mouse.move(x,y);self.page.mouse.down();self.page.mouse.move(x-400,y,steps=8);self.page.mouse.up()
            assert pane.bounding_box()['width']>width+100
            self.page.get_by_role('button',name='全图缩放',exact=True).click()
    def mode(self,id,value,caption):
        sel=self.node(id).get_by_label('模式',exact=True)
        expect(sel).to_have_value(value)
        assert sel.locator('option:checked').inner_text()==caption
    def refuse_selected_curve_bake(self):
        self.node('cat').locator('.bp-node__header').click()
        expect(self.node('cat')).to_have_class(re.compile(r'\bis-selected\b'))
        self.page.get_by_test_id('bp-bake-btn').click()
        expect(self.page.locator('.command-bar__log-text').filter(has_text='Bake: no unambiguous current exact outputs for this selection.').last).to_be_visible()
        self.count(0);self.no_mutation()
    def bake_and_reopen(self,*args,**kwargs):
        # Inherited workflow logs a count called real_pointer_wires. This
        # fixture is already wired; preserve truth and relabel that count.
        log=io.StringIO()
        with redirect_stdout(log):super().bake_and_reopen(*args,**kwargs)
        result=json.loads(log.getvalue());result['imported_existing_wires']=result.pop('real_pointer_wires')
        print(json.dumps(result),flush=True)
    def measure(self,expected_volume,count,open_count=0):
        mark=self.page.evaluate('nativeCalls.length');self.issue('Area')
        self.page.wait_for_function("m=>nativeCalls.slice(m).some(c=>c.request.op==='inspect_mass_properties'&&c.reply.ok&&c.reply.result.report)",arg=mark,timeout=120000)
        call=self.page.evaluate("m=>nativeCalls.slice(m).find(c=>c.request.op==='inspect_mass_properties'&&c.reply.ok&&c.reply.result.report)",mark)
        report=call['reply']['result']['report'];assert report['rootCount']==3 and not report['skipped']
        assert report['coverage']['volumeM3']['notApplicable']==3 and report['totals']['volumeM3']['method']=='not_applicable'
        assert len(report['rows'])==3
        (self.out/'quantity-native-reply.json').write_text(json.dumps(call));self.page.locator('aside[aria-label="Native quantity report"]').get_by_role('button',name='Close quantity report').click()
        return report
def main(w):
    w.mode('cat','sag','垂度');w.mode('para','span','跨度／矢高');w.mode('hyper','axes','自定义平面')
    w.hover_help('cat','.bp-node__title','悬链线','非连续严格上界')
    w.hover_help('para','.bp-node__title','抛物线','真二次原生曲线')
    w.hover_help('hyper','.bp-node__title','双曲线','真有理二次原生曲线')
    low=w.build(3,['stations']);pts=stations(low);near(pts[4][2],3,.00101)
    before=meshes(low)
    w.fit();pixels=w.visible_pixels();w.page.screenshot(path=str(w.out/'roof-sag-2m.png'))
    (w.out/'sag-2-actual-receipt.json').write_text(json.dumps(low))
    w.refuse_selected_curve_bake();w.preview_only_save()
    slider=w.node('sag').locator('.bp-num-input--slider')
    slider.fill('3');slider.press('Enter');expect(slider).to_have_value('3')
    high=w.build(3,['stations']);pts3=stations(high);near(pts3[4][2],2,.00101)
    after=meshes(high)
    for key in ['para_sheet','hyper_sheet']:assert before[key]==after[key],f'Unrelated geometry changed: {key}'
    assert before['cat_loft']['positions']!=after['cat_loft']['positions']
    w.fit();pixels3=w.visible_pixels();w.page.screenshot(path=str(w.out/'roof-sag-3m.png'))
    (w.out/'sag-3-actual-receipt.json').write_text(json.dumps(high))
    g=w.graph_archive();og=fixture()
    old={n['id']:n['params'] for n in og['nodes']};new={n['id']:n['params'] for n in g['nodes']}
    old['sag']['value']['value']=3
    assert old==new
    w.preview_only_save()
    w.bake_and_reopen(3,None,[(n,-1) for n in NODES],3)
    project=json.loads((w.out/'redo-native-before-cold.tomo3d.json').read_text())
    assert len(project_bodies(project))==3 and all(json.loads(a)['shells'][0]['kind']=='open' for a in project_bodies(project))
    cold=json.loads((w.out/'cold.tomo3d.json').read_text())
    assert cold['kernelCheckpoint']==project['kernelCheckpoint']
    assert cold['projectMetadata']['blueprint']==project['projectMetadata']['blueprint']
    (w.out/'all-native-receipts.json').write_text(json.dumps(w.page.evaluate('nativeCalls')))
    print(json.dumps(dict(case='actual-roof-fixture',imported_existing_wires=10,real_slider_sag=[2,3],station_midpoint_z=[pts[4][2],pts3[4][2]],stations=9,real_curve_selected_bake_refusal=True,preview_pixels=[pixels,pixels3],untouched_other_sheets=True,three_open_shells=True,actual_cold_native_archive_equal=True)),flush=True)
if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('url');p.add_argument('--evidence',required=True);p.add_argument('--chromium',default=os.getenv('CHROMIUM_PATH','/tmp/chromium'));a=p.parse_args()
    assert urlsplit(a.url).hostname in ['127.0.0.1','localhost','::1']
    expect.set_options(timeout=120000);out=Path(a.evidence);out.mkdir(parents=True,exist_ok=True)
    with sync_playwright() as pw:
        browser=pw.chromium.launch(executable_path=a.chromium,headless=True,args=['--no-sandbox','--disable-dev-shm-usage','--use-angle=swiftshader','--enable-unsafe-swiftshader'])
        w=None
        try:w=Work(browser,a.url,fixture(),True,out);main(w)
        except Exception:
            if w:w.page.screenshot(path=str(out/'actual-failure.png'));(out/'actual-failure-receipts.json').write_text(json.dumps(w.page.evaluate('nativeCalls')))
            raise
        finally:browser.close()
