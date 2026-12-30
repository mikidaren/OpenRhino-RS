#!/usr/bin/env python3
"""Check first native Hide plus physical Undo/Redo in the production desktop Web app."""
import argparse
import hashlib,json,re,runpy
from pathlib import Path
from playwright.sync_api import expect,sync_playwright

parser=argparse.ArgumentParser(description=__doc__)
for arg in ("dist","chromium","out"):
    parser.add_argument("--"+arg,required=True,type=Path)
cli=parser.parse_args()
out=cli.out.resolve()
out.mkdir(parents=True,exist_ok=False)
paths=Path(__file__).resolve().parents[3]/"proofs"
Live=runpy.run_path(str(paths/'wave-m2-workbench.py'))['Live']
glob=Live.__init__.__globals__
anchor='if (scene.isScene && camera.isPerspectiveCamera &&'
assert anchor in glob['observer']
glob['observer']=glob['observer'].replace(anchor,'if (scene.isScene && (camera.isPerspectiveCamera || camera.isOrthographicCamera) &&',1)+r"""
proof.undoFrames=[];
{
  const ds=[[-6,-4,0,-2,-4,0],[2,4,0,6,4,0]];
  window.__THREE_DEVTOOLS__.addEventListener('observe',e=>{
    const renderer=e.detail;
    if(!renderer.isWebGLRenderer)return;
    const original=renderer.render.bind(renderer),seen=new WeakSet();
    let draw=null;
    renderer.render=(scene,camera)=>{
      if(renderer.getRenderTarget()||!camera.isOrthographicCamera||
         camera.getWorldDirection(camera.position.clone()).z>-.99)return original(scene,camera);
      draw=new Set();
      scene.traverseVisible(o=>{
        if(!o.isLine||seen.has(o)||o.geometry?.attributes?.position?.count!==2)return;
        seen.add(o);
        const prior=o.onAfterRender;
        o.onAfterRender=function(r,...rest){
          const a=o.geometry.attributes.position;
          if(draw&&a.count===2&&!r.getRenderTarget()&&r.domElement.closest('.viewport3d')){
            const p=o.position.clone().fromBufferAttribute(a,0).applyMatrix4(o.matrixWorld).toArray();
            const q=o.position.clone().fromBufferAttribute(a,1).applyMatrix4(o.matrixWorld).toArray();
            ds.forEach((d,i)=>{if([...p,...q].every((x,j)=>Math.abs(x-d[j])<.02)||
              [...q,...p].every((x,j)=>Math.abs(x-d[j])<.02))draw.add(i)});
          }
          return prior.call(this,r,...rest);
        };
      });
      try{return original(scene,camera)}finally{
        proof.undoFrames.push({at:performance.now(),visible:[...draw].sort()});draw=null;
        if(proof.undoFrames.length>100)proof.undoFrames.shift();
      }
    };
  });
}
"""
server=runpy.run_path(str(paths/'wave2-parity.py'))['server']
args=['--use-gl=angle','--use-angle=swiftshader','--enable-unsafe-swiftshader']
chrome=cli.chromium.resolve(strict=True)
dist=cli.dist.resolve(strict=True)
wasm,=(dist/'assets').glob('prism_bg*.wasm')
assert (dist/'index.html').is_file() and wasm.stat().st_size<=25*1024*1024
with server(dist) as url,sync_playwright() as pw:
 b=pw.chromium.launch(executable_path=str(chrome),headless=True,chromium_sandbox=True,args=args)
 t=Live(b,url)
 report={'browser':b.version,'wasmSha256':hashlib.sha256(wasm.read_bytes()).hexdigest(),'rows':[]}
 def snap(label,revision,expected):
    read=t.read(revision)
    graph=read.get('documentGraph') or {}
    viewIds=[v['entityId'] for v in read['views']]
    gate=t.p.evaluate("()=>performance.now()")
    frame=t.wait("""([a,exp])=>proof.undoFrames.find(f=>f.at>a&&JSON.stringify(f.visible)===JSON.stringify(exp))""",[gate,expected])
    item=dict(step=label,revision=revision,undoDepth=read['undoDepth'],redoDepth=read['redoDepth'],visible=frame['visible'],
              entityIds=viewIds,layers=[l['name'] for l in graph.get('layers',[])],
              objects=[(o['entityId'],o['mode']) for o in graph.get('objects',[])])
    report['rows'].append(item);print(item,flush=True)
 try:
    t.issue('Top')
    t.wait("""()=>[...proof.frames.values()].some(v=>v.canvas.isConnected&&v.camera.isOrthographicCamera&&
        v.camera.getWorldDirection(v.camera.position.clone()).z<-.99)""")
    off=t.p.locator('[data-osnap-dock]').get_by_role('checkbox',name='Disable',exact=True)
    if off.is_visible():off.check()
    t.issue('SnapSize Size=1')
    snap_btn=t.p.locator('.rhino-aid-toggle').filter(has_text=re.compile(r'^Grid Snap(?:\s|$)')).first
    if snap_btn.get_attribute('aria-pressed')!='true':snap_btn.click()
    expect(snap_btn).to_have_attribute('aria-pressed','true')
    t.p.evaluate("""()=>{proof.historyInput=[];for(const type of ['keydown','pointerdown'])addEventListener(type,e=>{
       if(e.target instanceof Element&&(e.target.closest('.viewport3d canvas')||e.target.closest('.command-bar__input')))
          proof.historyInput.push({type,key:e.code??null,ctrl:!!e.ctrlKey,trusted:e.isTrusted,at:performance.now()});
    },{capture:true,passive:true});}""")
    def command(name):
       t.cmd.click();t.p.keyboard.type(name,delay=0);t.p.keyboard.press('Enter')
    for k,(p,q) in enumerate([((-6,-4,0),(-2,-4,0)),((2,4,0),(6,4,0))],start=1):
       m=t.mark();command('Line')
       expect(t.p.locator('.command-bar__prompt-text')).to_contain_text('Start of line:')
       t.p.mouse.click(*t.xy(p))
       expect(t.p.locator('.command-bar__prompt-text')).to_contain_text('End of line:')
       t.p.mouse.click(*t.xy(q))
       receipt=t.committed(m,'line')
       snap(f'Line #{k}',receipt['reply']['revision'],list(range(k)))
    command('SelLast');m=t.mark();command('Hide')
    row=t.wait("""m=>proof.calls.slice(m).find(c=>c.reply.ok&&c.request.command?.type==='document_edit'
                  &&c.request.command.edit?.kind==='bind_and_set_mode')""",m)
    r=row['reply']['revision']
    snap('Hide',r,[0])
    assert r==3 and report['rows'][-1]['undoDepth']==3
    assert row['request']['command']['edit']['edit']['mode']=='hidden'
    line_b=next(o[0] for o in report['rows'][-1]['objects'] if o[1]=='hidden')
    assert line_b not in report['rows'][0]['entityIds'] and line_b in report['rows'][1]['entityIds']
    writes=t.p.evaluate('m=>proof.calls.slice(m).filter(c=>c.request.op==="execute"&&c.reply.ok)',m)
    assert len(writes)==1,writes
    for name,key,counts in [('undo','Control+z',[[0,1],[0],[]]),
                            ('redo','Control+y',[[0],[0,1],[0]])]:
       for k,visible in enumerate(counts,start=1):
          m=t.mark();t.canvas.focus();t.p.keyboard.press(key)
          row=t.committed(m,name)
          r=row['reply']['revision']
          snap(f'{name} #{k}',r,visible)
          step=report['rows'][-1]
          expected_depth=3-k if name=='undo' else k
          assert step['undoDepth']==expected_depth and step['redoDepth']==3-expected_depth,step
          if name=='undo' and k==1:
             assert not step['objects'] and not step['layers'],step
    assert report['rows'][-1]['objects']==[(line_b,'hidden')],report
    events=t.p.evaluate('()=>proof.historyInput.filter(e=>e.key==="KeyZ"||e.key==="KeyY")')
    assert [e['key'] for e in events if e['trusted'] and e['ctrl']]==['KeyZ']*3+['KeyY']*3,events
    assert not t.errors,t.errors
    report['status']='actual viewport witness completed'
 finally:
    evidence=t.p.evaluate('()=>({worker:proof.calls,input:proof.historyInput??[],frames:proof.undoFrames})')
    (out/'raw.json').write_text(json.dumps(evidence,indent=2)+'\n')
    (out/'summary.json').write_text(json.dumps(report,indent=2)+'\n')
    b.close()
