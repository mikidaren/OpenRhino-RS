#!/usr/bin/env python3
"""Actual Chromium witness for native Rebuild, Sub Curve and open extrusion.

These synthetic graphs are wired by real mouse actions. Compare display
positions with mathematical witnesses, not display-derived solid quantities.
Use a matching candidate's actual kernel and production bundle.
"""
import argparse
import json
import math
import os
from pathlib import Path
import runpy
from urllib.parse import urlsplit
from playwright.sync_api import expect,sync_playwright

base=runpy.run_path(str(Path(__file__).with_name('blueprint-native-curve-edit-surfaces.py')))
Workbench=base['Workbench'];n=base['n'];p=base['p'];f=base['f'];b=base['b'];line=base['line'];graph=base['graph']
world=base['world'];near=base['near'];same_points=base['same_points'];receipt_curve=base['receipt_curve'];project_bodies=base['project_bodies']
SPLINE=[(.15,.23,.75),(1.2,2,1.5),(2.4,-.5,2.7),(5.1,3.4,.65)]
WEIGHTS=[1,2,.75,1]
CENTER=(.15,.23,.75)
def integer(v):return {'kind':'Int','value':v}
def text(v):return {'kind':'String','value':v}
def rebuild(id,pos):return n(id,'nurbs.rebuild_curve',pos,{'degree':integer(3),'ctrl_count':integer(8)},preview=True)
def subset(id,pos,t0,t1):return n(id,'curve.sub_curve',pos,{'t0':f(t0),'t1':f(t1)},preview=True)
def divide(id,pos,count):return n(id,'list.curve_divide',pos,{'count':integer(count)},preview=False)
def dot(a,b):return sum(x*y for x,y in zip(a,b))
def cross(a,b):return (a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0])
def unit(a):return tuple(x/math.sqrt(dot(a,a)) for x in a)
def scale(a,s):return tuple(x*s for x in a)
def minus(a,b):return tuple(x-y for x,y in zip(a,b))
def xyz(a):return dict(zip('xyz',a))
NORMAL=unit((.2,.3,.9));XAXIS=unit(minus((1,0,0),scale(NORMAL,NORMAL[0])));YAXIS=cross(NORMAL,XAXIS)
def rational(t):
    basis=[(1-t)**3,3*t*(1-t)**2,3*t*t*(1-t),t**3]
    weighted=[w*a for w,a in zip(WEIGHTS,basis)]
    return [sum(v[i]*a for v,a in zip(SPLINE,weighted))/sum(weighted) for i in range(3)]
def fixture_edits():
    return graph('Rational and periodic Rebuild; exact Sub Curve',[
        n('spline','nurbs.curve_high_degree',[20,20],{'degree':integer(3),'points_json':text(json.dumps(SPLINE)),'weights_json':text(json.dumps(WEIGHTS))}),
        rebuild('fit',[360,25]),subset('trim',[360,340],.2,.8),divide('points',[700,340],5),
        n('circle','curve.circle',[20,650],{'center':p(*CENTER),'radius':f(3)}),rebuild('periodic',[360,650]),
        line('line',[20,1050],CENTER,(4.15,.23,.75)),rebuild('linefit',[360,1050]),subset('short',[700,1050],.995,1),divide('shortpts',[1040,1050],3),
    ])
def fixture_arc():
    return graph('Tilted analytic arc and open native wall',[
        n('circle','curve.circle_plane',[20,20],{'plane':{'kind':'Plane','value':{'origin':xyz(CENTER),'x_axis':xyz(XAXIS),'y_axis':xyz(YAXIS),'normal':xyz(NORMAL)}},'radius':f(2)}),
        subset('arc',[360,20],.125,.625),
        n('wall','solid.extrude',[700,20],{'direction':p(*scale(NORMAL,2)),'cap':b(False)}),
    ])
def point_values(r,id):
    vals=[v for v in r.get('blueprintVisuals',[]) if v['node']==id]
    assert len(vals)==1 and vals[0]['kind']=='points',vals
    return [[v[k] for k in 'xyz'] for v in vals[0]['points']]
def sample(r,id):return world(receipt_curve(r,id))
def expect_params(w,fixture):
    saved=w.graph_archive()
    assert {v['id']:v['params'] for v in saved['nodes']}=={v['id']:v['params'] for v in fixture['nodes']}
    return saved
class Work(Workbench):
    def __init__(self,*args,**kwargs):
        super().__init__(*args,**kwargs)
        handle=self.page.locator('.split-handle')
        if handle.is_visible():
            pane=self.page.locator('.pane--blueprint');before=pane.bounding_box()['width'];bb=handle.bounding_box()
            x,y=bb['x']+bb['width']/2,bb['y']+bb['height']/2
            self.page.mouse.move(x,y);self.page.mouse.down();self.page.mouse.move(x-400,y,steps=8);self.page.mouse.up()
            assert pane.bounding_box()['width']>before+100
            self.page.get_by_role('button',name=self.t('Fit View','全图缩放'),exact=True).click()
    def wire(self,a,out,dest,inp):
        for node,direction,pin in [(a,'Output',out),(dest,'Input',inp)]:
            el=self.pin(node,direction,pin);expect(el).to_be_visible()
            assert el.evaluate("el=>{const r=el.getBoundingClientRect();return document.elementFromPoint(r.x+r.width/2,r.y+r.height/2)?.closest('[data-bp-pin]')===el}"),('covered fixture pin',node,pin)
        super().wire(a,out,dest,inp)
    def save_receipts(self,name='native-receipts'):
        (self.out/f'{name}.json').write_text(json.dumps(self.page.evaluate('nativeCalls')))
    def measure(self,expected_volume,count,open_count=0):
        # Called by the reusable actual Bake/Undo/Redo/cold proof. Measure area
        # from the native report, not a mesh integral or invented closed volume.
        mark=self.page.evaluate('nativeCalls.length');self.issue('Area')
        self.page.wait_for_function("m=>nativeCalls.slice(m).some(c=>c.request.op==='inspect_mass_properties'&&c.reply.ok&&c.reply.result.report)",arg=mark,timeout=120000)
        call=self.page.evaluate("m=>nativeCalls.slice(m).find(c=>c.request.op==='inspect_mass_properties'&&c.reply.ok&&c.reply.result.report)",mark)
        report=call['reply']['result']['report'];assert report['rootCount']==1 and not report['skipped']
        area=report['totals']['areaM2']
        if 'value' in area:near(area['value'],4*math.pi,1e-7)
        else:assert area['lower']<=4*math.pi<=area['upper'],area
        assert report['coverage']['areaM2']['available']==1 and report['coverage']['volumeM3']['notApplicable']==1
        assert report['totals']['volumeM3']['method']=='not_applicable'
        (self.out/'area-native-reply.json').write_text(json.dumps(call));self.page.locator('aside[aria-label="Native quantity report"]').get_by_role('button',name='Close quantity report').click()
        return report

def edits_case(w):
    w.hover_help('fit','.bp-node__title','重构曲线','周期拟合')
    w.hover_help('trim','.bp-node__title','截取曲线','不是弧长比例')
    for wire in [('spline','curve','fit','curve'),('spline','curve','trim','curve'),('circle','curve','periodic','curve'),('line','curve','linefit','curve'),('linefit','curve','short','curve')]:w.wire(*wire)
    r=w.build(0,['fit','trim','periodic','short'])
    assert not r['exactBlueprint']['pins']
    fit=sample(r,'fit');trim=sample(r,'trim');periodic=sample(r,'periodic');short=sample(r,'short')
    same_points([fit[0],fit[-1]],[SPLINE[0],SPLINE[-1]],1e-6)
    same_points([trim[0],trim[-1]],[rational(.2),rational(.8)],1e-6)
    assert max(v[2] for v in trim)-min(v[2] for v in trim)>.1
    assert len(periodic)>8;same_points([periodic[0]],[periodic[-1]],1e-6)
    same_points([short[-1]],[(4.15,.23,.75)],1e-6)
    short_length=sum(math.dist(a,b) for a,b in zip(short,short[1:]))
    assert .01999<short_length<.02001,short_length
    w.fit();visible=w.visible_pixels();w.page.screenshot(path=str(w.out/'four-native-curves.png'))
    (w.out/'native-curves.json').write_text(json.dumps(r))
    w.curve_only_bake_refusal();w.preview_only_save()
    w.wire('trim','curve','points','curve');w.eye('points',True)
    w.wire('short','curve','shortpts','curve');w.eye('shortpts',True)
    r=w.build(0,['fit','periodic','points','shortpts']);assert not r['exactBlueprint']['pins']
    pts=point_values(r,'points');shortpts=point_values(r,'shortpts')
    assert len(pts)==5 and len(shortpts)==3
    same_points([pts[0],pts[-1]],[rational(.2),rational(.8)])
    same_points([shortpts[0],shortpts[-1]],[short[0],(4.15,.23,.75)],1e-6)
    assert math.dist(shortpts[0],shortpts[-1])<.03
    expect_params(w,fixture_edits());w.preview_only_save();assert not w.errors
    (w.out/'native-divide.json').write_text(json.dumps(r));w.save_receipts();w.page.screenshot(path=str(w.out/'native-divide.png'))
    print(json.dumps(dict(case='curve-edits',true_pointer_wires=len(w.wires),short_display_length=short_length,short_end=shortpts[-1],rational_points=len(pts),periodic_closed=True,visible_pixels=visible,read_only_save=True)),flush=True)

def arc_case(w):
    w.wire('circle','curve','arc','curve');r=w.build(0,['arc']);points=sample(r,'arc')
    for v in points:
        q=minus(v,CENTER);near(dot(q,NORMAL),0,1e-6);near(math.sqrt(dot(q,q)),2,1e-6)
    expected=[]
    for t in [.125,.625]:
        theta=math.tau*t
        expected.append([CENTER[i]+2*(math.cos(theta)*XAXIS[i]+math.sin(theta)*YAXIS[i]) for i in range(3)])
    same_points([points[0],points[-1]],expected,1e-6)
    w.fit();w.visible_pixels();w.page.screenshot(path=str(w.out/'analytic-arc-preview.png'))
    (w.out/'arc-preview.json').write_text(json.dumps(r));w.curve_only_bake_refusal()
    w.wire('arc','curve','wall','curve');w.eye('wall',True);r=w.build(1,[])
    assert len(r['exactBlueprint']['pins'])==1 and r['exactBlueprint']['pins'][0]['node']=='wall'
    expect_params(w,fixture_arc());w.bake_and_reopen(1,None,[('wall',-1)],1)
    project=json.loads((w.out/'redo-native-before-cold.tomo3d.json').read_text())
    archives=project_bodies(project);assert len(archives)==1
    body=json.loads(archives[0]);assert body['shells'][0]['kind']=='open'
    cold=json.loads((w.out/'cold.tomo3d.json').read_text())
    assert cold['kernelCheckpoint']==project['kernelCheckpoint']
    w.save_receipts();print(json.dumps(dict(case='tilted-arc-sheet',real_analytic_endpoints=expected,open_shell=True,native_cold_archive_byte_equal=True)),flush=True)

if __name__=='__main__':
    ap=argparse.ArgumentParser(description=__doc__);ap.add_argument('url');ap.add_argument('--evidence',required=True);ap.add_argument('--case',choices=['curve-edits','tilted-arc-sheet']);ap.add_argument('--chromium',default=os.getenv('CHROMIUM_PATH','/tmp/chromium'));args=ap.parse_args()
    assert urlsplit(args.url).hostname in ['127.0.0.1','localhost','::1']
    expect.set_options(timeout=120000)
    with sync_playwright() as pw:
        for name,fixture,case,zh in [('curve-edits',fixture_edits,edits_case,True),('tilted-arc-sheet',fixture_arc,arc_case,False)]:
            if args.case and args.case!=name:continue
            browser=pw.chromium.launch(executable_path=args.chromium,headless=True,args=['--no-sandbox','--disable-dev-shm-usage','--use-angle=swiftshader','--enable-unsafe-swiftshader'])
            out=Path(args.evidence)/name;out.mkdir(parents=True,exist_ok=True);w=None
            try:w=Work(browser,args.url,fixture(),zh,out);case(w)
            except Exception:
                if w:w.page.screenshot(path=str(out/'actual-failure.png'));w.save_receipts('actual-failure-receipts')
                raise
            finally:browser.close()
