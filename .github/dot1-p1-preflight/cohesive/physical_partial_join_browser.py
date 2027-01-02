"""Real browser: pre-authored independent face graph; user wires Join/viewport."""
import argparse,json
from pathlib import Path
from playwright.sync_api import expect,sync_playwright
from physical_loft_browser import Workbench,expand_canvas,dump,sha,project_bodies
def f(value):return {'kind':'Float','value':value}
def i(value):return {'kind':'Int','value':value}
def v(x,y,z):return {'kind':'Vec3','value':dict(x=x,y=y,z=z)}
def n(id,kind,x,y,params,preview=False):return dict(id=id,kind=kind,position=[x,y],params=params,preview=preview)
def wire(a,p,b,q):return dict(id=f"{a}.{p}>{b}.{q}",from_node=a,from_pin=p,to_node=b,to_pin=q)
panels=[[1,1.5,0,2,3,None],[1,1.5,4,2,3,None],[.5,0,2,1,4,[1,0,0]],[1.5,0,2,1,4,[1,0,0]],[1,3,2,2,4,[1,0,0]],[0,1.5,2,4,3,[0,1,0]],[2,1.5,2,4,3,[0,1,0]]]
nodes=[n('collect','list.collect_geometry',520,200,{}),n('join','solid.join_sheets',800,200,dict(require_closed={'kind':'Bool','value':True}),True),
       n('out','output.viewport',1070,200,dict(r=i(230),g=i(70),b=i(60)),True)]
seed=[]
for k,(x,y,z,w,d,axis) in enumerate(panels):
    id=f'panel{k}';turn=f'turn{k}';nodes.append(n(id,'solid.plane',0,k*180,dict(center=v(x,y,z),width=f(w),depth=f(d))))
    if axis:
        nodes.append(n(turn,'transform.rotate_axis',250,k*180,dict(origin=v(x,y,z),axis=v(*axis),angle_deg=f(90))))
        seed.append((id,'geometry',turn,'geometry'))
    seed.append((turn if axis else id,'geometry','collect',f'g{k}'))
physical=[('collect','list','join','geometry'),('join','geometry','out','geometry')]
def run(browser,a):
    out=Path(a.evidence);out.mkdir(parents=True,exist_ok=True)
    w=Workbench(browser,a.url,dict(version='1.0',name='Native Partial Join',description='Seven planar panels, two full slabs; shared partial straight seams',nodes=nodes,wires=[wire(*e) for e in seed]),True,out)
    w.wires=seed[:]
    try:
        expand_canvas(w);w.hover_help('join','.bp-node__title','部分','闭合')
        for edge in physical:w.wire(*edge)
        r=w.build(1,[]);w.preview_only_save();dump(out/'actual-native-worker.json',r)
        trusted=w.page.evaluate('trustedLoftPointer');assert sum(p['trusted'] and p['kind']=='pin' for p in trusted)>=len(physical)
        w.bake_and_reopen(1,24.,[('join',0)])
        warm=json.loads((out/'redo-native-before-cold.tomo3d.json').read_text());cold=json.loads((out/'cold.tomo3d.json').read_text());assert warm['kernelCheckpoint']==cold['kernelCheckpoint']
        (b,)=map(json.loads,project_bodies(warm));assert b['shells'][0]['kind']=='outer'
        assert [len(b[k]) for k in ['vertices','edges','faces','coedges']]==[10,15,7,30]
        co={c['id']:c for c in b['coedges']};assert all(co[c['twin']]['twin']==c['id'] for c in co.values())
        dump(out/'all-native-receipts.json',w.page.evaluate('nativeCalls'));dump(out/'trusted-pointer.json',trusted)
        assert not w.errors and not w.page.evaluate('quantityObserverErrors')
        result=dict(head=a.head,tree=a.tree,physical_wires=len(physical),imported_wires=len(seed),closed_volume_m3=24.,topology=[10,15,7,30],cold_checkpoint_sha=sha(warm['kernelCheckpoint'].encode()))
        dump(out/'PASS.json',result);print(json.dumps(result),flush=True)
    except BaseException:
        try:w.page.screenshot(path=str(out/'failure.png'),timeout=15000);dump(out/'failure-native-calls.json',w.page.evaluate('nativeCalls'))
        except Exception:pass
        raise
    finally:w.page.close()
if __name__=='__main__':
    p=argparse.ArgumentParser();p.add_argument('url')
    for setting in ['chromium','evidence','head','tree']:p.add_argument('--'+setting,required=True)
    a=p.parse_args();assert a.url.startswith('http://127.0.0.1:');expect.set_options(timeout=120000)
    with sync_playwright() as pw:
        b=pw.chromium.launch(executable_path=a.chromium,headless=True,args=['--no-sandbox','--disable-dev-shm-usage','--use-angle=swiftshader','--enable-unsafe-swiftshader'])
        try:run(b,a)
        finally:b.close()
