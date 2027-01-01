"""Physical creation hover proof against a served build; --old reproduces baseline."""
import argparse, json, os, re, runpy, time
from pathlib import Path
from playwright.sync_api import expect, sync_playwright

# Existing public repo observer: retains actual native worker responses and draw rows.
DEFAULT_DESKTOP = Path(__file__).resolve().parents[2]
GL = runpy.run_path(str(Path(os.getenv('TOMO_PROOF_DESKTOP', DEFAULT_DESKTOP)) / 'proofs/wave-m2-workbench.py'))
Live = GL['Live']
CASES = ['Cylinder', 'Cone', 'PlaneVertical', 'Plane', 'Plane3Point', 'SrfPt', 'SrfPt3D']

def run(browser, url, case, evidence, old, cancel=False):
    config = Live.__init__.__globals__; observer = config['observer']
    try:
        config['observer'] += r"""
proof.previewLockFlashes=0;
// Measure from the real DOM pointer event to the first actual matching draw,
// entirely in the page (excluding Playwright transport and polling).
let renderers=new WeakSet();
document.addEventListener('pointermove',e=>{
 const t=proof.hoverTiming;
 if(t&&t.start===undefined&&e.target.closest?.('.viewport3d canvas'))t.start=performance.now();
},true);
window.__THREE_DEVTOOLS__.addEventListener('observe',e=>{
 const r=e.detail;if(!r.isWebGLRenderer||renderers.has(r))return;renderers.add(r);
 const render=r.render.bind(r);
 r.render=(scene,camera)=>{
   const out=render(scene,camera),t=proof.hoverTiming;
   if(t&&t.start!==undefined&&t.ms===undefined&&r.domElement.closest('.viewport3d')){
     const hit=proof.calls.slice(t.mark).find(c=>c.request.op==='read'&&(c.request.creationDraft||c.request.previewLease)&&c.reply.ok&&c.reply.result.views.length===1&&proof.paintedRows(c.reply.result.views));
     if(hit)t.ms=performance.now()-t.start;
   }
   return out;
 };
});
new MutationObserver(records=>{
 for(const r of records)for(const a of r.addedNodes)if(a.nodeType===1&&(a.matches?.('[data-testid=exact-preview-lock-banner]')||a.querySelector?.('[data-testid=exact-preview-lock-banner]')))proof.previewLockFlashes++;
}).observe(document,{childList:true,subtree:true});
"""
        app = Live(browser, url)
    finally: config['observer']=observer
    def prompt(pattern):
        expect(app.p.locator('.command-bar__prompt-text')).to_contain_text(re.compile(pattern,re.I))
    def pointer(world,click=False):
        xy=app.xy(world)
        assert app.p.evaluate("p=>!!document.elementFromPoint(...p)?.closest('.viewport3d canvas')",xy),xy
        (app.p.mouse.click if click else app.p.mouse.move)(*xy)
    def span(row, axis):
        d=row['display']; f=d['placement']; c='xyz'[axis]
        vals=[f['origin'][c]+sum(p[i]*f[key][c] for i,key in enumerate(('x_axis','y_axis','normal')))for p in d['positions']]
        return max(vals)-min(vals)
    try:
        app.issue('Line From=-6m,-4m,0m To=-2m,-4m,0m'); app.committed(0,'line')
        before=app.read(1); app.p.locator('[data-osnap-mode=disable]').check()
        if case=='SrfPt3D':
            app.issue('CPlaneWorldFront'); expect(app.p.locator('.command-bar__log-text').filter(has_text=re.compile('World Front')).last).to_be_visible()
        mark=app.mark(); app.cmd.focus(); app.p.keyboard.type('SrfPt' if case=='SrfPt3D' else case,delay=25); app.cmd.press('Space')
        a,b=(-2,0,0),(0,0,0)
        values=[1.25,2.45]
        axis=2 if case in ('Cylinder','Cone','PlaneVertical','SrfPt3D') else 1
        if case in ('Cylinder','Cone'):
            prompt('center of (base|cylinder|cone)'); pointer(a,True); prompt('radius'); pointer(b,True)
            if case=='Cone': app.issue('Vertical=Yes')
            prompt('height'); h=[(-2,0,v) for v in values]; edit_type=case.lower()
        elif case in ('PlaneVertical','Plane3Point'):
            prompt('start of plane edge'); pointer(a,True); prompt('end of plane edge'); pointer(b,True)
            prompt('height of vertical plane|opposite side of plane'); h=[(-2,0,v) if axis==2 else (-2,v,0) for v in values]; edit_type='planar_srf'
        elif case=='Plane':
            prompt('first corner of plane'); pointer(a,True); prompt('other corner of plane'); h=[(0,v,0) for v in values]; edit_type='planar_srf'
        elif case=='SrfPt':
            prompt('first corner of surface'); pointer(a,True); prompt('second corner'); pointer(b,True); prompt('third corner'); pointer((0,.5,0),True); prompt('fourth corner'); h=[(-2,v,0) for v in values]; edit_type='planar_srf'
        else:
            prompt('first corner of surface'); app.issue('w-2m,0m,0m'); prompt('second corner'); app.issue('w0m,0m,0m'); prompt('third corner'); app.issue('w0m,1m,0m'); prompt('fourth corner'); h=[(-2,0,v) for v in values]; edit_type='loft_sections'
        draws=[]
        for i,point in enumerate(h):
            step=app.mark(); app.p.evaluate("mark=>{proof.hoverTiming={mark}}",step); start=time.perf_counter();pointer(point)
            receipt=app.wait("""n=>proof.calls.slice(n).find(c=>c.request.op==='read'&&(c.request.creationDraft||c.request.previewLease)&&c.reply.ok&&c.reply.revision===1&&c.reply.result.views.length===1&&c.reply.result.views[0].display.kind==='body'&&proof.paintedRows(c.reply.result.views))""",step)
            latency=round((time.perf_counter()-start)*1000,2); row=receipt['reply']['result']['views'][0]; actual=span(row,axis)
            assert abs(actual-values[i])<.035,(actual,point,row)
            assert bool(receipt['request'].get('previewLease'))==old
            if not old: assert receipt['request']['creationDraft']['type']==edit_type
            in_page=round(app.wait('()=>proof.hoverTiming?.ms||false'),2)
            draws.append({'span':actual,'ms':latency,'inPagePointerToDrawMs':in_page,'lease':receipt['request'].get('previewLease'),'id':row['entityId']})
            assert not app.p.evaluate('n=>proof.calls.slice(n).some(c=>c.reply.ok&&c.reply.revision>1)',mark)
            if evidence: app.canvas.screenshot(path=str(evidence/f'height{i}.png'))
        if cancel:
            app.p.keyboard.press('Escape')
            app.wait("()=>[...proof.frames].every(([s,{canvas}])=>!canvas.isConnected||!s.getObjectByName('exact-native-batch-preview')?.children.length)")
            assert not app.p.evaluate('n=>proof.calls.slice(n).some(c=>c.reply.ok&&c.reply.revision>1)',mark)
            assert app.read(1)['views']==before['views']
            assert app.p.evaluate('proof.previewLockFlashes')==0
            assert not app.p.evaluate("n=>proof.calls.slice(n).some(c=>c.request.command?.type==='preview'||c.request.command?.type==='cancel_preview')",mark)
            return {'case':case,'draws':draws,'escapeZeroWrite':True,'banners':0,'leaseCommands':0}
        pointer(h[-1],True); commit=app.committed(mark,edit_type); published=app.read(2)
        assert commit['request']['command']['id']==draws[-1]['id']
        assert published['undoDepth']==before['undoDepth']+1
        assert sum(v['display']['kind']=='body' and v['display']['status']=='ready' for v in published['views'])==1
        banners=app.p.evaluate('proof.previewLockFlashes')
        leases=app.p.evaluate("n=>proof.calls.slice(n).filter(c=>c.request.command?.type==='preview'||c.request.command?.type==='cancel_preview').length",mark)
        if old: assert banners>=2 and leases>=4,(banners,leases)
        else: assert banners==leases==0,(banners,leases)
        assert app.p.evaluate("n=>proof.calls.slice(n).filter(c=>c.request.op==='execute'&&c.reply.ok&&c.reply.revision===2).length===1",mark)
        app.wait("()=>[...proof.frames].every(([s,{canvas}])=>!canvas.isConnected||!s.getObjectByName('exact-native-batch-preview')?.children.length)")
        for key,command,rev,views in [('z','undo',3,before['views']),('y','redo',4,published['views'])]:
            history_mark=app.mark();app.canvas.focus();app.p.keyboard.press('Control+'+key);assert app.committed(history_mark,command)['reply']['revision']==rev;assert app.read(rev)['views']==views
        return {'case':case,'draws':draws,'banners':banners,'leaseCommands':leases,'undoRedo':True}
    finally:
        if evidence:
            (evidence/'worker.json').write_text(json.dumps(app.p.evaluate('proof.calls'),indent=2));(evidence/'errors.json').write_text(json.dumps(app.errors));(evidence/'dom.txt').write_text(app.p.locator('body').aria_snapshot(),encoding='utf-8')
        app.p.close()

def main():
    p=argparse.ArgumentParser();p.add_argument('url');p.add_argument('cases',nargs='*');p.add_argument('--old',action='store_true');p.add_argument('--cancel',action='store_true');p.add_argument('--evidence',type=Path);a=p.parse_args()
    with sync_playwright() as pw:
        browser=pw.chromium.launch(executable_path=os.environ['CHROMIUM_PATH'],args=['--use-angle=swiftshader','--enable-unsafe-swiftshader'])
        for c in a.cases or CASES:
            d=a.evidence/c if a.evidence else None
            if d:d.mkdir(parents=True,exist_ok=True)
            print(json.dumps(run(browser,a.url,c,d,a.old,a.cancel)),flush=True)
        browser.close()

if __name__=='__main__':main()

