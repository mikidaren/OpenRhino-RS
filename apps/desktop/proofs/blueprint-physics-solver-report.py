#!/usr/bin/env python3
"""Real production-browser witness for the 9-particle membrane solver report.

Run only against the matching candidate bundle/WASM via loopback. The reusable
.orbp is imported with the regular file picker; user slider and eyes are clicked
through Playwright. The inherited observer records real worker results without
injecting model geometry, solver values or receipts. No CAD edit is authorized.
"""
import argparse
import io
import json
import math
import os
import re
import runpy
from pathlib import Path
from urllib.parse import urlsplit

from PIL import Image
from playwright.sync_api import expect, sync_playwright

base = runpy.run_path(str(Path(__file__).with_name('blueprint-native-curve-edit-surfaces.py')))
Workbench = base['Workbench']
near = base['near']

FIXTURE = Path(__file__).with_name('fixtures') / 'physics-solver-report.orbp'
INITIAL = [{"x":float(i*2),"y":float(j*2),"z":4.0} for j in range(3) for i in range(3)]
LIMIT = '迭代上限（未收敛）'
EQUILIBRIUM = '力平衡'
REPORT_WORDS = (LIMIT, EQUILIBRIUM, '停滞（未收敛）', '求解无效', '报告不可用')
TRIANGLES = [0,1,4,0,4,3,1,2,5,1,5,4,3,4,7,3,7,6,4,5,8,4,8,7]


def fixture():
    return json.loads(FIXTURE.read_text(encoding='utf-8'))


def read_visual(receipt, node, kind):
    rows = [v for v in receipt.get('blueprintVisuals', []) if v['node'] == node]
    assert len(rows) == 1 and rows[0]['kind'] == kind, rows
    return rows[0]


def membrane(receipt):
    m = read_visual(receipt, 'mesh-view', 'mesh')
    assert m['triangles'] == TRIANGLES, m['triangles']
    assert len(m['edges']) == 24 and len(m['points']) == 9, m
    assert len({tuple(sorted(m['edges'][i:i+2])) for i in range(0,24,2)}) == 12
    return m['points']


def particles(receipt):
    p = read_visual(receipt, 'particles', 'points')['points']
    assert len(p) == 9, p
    return p


def assert_geometry(receipt, budget):
    points = membrane(receipt)
    assert particles(receipt) == points, 'Mesh and actual independently exposed solved point output disagree'
    for i, point in enumerate(points):
        if i != 4:
            assert point == INITIAL[i], (i, point)
        else:
            near(point['x'],2.,1e-8); near(point['y'],2.,1e-8)
            if budget == 0: near(point['z'],4.,1e-9)
            else: assert 3. < point['z'] < 4., point
    return points


class Work(Workbench):
    def __init__(self,browser,url,g,out):
        super().__init__(browser,url,g,True,out)
        self.wires=[(w['from_node'],w['from_pin'],w['to_node'],w['to_pin']) for w in g['wires']]
        handle=self.page.locator('.split-handle')
        if handle.is_visible():
            pane=self.page.locator('.pane--blueprint');width=pane.bounding_box()['width'];bb=handle.bounding_box()
            x,y=bb['x']+bb['width']/2,bb['y']+bb['height']/2
            self.page.mouse.move(x,y);self.page.mouse.down();self.page.mouse.move(x-400,y,steps=8);self.page.mouse.up()
            assert pane.bounding_box()['width']>width+100
            self.page.get_by_role('button',name='全图缩放',exact=True).click()
        self.capsule=self.node('solve').locator('.bp-node__capsule')
        self.slider=self.node('budget').locator('.bp-num-input--slider')
        expect(self.capsule).to_be_visible();expect(self.slider).to_be_visible()
        self.receipts={}

    def pixels(self):
        self.canvas.scroll_into_view_if_needed()
        image=Image.open(io.BytesIO(self.canvas.screenshot(animations='disabled'))).convert('RGB')
        return sum((r>100 and r-max(g,b)>25) or (g>130 and g-max(r,b)>35) for r,g,b in image.getdata())

    def change_budget(self,value):
        self.slider.fill(str(value));self.slider.press('Enter')
        expect(self.slider).to_have_value(str(value))
        # Auto Eval is intentionally off for the explicit Build witness. A
        # previous graph's green report must disappear before the new solve.
        self.no_report_ui()

    def no_report_ui(self):
        expect(self.capsule).not_to_contain_text(re.compile('|'.join(map(re.escape,REPORT_WORDS))))
        assert '未平衡力（相对值）' not in (self.capsule.get_attribute('title') or '')

    def read_build(self,label,visual_ids):
        receipt=self.build(0,visual_ids)
        assert not receipt['exactBlueprint']['pins'], 'Read-only visual ports must not mint Bake pins'
        self.receipts[label]=receipt
        (self.out/f'{label}-actual-evaluation.json').write_text(json.dumps(receipt,ensure_ascii=False),encoding='utf-8')
        return receipt

    def report(self,receipt,budget,label=None):
        rows=receipt['exactBlueprint'].get('physicsReports',[])
        assert len(rows)==1 and rows[0]['node']=='solve',rows
        r=rows[0];m=r['metrics'];assert m['particleCount']==9
        assert all(math.isfinite(v) and v>=0 for v in m.values()),m
        if budget<2:
            assert r['status']=='iteration_limit' and m['iterations']==budget and m['maxFreeForce']>1e-6,r
            caption=LIMIT
        else:
            assert r['status']=='equilibrium' and 1<m['iterations']<=budget and m['maxFreeForce']<=1e-6,r
            assert m['maxDistanceError']>0,r
            caption=EQUILIBRIUM
        assert m['maxPenetration']==0., 'No sphere-collision goal in this roof: real penetration metric is zero'
        expect(self.capsule).to_contain_text(caption)
        expect(self.capsule).to_contain_text(f'{m["iterations"]} 次')
        self.capsule.hover()
        title=self.capsule.get_attribute('title') or ''
        assert f'迭代：{m["iterations"]}；粒子：9' in title and '非结构验算' in title,title
        assert ('力平衡不表示所有几何误差为零' if caption==EQUILIBRIUM else '预览为有限中间结果') in title,title
        for display,key,unit in [('未平衡力（相对值）','maxFreeForce',''),('最大长度误差','maxDistanceError',' m'),('最大角度误差','maxAngleError',' rad'),('最大穿透','maxPenetration',' m')]:
            line=re.search(rf'^{re.escape(display)}：([0-9.eE+\-]+){re.escape(unit)}$',title,re.M)
            assert line,(display,title)
            value=float(line.group(1))
            assert math.isclose(value,m[key],rel_tol=6e-4,abs_tol=1e-12),(display,value,m[key])
        label=label or f'budget-{budget}'
        (self.out/f'{label}-capsule-tooltip.txt').write_text(title,encoding='utf-8')
        self.page.screenshot(path=str(self.out/f'{label}-report.png'))
        self.page.mouse.move(5,5)
        return m


def main(w):
    w.hover_help('solve','.bp-node__title','迭代','残差')
    w.hover_help('mesh-view','.bp-node__title','只读预览','不能烘焙')
    observations=[]
    for budget in (0,1,1200):
        if budget: w.change_budget(budget)
        r=w.read_build(f'budget-{budget}',['mesh-view','particles'])
        points=assert_geometry(r,budget);m=w.report(r,budget)
        if budget==0:
            near(m['maxFreeForce'],1.,1e-9);near(m['maxDistanceError'],.2,1e-9)
        if observations: assert m['maxFreeForce']<observations[-1]['maxFreeForce']
        observations.append(dict(budget=budget,center=points[4],**m))
        if budget==1200:
            w.fit();both_pixels=w.visible_pixels()
            w.page.screenshot(path=str(w.out/'equilibrium-mesh-particles.png'))
    high=w.receipts['budget-1200'];solved=membrane(high)
    # Independently show both real viewport overlay types, not just a reply.
    w.eye('mesh-view',False)
    only_points=w.read_build('equilibrium-particles-only',['particles'])
    assert particles(only_points)==solved;w.report(only_points,1200,'equilibrium-particles-only')
    points_pixels=w.visible_pixels(both_pixels,-1)
    assert points_pixels>25
    w.page.screenshot(path=str(w.out/'equilibrium-particles-only.png'))
    w.eye('mesh-view',True);w.eye('particles',False)
    only_mesh=w.read_build('equilibrium-mesh-only',['mesh-view'])
    assert membrane(only_mesh)==solved;w.report(only_mesh,1200,'equilibrium-mesh-only')
    mesh_pixels=w.visible_pixels(points_pixels,1)
    w.page.screenshot(path=str(w.out/'equilibrium-mesh-only.png'))
    w.eye('particles',True)
    restored=w.read_build('equilibrium-restored',['mesh-view','particles'])
    assert assert_geometry(restored,1200)==solved
    w.report(restored,1200,'equilibrium-restored')
    # Hiding the solver only hides its report, not the dependent geometry.
    w.eye('solve',False);w.no_report_ui()
    hidden=w.read_build('hidden-solver-equilibrium',['mesh-view','particles'])
    assert assert_geometry(hidden,1200)==solved
    assert not hidden['exactBlueprint'].get('physicsReports');w.no_report_ui()
    w.change_budget(0)
    reset_hidden=w.read_build('hidden-solver-reset-budget',['mesh-view','particles'])
    assert assert_geometry(reset_hidden,0)==INITIAL
    assert not reset_hidden['exactBlueprint'].get('physicsReports');w.no_report_ui()
    w.eye('solve',True)
    reset=w.read_build('restored-original-graph',['mesh-view','particles'])
    assert assert_geometry(reset,0)==INITIAL;w.report(reset,0,'restored-original-graph')
    saved=w.graph_archive();original=fixture()
    for key in ('id','kind','params','preview','label'):
        assert [n.get(key) for n in saved['nodes']]==[n.get(key) for n in original['nodes']],key
    assert [(x['from_node'],x['from_pin'],x['to_node'],x['to_pin']) for x in saved['wires']]==w.wires
    w.curve_only_bake_refusal()
    project=w.preview_only_save();w.count(0);w.no_mutation();assert not w.errors,w.errors
    (w.out/'preview-only-project.json').write_text(json.dumps(project,ensure_ascii=False),encoding='utf-8')
    (w.out/'all-native-calls.json').write_text(json.dumps(w.page.evaluate('nativeCalls')),encoding='utf-8')
    print(json.dumps(dict(case='native-physics-solver-report',budgets=observations,triangles=8,edges=12,particles=9,
        actual_overlay_pixels={'mesh_and_points':both_pixels,'points_only':points_pixels,'mesh_only':mesh_pixels},
        stale_report_removed_on_edit=True,hidden_report_preserves_geometry=True,original_graph_restored=True,
        explicit_bake_refused=True,authored_cad_objects=0,implicit_CAD_mutations=0),ensure_ascii=False),flush=True)


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('url');parser.add_argument('--evidence',required=True)
    parser.add_argument('--chromium',default=os.getenv('CHROMIUM_PATH','/tmp/chromium'));a=parser.parse_args()
    assert urlsplit(a.url).hostname in ('127.0.0.1','localhost','::1'), 'Use a loopback candidate build'
    expect.set_options(timeout=120000);out=Path(a.evidence);out.mkdir(parents=True,exist_ok=True)
    with sync_playwright() as pw:
        browser=pw.chromium.launch(executable_path=a.chromium,headless=True,args=['--no-sandbox','--disable-dev-shm-usage','--use-angle=swiftshader','--enable-unsafe-swiftshader'])
        w=None
        try:w=Work(browser,a.url,fixture(),out);main(w)
        except Exception:
            if w:
                w.page.screenshot(path=str(out/'actual-failure.png'))
                (out/'actual-failure-worker-receipts.json').write_text(json.dumps(w.page.evaluate('curveReceipts'),ensure_ascii=False),encoding='utf-8')
                (out/'actual-failure-native-calls.json').write_text(json.dumps(w.page.evaluate('nativeCalls'),ensure_ascii=False),encoding='utf-8')
            raise
        finally:browser.close()
