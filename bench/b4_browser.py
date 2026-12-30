#!/usr/bin/env python3
"""B4 production Chromium benchmark, fixed native building, real workbench IO.

Run after `npm run build` in apps/desktop and native fixture generation:
  CHROMIUM_PATH=/path/to/chromium python bench/b4_browser.py \
    --fixture-dir /tmp/b4-fixtures --out /tmp/b4-browser

Uses real browser navigation, native checkpoint file picker, model canvas mouse
input, command bar, downloads and fresh browser cold reopen. The read-only
observer retains only receipt metadata and UUIDs (not large geometry arrays).
OS page caches stay warm; all three repeats use fresh Chromium processes.
SwiftShader is a reproducible software renderer, not a hardware-GPU claim.
"""
import argparse
import hashlib
import json
import math
import os
import platform
from pathlib import Path
import runpy
import shutil
import statistics
import subprocess
import time
from collections import Counter
from playwright.sync_api import expect, sync_playwright

ROOT=Path(__file__).resolve().parents[1]
DESKTOP=ROOT/'apps/desktop'
BRIDGE=runpy.run_path(str(DESKTOP/'proofs/wave2-parity.py'))
VIEWPORT={'width':1600,'height':950}
DPR=1
PERCENTILES=(50,95)
# Only inspect native resident groups on an armed load or explicit identity
# check. During orbit timing, no scene traversal, mesh labels or retained caches.
OBSERVE=r"""
const bench=window.b4={calls:[],pending:new Map(),firstDraw:null,frame:null,arm:null,orbit:null};
const events=window.__THREE_DEVTOOLS__=new EventTarget();
const known=new WeakSet();
const nativeResidents=scene=>{
  const out=[];
  scene.traverse(o=>{
    if(o.isMesh&&o.parent?.matrixAutoUpdate===false&&o.geometry?.index?.count>0&&
       o.parent.children.length===2&&o.parent.children.some(c=>c.isLineSegments))out.push(o);
  });
  return out;
};
bench.residents=()=>bench.frame?nativeResidents(bench.frame.scene).map(o=>({objectId:o.uuid,geometryId:o.geometry.uuid,origin:o.parent.matrixWorld.elements.slice(12,15)})):[];
bench.pose=()=>bench.frame?{position:bench.frame.camera.position.toArray(),quaternion:bench.frame.camera.quaternion.toArray(),orthographic:!!bench.frame.camera.isOrthographicCamera}:null;
bench.world=p=>{const f=bench.frame;if(!f)return;const {camera,canvas,vp}=f;
  const q=camera.position.clone().set(...p).project(camera),r=canvas.getBoundingClientRect();
  return [r.left+(vp.x+(q.x+1)*vp.w/2)*r.width/canvas.width,r.bottom-(vp.y+(q.y+1)*vp.h/2)*r.height/canvas.height];};
bench.armDraw=(count,prior=null,delta=null)=>bench.arm={count,prior,delta,start:performance.now(),done:null,seenFrames:0};
bench.startOrbit=()=>{bench.orbit={start:performance.now(),frames:[],submit:[],effectiveDpr:[],previous:null};};
bench.finishOrbit=()=>{const o=bench.orbit;bench.orbit=null;return {...o,end:performance.now()};};
events.addEventListener('observe',e=>{
  const renderer=e.detail;if(!renderer.isWebGLRenderer||known.has(renderer))return;known.add(renderer);
  const original=renderer.render.bind(renderer);
  renderer.render=(scene,camera)=>{
    if(renderer.getRenderTarget()!==null||!scene.isScene||!renderer.domElement.closest('.viewport3d'))return original(scene,camera);
    const arm=bench.arm, probes=arm&&!arm.done?nativeResidents(scene):[], drawn=new Set(), callbacks=[];
    // Temporary render-only proxies retain the original source mesh UUIDs.
    // Verify real renderer after-draw coverage rather than counting proxies as bodies.
    const combined=[...probes];
    if(arm&&!arm.done)scene.traverseVisible(o=>{
      if(o.isMesh&&o.name==='exact-cad-body-display-batch'&&Array.isArray(o.userData.exactBodyBatchSources))combined.push(o);
    });
    const ids=o=>o.name==='exact-cad-body-display-batch'?o.userData.exactBodyBatchSources:[o.uuid];
    const residentCount=new Set(combined.flatMap(ids)).size;
    const moved=!arm?.prior||probes.some(o=>{const before=arm.prior[o.uuid],m=o.parent.matrix.elements;return before&&arm.delta.every((d,i)=>Math.abs(m[12+i]-before[i]-d)<1e-7);});
    if(arm&&!arm.done&&residentCount===arm.count&&moved){
      for(const o of combined){const prev=o.onAfterRender;callbacks.push([o,prev]);o.onAfterRender=function(...args){for(const id of ids(o))drawn.add(id);return prev?.apply(this,args);};}
    }
    const start=performance.now();let result;
    try{result=original(scene,camera);}finally{for(const [o,old] of callbacks)o.onAfterRender=old;}
    const end=performance.now(),vp={copy(v){Object.assign(this,{x:v.x,y:v.y,w:v.z,h:v.w});return this;}};
    renderer.getCurrentViewport(vp);
    bench.frame={scene,camera,canvas:renderer.domElement,vp,renderer};
    if(bench.firstDraw===null)bench.firstDraw=end;
    if(arm&&!arm.done){arm.seenFrames++;if(residentCount===arm.count&&moved&&drawn.size===arm.count)arm.done={at:end,drawnCount:drawn.size,actualResidentCount:residentCount,observedFrames:arm.seenFrames};}
    const orbit=bench.orbit;
    if(orbit&&camera.isPerspectiveCamera){
      if(orbit.previous!==null)orbit.frames.push(start-orbit.previous);
      orbit.previous=start;orbit.submit.push(end-start);orbit.effectiveDpr.push(renderer.getPixelRatio());
    }
    return result;
  };
});
const send=Worker.prototype.postMessage,workers=new WeakMap();
Worker.prototype.postMessage=function(msg,...rest){
  let requests=workers.get(this);
  if(!requests){requests=new Map();workers.set(this,requests);
    this.addEventListener('message',({data})=>{
      const q=requests.get(data?.id);if(!q)return;requests.delete(data.id);
      const at=performance.now();
      if(typeof data.output!=='string'){bench.calls.push({...q,at,ok:false,error:data.transportError});return;}
      try{
        const reply=JSON.parse(data.output),r=reply.result??{};
        const summary={...q,at,rpcMs:at-q.start,bytes:new TextEncoder().encode(data.output).length,ok:reply.ok,revision:reply.revision,
          error:reply.error?.code,baseRevision:r.baseRevision,rows:r.views?.length,removedRows:r.removedEntityIds?.length,
          deltaIds:r.views?.length<=5?r.views.map(v=>v.entityId):undefined};
        bench.calls.push(summary);
      }catch(e){bench.calls.push({...q,at,ok:false,error:'unparseable receipt'});}
    });
  }
  if(typeof msg?.input==='string')try{
    const q=JSON.parse(msg.input);
    if(q.protocolVersion===2)requests.set(msg.id,{op:q.op,start:performance.now(),requestedRevision:q.expectedRevision,command:q.command?.type,
      targets:q.command?.targets?.length<=5?q.command.targets:undefined,entity:q.command?.entity??q.command?.body??q.command?.id,preview:!!q.previewLease});
  }catch{}
  return send.call(this,msg,...rest);
};
"""


def now():return time.perf_counter()*1000

def sha(path):return hashlib.sha256(path.read_bytes()).hexdigest()

def percentile(values,p):
    a=sorted(values);assert a
    i=(len(a)-1)*p/100;j=math.floor(i);return a[j]+(a[min(j+1,len(a)-1)]-a[j])*(i-j)

def process_memory(browser,page):
    cdp=page.context.new_cdp_session(page)
    heap=cdp.send('Runtime.getHeapUsage');cdp.detach()
    session=browser.new_browser_cdp_session();procs=session.send('SystemInfo.getProcessInfo')['processInfo'];session.detach()
    rss=[];pss=[];details=[]
    for proc in procs:
        pid=int(proc['id']);row={'pid':pid,'type':proc['type']}
        try:
            status=Path(f'/proc/{pid}/status').read_text();k=next(line.split()[1] for line in status.splitlines() if line.startswith('VmRSS:'))
            row['rssBytes']=int(k)*1024;rss.append(row['rssBytes'])
        except (OSError,StopIteration):row['rssBytes']=None
        try:
            smaps=Path(f'/proc/{pid}/smaps_rollup').read_text();k=next(line.split()[1] for line in smaps.splitlines() if line.startswith('Pss:'))
            row['pssBytes']=int(k)*1024;pss.append(row['pssBytes'])
        except (OSError,StopIteration):row['pssBytes']=None
        details.append(row)
    return dict(jsHeapUsedBytes=heap['usedSize'],jsHeapTotalBytes=heap['totalSize'],
      chromiumTreeRssBytes=sum(rss) if len(rss)==len(procs) else None,chromiumTreePssBytes=sum(pss) if len(pss)==len(procs) else None,
      processCount=len(procs),rssProcessCount=len(rss),pssProcessCount=len(pss),processes=details,
      memoryScope='CDP browser process list only; Linux /proc RSS shared pages may double-count, PSS apportions shared pages; JS heap renderer isolate, excludes native WASM/GPU allocations')


class Workbench:
    def __init__(self,pw,url,chrome):
        self.started=now();self.browser=pw.chromium.launch(executable_path=chrome,args=['--use-angle=swiftshader','--enable-unsafe-swiftshader']);self.launchMs=now()-self.started
        self.context=self.browser.new_context(viewport=VIEWPORT,device_scale_factor=DPR,locale='en-US',accept_downloads=True)
        self.page=p=self.context.new_page();p.add_init_script(OBSERVE);p.set_default_timeout(120000);self.errors=[];p.on('pageerror',lambda e:self.errors.append(str(e)))
        nav=now();p.goto(url,wait_until='domcontentloaded')
        self.canvas=p.locator('.viewport3d canvas').first;self.field=p.locator('.command-bar__input')
        self.canvas.wait_for();self.field.wait_for();p.wait_for_function('()=>b4.firstDraw!==null')
        self.navigationToDrawMs=now()-nav;self.startupMs=now()-self.started
        self.renderer=p.evaluate("""()=>{const r=b4.frame.renderer,gl=r.getContext(),ext=gl.getExtension('WEBGL_debug_renderer_info');return {vendor:ext?gl.getParameter(ext.UNMASKED_VENDOR_WEBGL):gl.getParameter(gl.VENDOR),renderer:ext?gl.getParameter(ext.UNMASKED_RENDERER_WEBGL):gl.getParameter(gl.RENDERER),pixelRatio:r.getPixelRatio(),devicePixelRatio:window.devicePixelRatio,canvasWidth:r.domElement.width,canvasHeight:r.domElement.height}}""")
    def close(self):self.browser.close()
    def wait(self,js,arg=None):return self.page.wait_for_function(js,arg=arg).json_value()
    def mark(self):return self.page.evaluate('b4.calls.length')
    def issue(self,text):
        if self.field.evaluate('e=>e.readOnly'):
            self.field.focus();self.field.evaluate("""(e,t)=>{e.select();let d=new DataTransfer();d.setData('text/plain',t);e.dispatchEvent(new ClipboardEvent('paste',{clipboardData:d,bubbles:true,cancelable:true}));}""",text)
        else:self.field.fill(text)
        self.field.press('Enter')
    def receipt(self,mark,op,revision=None):
        r=self.wait("""([m,op,r])=>b4.calls.slice(m).find(c=>c.op===op&&!c.preview&&(r===null||c.revision===r))""",[mark,op,revision]);assert r['ok'],r;return r
    def fit(self,top=False):
        self.issue('Top' if top else 'Perspective')
        self.wait("""top=>{const f=b4.frame;if(!f)return false;const c=f.camera;return top?c.isOrthographicCamera&&c.getWorldDirection(c.position.clone()).z<-.99:c.isPerspectiveCamera}""",top)
        self.issue('ZoomExtents')
        self.page.evaluate('()=>{window.b4Fit=undefined}')
        self.wait("""()=>{const p=b4.pose(),values=[...p.position,...p.quaternion],q=window.b4Fit;if(!q||values.some((v,i)=>Math.abs(v-q.values[i])>1e-5))window.b4Fit={values,n:0};return ++window.b4Fit.n>=8}""")
    def load(self,path,count):
        mark=self.mark();start=now();self.page.evaluate('n=>b4.armDraw(n)',count)
        self.page.locator('input[type=file][accept*=".3dm"]').set_input_files(str(path))
        stage=self.receipt(mark,'stage_open');expect(self.page.locator('.command-bar__log-text').filter(has_text=path.name)).to_be_visible(timeout=120000)
        read=self.receipt(mark,'read',stage['revision']);assert read['rows']==count,read
        self.fit();draw=self.wait('()=>b4.arm.done');wall=now()-start
        assert draw['drawnCount']==draw['actualResidentCount']==count,draw
        arm_start=self.page.evaluate('b4.arm.start');assert draw['at']>=read['at'],(draw,read)
        return dict(wallMs=wall,loadToFullDrawMs=draw['at']-arm_start,stageRpcMs=stage['rpcMs'],readRpcMs=read['rpcMs'],readBytes=read['bytes'],drawnCount=draw['drawnCount'],actualResidentCount=draw['actualResidentCount'],drawAfterReadMs=draw['at']-read['at'],revision=stage['revision'])
    def orbit(self):
        self.fit();b=self.canvas.bounding_box();x=b['x']+b['width']*.50;y=b['y']+b['height']*.48;pose=self.page.evaluate('b4.pose()')
        self.page.mouse.move(x,y);self.page.evaluate('b4.startOrbit()');self.page.mouse.down(button='right')
        try:
            for i in range(1,181):
                t=i/180;self.page.mouse.move(x+160*t,y+32*math.sin(t*math.pi));time.sleep(1/60)
        finally:self.page.mouse.up(button='right')
        o=self.page.evaluate('b4.finishOrbit()');after=self.page.evaluate('b4.pose()')
        assert after['position']!=pose['position'] or after['quaternion']!=pose['quaternion'],(pose,after)
        assert len(o['frames'])>=30,o
        return dict(frameMs=o['frames'],renderSubmitMs=o['submit'],frames=len(o['frames']),p50Ms=percentile(o['frames'],50),p95Ms=percentile(o['frames'],95),elapsedMs=o['end']-o['start'],effectiveDpr=sorted(set(o['effectiveDpr'])),cameraMoved=True,inputSteps=180,inputSleepMs=1000/60,timingScope='successive actual renderer.render starts; CPU renderSubmitMs excludes asynchronous GPU completion',submitP50Ms=percentile(o['submit'],50),submitP95Ms=percentile(o['submit'],95))
    def edit(self,target,count):
        self.fit(top=True);before=self.page.evaluate('b4.residents()');assert len(before)==count
        point=self.page.evaluate('p=>b4.world(p)',target['topPickM']);rect=self.canvas.bounding_box();assert rect['x']<=point[0]<=rect['x']+rect['width'] and rect['y']<=point[1]<=rect['y']+rect['height'],point
        self.page.mouse.click(*point);mark=self.mark();start=now();delta=target['deltaM'];self.page.evaluate('([n,p,d])=>b4.armDraw(n,p,d)',[count,{o['objectId']:o['origin'] for o in before},delta])
        self.issue('Move Delta='+','.join(f'{v}m' for v in delta))
        # Numeric Move now sends an actual native preview/cancel cycle before
        # the final transform. Time from the original input through publication;
        # never mistake the unchanged preview revision for the committed edit.
        execute=self.wait("""m=>b4.calls.slice(m).find(c=>c.op==='execute'&&['transform_batch','move'].includes(c.command))||false""",mark);assert execute['ok'],execute
        targets=execute.get('targets') or [];ids=[x.get('id',x.get('bodyId')) for x in targets]
        assert target['entityId'] in ids or execute.get('entity')==target['entityId'],(target,execute)
        read=self.receipt(mark,'read',execute['revision']);after=self.wait("""([n,d,prior])=>{const a=b4.residents();if(a.length!==n)return false;const by=new Map(prior.map(o=>[o.objectId,o]));return a.some(o=>{const p=by.get(o.objectId);return p&&o.origin.every((v,i)=>Math.abs(v-p.origin[i]-d[i])<1e-7)})?a:false;}""",[count,delta,before])
        bo={r['objectId'] for r in before};ao={r['objectId'] for r in after};bg={r['geometryId'] for r in before};ag={r['geometryId'] for r in after}
        painted=self.wait('()=>b4.arm.done');assert painted['drawnCount']==count,painted
        reused_objects=len(bo&ao);reused_geometry=len(bg&ag);assert reused_objects>=count-1 and reused_geometry>=count-1,(reused_objects,reused_geometry,count)
        assert read['baseRevision']==execute['revision']-1 and read['rows']==1 and read.get('removedRows',0)==0,read
        assert read.get('deltaIds')==[target['entityId']],read
        return dict(wallMs=now()-start,drawAfterReadMs=painted['at']-read['at'],drawnCount=painted['drawnCount'],executeRpcMs=execute['rpcMs'],readRpcMs=read['rpcMs'],readBytes=read['bytes'],deltaRows=read['rows'],removedRows=read.get('removedRows',0),baseRevision=read['baseRevision'],revision=execute['revision'],targetId=target['entityId'],residentsBefore=count,residentsAfter=len(after),reusedObjectIds=reused_objects,reusedGeometryIds=reused_geometry,retainedObjectIdentityCount=reused_objects,retainedGeometryIdentityCount=reused_geometry,changedPlacementCount=sum(a['origin']!=b['origin'] for a in after for b in before if a['objectId']==b['objectId']))
    def save(self,path,layer=None):
        if layer:
            current=self.page.get_by_role('button',name='Current layer: '+layer,exact=True)
            if not current.is_visible():
                select=self.page.get_by_role('button',name='Set current layer: '+layer,exact=True)
                if select.count()==0:
                    tab=self.page.get_by_role('button',name='Layers',exact=True)
                    if tab.count():tab.first.click()
                expect(select).to_be_visible();select.click();expect(current).to_be_visible()
        start=now()
        with self.page.expect_download(timeout=120000) as event:self.issue('Save File='+path.name)
        event.value.save_as(path);wall=now()-start
        payload=json.loads(path.read_text());assert payload['kernelCheckpoint'],path
        return dict(wallMs=wall,bytes=path.stat().st_size,sha256=sha(path),file=path.name,revision=payload['kernelRevision'],checkpointSha256=hashlib.sha256(payload['kernelCheckpoint'].encode()).hexdigest())


def make_template(pw,url,chrome,out):
    w=Workbench(pw,url,chrome)
    try:
        mark=w.mark();w.issue('Box Width=1m Depth=1m Height=1m');created=w.receipt(mark,'execute');w.receipt(mark,'read',created['revision'])
        path=out/'template.tomo3d.json';w.save(path);return json.loads(path.read_text())
    finally:w.close()


def fixture_info(directory,count):
    manifest=json.loads((directory/'manifest.json').read_text());rows=manifest['fixtures'];row=rows[str(count)] if isinstance(rows,dict) else next(x for x in rows if x.get('components',x.get('count'))==count)
    source=directory/f'building-{count}.json';seed=json.loads(source.read_text());assert seed['kernelCheckpoint'];return row,source,seed


def main():
    ap=argparse.ArgumentParser(description=__doc__);ap.add_argument('--fixture-dir',required=True,type=Path);ap.add_argument('--out',required=True,type=Path);ap.add_argument('--repeats',type=int,default=3);ap.add_argument('--counts',nargs='+',type=int,choices=(100,500),default=[100,500]);args=ap.parse_args()
    out=args.out.resolve();out.mkdir(parents=True,exist_ok=True);dist=DESKTOP/'dist';chrome=os.environ.get('CHROMIUM_PATH') or shutil.which('chromium');assert chrome
    subprocess.run(['node','scripts/build-kernel.mjs','--verify-dist'],cwd=DESKTOP,check=True)
    wasm=next((dist/'assets').glob('prism_bg-*.wasm'));worker=next((dist/'assets').glob('kernelSessionV2.worker-*.js'))
    env=dict(platform=platform.platform(),cpu=platform.processor() or Path('/proc/cpuinfo').read_text().split('model name',1)[-1].split('\n',1)[0].split(':')[-1].strip(),viewport={**VIEWPORT,'dpr':DPR},renderer='SwiftShader (actual renderer in each repeat)',buildSha=subprocess.check_output(['git','rev-parse','HEAD'],cwd=ROOT,text=True).strip(),wasmSha256=sha(wasm),workerSha256=sha(worker),osCaches='not cleared; fresh browser processes per repeat and cold reopen')
    report={'schema':'tomo.b4.browser/1','environment':env,'fixtures':[]}
    with BRIDGE['server'](dist) as url,sync_playwright() as pw:
        template=make_template(pw,url,chrome,out)
        for count in args.counts:
            meta,source,seed=fixture_info(args.fixture_dir,count);row={'count':count,'fixtureSha256':sha(source),'fixtureSha256Kind':'seed JSON file bytes','metadata':meta,'repeats':[]};report['fixtures'].append(row)
            fixture=out/f'building-{count}.tomo3d.json';fixture.write_text(json.dumps({**template,**seed},separators=(',',':')))
            for rep in range(1,args.repeats+1):
                record={'repeat':rep,'errors':[]};row['repeats'].append(record);w=None
                try:
                    w=Workbench(pw,url,chrome);env['chromium']=w.browser.version
                    record.update(startupMs=w.startupMs,browserLaunchMs=w.launchMs,navigationToDrawMs=w.navigationToDrawMs,renderer=w.renderer)
                    record['load']=w.load(fixture,count);record['memory']=process_memory(w.browser,w.page);record['orbit']=w.orbit()
                    record['edit']=w.edit(meta['editTarget'],count)
                    saved=out/f'building-{count}-r{rep}-edited.tomo3d.json';record['save']=w.save(saved,meta.get('activeLayer','Structural'))
                    assert record['save']['revision']==record['edit']['revision']
                    record['errors'].extend(w.errors);w.close();w=None
                    cold=Workbench(pw,url,chrome)
                    try:
                        record['reopen']=cold.load(saved,count);record['reopen']['startupMs']=cold.startupMs
                        assert record['reopen']['revision']==record['save']['revision'];reopen_file=out/f'building-{count}-r{rep}-cold-resave.tomo3d.json';cold_save=cold.save(reopen_file,meta.get('activeLayer','Structural'));record['reopen']['checkpointSha256']=cold_save['checkpointSha256'];record['reopen']['coldSaveFile']=cold_save['file'];assert cold_save['checkpointSha256']==record['save']['checkpointSha256'];record['errors'].extend(cold.errors)
                    finally:cold.close()
                    assert not record['errors'],record['errors']
                except Exception as e:
                    record['errors'].append(str(e));print('FAIL',count,rep,str(e),flush=True)
                    if w is not None:record['errors'].extend(w.errors);w.close()
                finally:
                    (out/'browser-raw.json').write_text(json.dumps(report,indent=2,ensure_ascii=False))
                if not record['errors']:print(count,rep,'load ms',round(record['load']['wallMs'],1),'p95 frame ms',round(record['orbit']['p95Ms'],1),'edit ms',round(record['edit']['wallMs'],1),'resident reuse',record['edit']['reusedGeometryIds'],flush=True)
    if any(r['errors'] for f in report['fixtures'] for r in f['repeats']):raise SystemExit(1)

if __name__=='__main__':main()
