"""Physical native Box on Front, Right and tilted planes. No synthetic app geometry or RPC.
CHROMIUM_PATH=... TOMO_BOX_EVIDENCE=... python proofs/exact-box-cplane.py red|green
"""
import json,math,os,runpy,sys
from pathlib import Path
from playwright.sync_api import expect,sync_playwright

H=Path(__file__).resolve().parent
proof=runpy.run_path(str(H/'wave-m2-workbench.py'));Live=proof['Live']
srv=runpy.run_path(str(H/'wave2-parity.py'))['server']
dist=Path(os.getenv('TOMO_BOX_DIST',str(H.parent/'dist')))
out=Path(os.environ['TOMO_BOX_EVIDENCE']) if os.getenv('TOMO_BOX_EVIDENCE') else None
if out:out.mkdir(parents=True,exist_ok=True)
mode=sys.argv[1] if len(sys.argv)>1 else 'green';records=[]
def close_vec(a,b,tol=1e-8):
    assert math.dist([a[k] for k in 'xyz'],b)<tol,(a,b)
def no_model_writes(t,start,revision):
    assert not t.p.evaluate("([m,r])=>proof.calls.slice(m).some(c=>c.reply.ok&&c.reply.revision>r)",[start,revision])
def undo(t,before,after,revision):
    n=t.mark();t.canvas.focus();t.p.keyboard.press('Control+z');t.committed(n,'undo')
    old=t.read(revision+1);assert old['views']==before['views'] and old['undoDepth']==before['undoDepth']
    n=t.mark();t.canvas.focus();t.p.keyboard.press('Control+y');t.committed(n,'redo')
    new=t.read(revision+2);assert new['views']==after['views'] and new['undoDepth']==after['undoDepth']
def boot(t):
    t.issue('Line From=-6m,-4m,0m To=-2m,-4m,0m');t.committed(0,'line')
    t.read(1);t.p.locator('[data-osnap-mode=disable]').check()
def plane(t,command,label):
    t.issue(command);expect(t.log).to_contain_text(label)
def box(t,p0,p1):
    t.issue('Box');expect(t.log).to_contain_text('First corner of base')
    t.issue(p0);expect(t.log).to_contain_text('Other corner of base')
    t.issue(p1);expect(t.log).to_contain_text('Height along construction plane normal')
def finish(t,start,rev,before,physical_tolerance=1e-8):
    ack=t.committed(start,'box');cmd=ack['request']['command'];assert ack['reply']['revision']==rev+1
    after=t.read(rev+1)
    assert after['undoDepth']==before['undoDepth']+1
    assert all(row in after['views'] for row in before['views'])
    assert any(row['entityId']==cmd['id'] and row['display']['kind']=='body' and row['display']['status']=='ready' for row in after['views'])
    assert abs(cmd['width']-2)<physical_tolerance and abs(cmd['depth']-3)<physical_tolerance and abs(cmd['height']-4)<physical_tolerance,cmd
    return cmd,after
with srv(dist) as url,sync_playwright() as pw:
 b=pw.chromium.launch(executable_path=os.environ['CHROMIUM_PATH'],args=['--use-angle=swiftshader','--enable-unsafe-swiftshader'])
 cases=['front-physical-height','front-negative','front-cancel','front-physical-base','right','tilt','top-mm','front-osnap','front-stale-open','front-invalid-hover','front-blank'] if mode=='green' else ['front-blank']
 if os.getenv('TOMO_BOX_CASES'):cases=os.environ['TOMO_BOX_CASES'].split(',')
 for case in cases:
    t=Live(b,url)
    try:
      rev=0 if case=='front-blank' else 1
      if rev:boot(t);before=t.read(rev)
      else:t.p.locator('[data-osnap-mode=disable]').check()
      if case=='front-osnap':
        n=t.mark();t.issue('Line From=1m,2m,3m To=3m,2.25m,6m');t.committed(n,'line');rev=2;before=t.read(rev)
        t.p.locator('[data-osnap-mode=disable]').uncheck()
      archive=None
      if case=='front-stale-open':
        with t.p.expect_download() as download:t.issue('Save File=box-before.tomo3d.json')
        archive=Path(download.value.path()).read_bytes()
      if case=='top-mm':plane(t,'CPlaneWorldTop','World Top')
      elif case=='right':plane(t,'CPlaneWorldRight','World Right')
      elif case=='tilt':plane(t,'CPlane3Pt Origin=0,0,0 XPoint=1,0,0 YPoint=0,1,1','3-Point')
      else:plane(t,'CPlaneWorldFront','World Front')
      start=t.mark()
      if mode=='red':
        t.issue('Box');expect(t.log).to_contain_text('invalid exact placement');no_model_writes(t,start,rev)
      elif case=='front-blank':
        box(t,'w1m,2m,3m','w3m,2m,6m')
        before=t.read(0);assert before['views']==[] and before['undoDepth']==0
        t.p.mouse.move(*t.xy((3,-2,6)));t.inspect_ghost(start,0,1)
        t.issue('4m');cmd,after=finish(t,start,0,before)
        close_vec(cmd['placement']['origin'],[1,2,3]);undo(t,before,after,1)
      elif case=='top-mm':
        t.issue('Box');expect(t.log).to_contain_text('First corner of base')
        live_prompt=t.p.locator('.command-bar__prompt-text').first
        t.issue('0.15,-0.6,1.001');expect(live_prompt).to_contain_text('Other corner of base')
        t.issue('150mm 600mm');expect(live_prompt).to_contain_text('Height')
        t.issue('3001mm');ack=t.committed(start,'box_mm')
        cmd=ack['request']['command'];assert cmd['origin_mm']==[150,-600,1001] and cmd['size_mm']==[150,600,3001],cmd
        after=t.read(rev+1);assert after['undoDepth']==before['undoDepth']+1;undo(t,before,after,rev+1)
      elif case=='front-osnap':
        t.issue('Box');expect(t.log).to_contain_text('First corner of base')
        t.click((1,2,3));expect(t.log).to_contain_text('Other corner of base')
        t.click((3,2.25,6));expect(t.log).to_contain_text('second point must lie on the base plane')
        no_model_writes(t,start,rev)
        t.p.locator('[data-osnap-mode=project]').check()
        t.click((3,2.25,6));expect(t.log).to_contain_text('Height along construction plane normal')
        t.issue('4m');cmd,after=finish(t,start,rev,before)
        close_vec(cmd['placement']['origin'],[1,2,3]);undo(t,before,after,rev+1)
      elif case=='front-invalid-hover':
        t.issue('4View')
        t.wait("()=>[...proof.frames.values()].some(v=>v.canvas.isConnected&&v.vp.w<v.canvas.width*.6)")
        box(t,'w1m,2m,3m','w3m,2m,6m')
        t.p.mouse.move(*t.xy((3,-2,6)));t.inspect_ghost(start,rev,1)
        # Front camera looks directly along the frozen -Y Box normal; no
        # valid mouse height exists at this pane. The old ghost must disappear.
        r=t.canvas.bounding_box();t.p.mouse.move(r['x']+r['width']*.25,r['y']+r['height']*.75)
        gone="""()=>[...proof.frames].every(([scene,{canvas}])=>{
          const g=scene.getObjectByName('exact-native-batch-preview');
          return !canvas.isConnected||!g||!g.visible||!g.children.length})"""
        t.wait(gone);no_model_writes(t,start,rev)
        mark=t.mark();t.p.mouse.move(*t.xy((3,-3,6)));t.inspect_ghost(mark,rev,1)
        # Move out to the actual command bar: old ghost is no longer current,
        # but signed numeric confirmation is still a valid Rhino height.
        r=t.cmd.bounding_box();t.p.mouse.move(r['x']+r['width']/2,r['y']+r['height']/2)
        t.wait(gone);no_model_writes(t,start,rev)
        t.issue('4m');cmd,after=finish(t,start,rev,before)
        close_vec(cmd['placement']['origin'],[1,2,3]);undo(t,before,after,rev+1)
      elif case=='front-stale-open':
        box(t,'w1m,2m,3m','w3m,2m,6m')
        t.p.mouse.move(*t.xy((3,-2,6)));t.inspect_ghost(start,rev,1)
        old=t.p.evaluate("()=>proof.calls.find(c=>c.request.op==='open').request.documentId")
        file={'name':'box-before.tomo3d.json','mimeType':'application/json','buffer':archive}
        ingress=t.p.locator('input[type=file][accept*=".3dm"]')
        ingress.set_input_files(file)
        # File ingress intentionally refuses to replace a busy Rust document.
        expect(t.log).to_contain_text('current project was not changed')
        no_model_writes(t,start,rev)
        assert not t.p.evaluate("m=>proof.calls.slice(m).some(c=>c.request.op==='stage_open')",start)
        t.canvas.focus();t.p.keyboard.press('Escape')
        expect(t.p.locator('.command-bar__prompt-text').filter(has_text='Height along')).to_have_count(0)
        dialogs=[]
        def confirm(d):
          assert d.type=='confirm' and 'Start a blank project?' in d.message,d.message
          dialogs.append(d.message);d.accept()
        t.p.once('dialog',confirm);t.issue('New')
        t.wait("old=>proof.calls.some(c=>c.request.op==='close'&&c.request.documentId===old&&c.reply.ok)",old)
        assert len(dialogs)==1
        ingress.set_input_files(file)
        t.wait("()=>proof.calls.some(c=>c.request.op==='stage_open'&&c.reply.ok)")
        t.wait("()=>!document.querySelector('.command-bar__prompt-text')?.textContent.includes('Height along construction plane normal')")
        t.issue('4m')
        t.wait("""old=>proof.calls.some(c=>c.request.op==='read'&&c.request.documentId!==old&&c.reply.ok&&c.reply.revision===1)""",old)
        assert not t.p.evaluate("m=>proof.calls.slice(m).some(c=>c.request.command?.type==='box'&&c.reply.ok)",start)
        assert t.p.evaluate("old=>proof.calls.some(c=>c.request.op==='stage_open'&&c.reply.ok&&c.reply.documentId!==old)",old)
      elif case=='front-physical-base':
        t.issue('Box');expect(t.log).to_contain_text('First corner of base')
        t.click((1,0,3));expect(t.log).to_contain_text('Other corner of base')
        t.click((3,0,6));expect(t.log).to_contain_text('Height along construction plane normal')
        t.p.mouse.move(*t.xy((3,-4,6)));t.inspect_ghost(start,1,1)
        t.issue('4m');cmd,after=finish(t,start,1,before,.1);undo(t,before,after,2)
      elif case in ('front-physical-height','front-cancel'):
        box(t,'w1m,2m,3m','w3m,2m,6m')
        t.p.mouse.move(*t.xy((3,-2,6)));t.inspect_ghost(start,1,1)
        rows=t.p.evaluate("""m=>proof.calls.slice(m).filter(c=>c.request.op==='read'&&c.request.previewLease&&c.reply.ok).flatMap(c=>c.reply.result.views)""",start)
        assert len(rows)>0 and all(r['display']['kind']=='body' for r in rows)
        if out:t.canvas.screenshot(path=str(out/(case+'-preview.png')))
        if case=='front-cancel':
          t.p.keyboard.press('Escape')
          t.wait("()=>!document.querySelector('.command-bar__prompt-text')?.textContent.includes('Height along construction plane normal')")
          no_model_writes(t,start,1)
        else:
          t.click((3,-2,6));cmd,after=finish(t,start,1,before,.1)
          assert any(cmd['id']==r['entityId'] for r in rows)
          close_vec(cmd['placement']['normal'],[0,-1,0]);close_vec(cmd['placement']['origin'],[1,2,3]);undo(t,before,after,2)
      else:
        box(t,'w1m,2m,3m','2m 3m')
        t.issue('-400cm' if case=='front-negative' else '4m')
        cmd,after=finish(t,start,1,before)
        normal=[0,-1,0] if case=='front-negative' else [1,0,0] if case=='right' else [0,-math.sqrt(.5),math.sqrt(.5)]
        close_vec(cmd['placement']['normal'],normal)
        close_vec(cmd['placement']['origin'],[1,6,3] if case=='front-negative' else [1,2,3])
        undo(t,before,after,2)
      assert not t.errors,t.errors
      records.append({'case':case,'browser':b.version,'calls':t.p.evaluate('proof.calls')})
      print('PASS',case,flush=True)
    except Exception:
      t.dump();raise
    finally:
      if out:(out/'actual-rpc.json').write_text(json.dumps(records,indent=2))
      t.p.close()
 b.close()
