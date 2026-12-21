"""Run physical four-pane camera history keys against the loopback production dist."""
import json, os, runpy, sys
from pathlib import Path
from playwright.sync_api import expect,sync_playwright
obs=runpy.run_path(str(Path(__file__).with_name('exact-interactions.py')))['OBSERVE']
extra=r'''
proof.panes={};proof.cameraFrame=0;
window.__THREE_DEVTOOLS__.addEventListener('observe',e=>{
 const r=e.detail;if(!r.isWebGLRenderer)return;
 const render=r.render.bind(r);
 r.render=(scene,camera)=>{
  const x=render(scene,camera);
  if(r.getRenderTarget()===null&&scene.isScene&&camera.isCamera&&r.domElement.closest('.viewport3d')){
    const v={copy(q){Object.assign(this,{x:q.x,y:q.y,w:q.z,h:q.w});return this;}};
    r.getCurrentViewport(v);
    const w=r.domElement.width,h=r.domElement.height;
    proof.panes[camera.uuid]={id:camera.uuid,ortho:camera.isOrthographicCamera,viewport:[v.x/w,v.y/h,v.w/w,v.h/h],
      position:camera.position.toArray(),q:camera.quaternion.toArray(),zoom:camera.zoom,fov:camera.fov,view:camera.matrixWorldInverse.toArray(),
      projection:camera.projectionMatrix.toArray(),frame:++proof.cameraFrame};
  }
  return x;
 };
});'''
out=Path(sys.argv[2]);out.mkdir(parents=True,exist_ok=True)
close=lambda a,b,t=1e-8: abs(a-b)<=t
def pose(x):return [*x['position'],*x['q'],x['zoom'],*x['view']]
def same(x,y):return all(close(a,b) for a,b in zip(pose(x),pose(y)))
with sync_playwright() as p:
 browser=p.chromium.launch(executable_path=os.environ['CHROMIUM_PATH'],args=['--use-angle=swiftshader','--enable-unsafe-swiftshader'])
 ctx=browser.new_context(locale='en-US',viewport={'width':1500,'height':950})
 ctx.add_init_script(obs+extra)
 page=ctx.new_page();page.set_default_timeout(12000)
 errors=[];page.on('pageerror',lambda e:errors.append(str(e)))
 page.goto(sys.argv[1],wait_until='domcontentloaded')
 cmd=page.locator('.command-bar__input')
 def run(text):
  if cmd.evaluate('el=>el.readOnly'):
   cmd.focus();cmd.evaluate('''(el,text)=>{
    const cd=new DataTransfer();cd.setData('text/plain',text);el.select();
    el.dispatchEvent(new ClipboardEvent('paste',{clipboardData:cd,bubbles:true,cancelable:true}));
   }''',text)
   expect(cmd).to_have_value(text)
  else:cmd.fill(text)
  cmd.press('Enter')
 def wait(js,arg=None):return page.wait_for_function(js,arg=arg).json_value()
 def snap(id):return page.evaluate('id=>proof.panes[id]',id)
 def frame():return page.evaluate('proof.cameraFrame')
 run('Box Width=6m Depth=4m Height=5m')
 box=wait("()=>proof.calls.find(x=>x.request.command?.type==='box'&&x.reply.ok)")
 mark=page.evaluate('proof.calls.length')
 page.get_by_role('button',name='4View',exact=True).first.click()
 start=wait('''()=>{const q=Object.values(proof.panes).filter(p=>p.viewport[2]>.45&&p.viewport[2]<.55);
  const front=q.find(p=>p.ortho&&p.viewport[0]<.2&&p.viewport[1]<.2);
  return q.length===4&&front&&{front,all:q};}''')
 front=start['front'];id=front['id'];canvas=page.locator('.viewport3d canvas').first
 r=canvas.bounding_box(); xy=(r['x']+.31*r['width'],r['y']+.80*r['height'])
 page.mouse.click(*xy)
 expect(canvas).to_be_focused()
 page.mouse.wheel(0,-260)
 changed=wait("([id,z])=>proof.panes[id]?.zoom>z&&proof.panes[id]",[id,front['zoom']])
 # A single wheel gesture may continue while OrbitControls damping settles.
 page.wait_for_timeout(240)
 changed=snap(id)
 page.keyboard.press('Home')
 undone=wait("([id,z])=>Math.abs(proof.panes[id]?.zoom-z)<1e-8&&proof.panes[id]",[id,front['zoom']])
 assert same(front,undone) and all(close(a,b) for a,b in zip(front['projection'],undone['projection'])),(front,undone)
 page.keyboard.press('End')
 redone=wait("([id,z])=>Math.abs(proof.panes[id]?.zoom-z)<1e-8&&proof.panes[id]",[id,changed['zoom']])
 assert same(changed,redone) and all(close(a,b) for a,b in zip(changed['projection'],redone['projection'])),(changed,redone)
 page.keyboard.press('Control+m')
 full=wait("id=>proof.panes[id]?.viewport[2]>.99&&proof.panes[id]",id)
 assert same(redone,full),(full,redone)
 page.screenshot(path=str(out/'front-maximized.png'))
 limit=frame()
 page.keyboard.press('Control+m')
 restored=wait("([id,n])=>proof.panes[id]?.frame>n&&proof.panes[id].viewport[2]<.55&&proof.panes[id]",[id,limit])
 assert same(full,restored),(full,restored)
 for original in start['all']:
  if original['id']!=id:assert same(original,snap(original['id'])),(original,snap(original['id']))
 assert page.evaluate("n=>proof.calls.slice(n).filter(c=>c.request.op==='execute').length",mark)==0
 assert not errors,errors
 page.screenshot(path=str(out/'quad-restored.png'))
 (out/'camera.json').write_text(json.dumps({'body':box,'front':front,'zoomed':changed,'undo':undone,'redo':redone,
  'maximized':full,'restored':restored},indent=2))
 print('PASS mutable front camera wheel + Home/End, Ctrl+M same Front pose, restore four panes without changing the other three cameras, zero model writes',flush=True)
 browser.close()
