"""Run real viewport conic gestures over the frozen production localhost dist."""
import json, math, os, re, runpy, sys
from urllib.parse import urlsplit
from pathlib import Path
from playwright.sync_api import expect,sync_playwright
obs=runpy.run_path(str(Path(__file__).with_name('exact-interactions.py')))['OBSERVE']
url=sys.argv[1]
if urlsplit(url).hostname not in {"127.0.0.1","localhost","::1"}:
    raise SystemExit("Use a production loopback URL.")
out=Path(sys.argv[2])
out.mkdir(parents=True,exist_ok=True)
extra=r'''
proof.projectAny = p => {
  for(const [, {camera,canvas,vp}] of proof.frames){
    if(!canvas.isConnected)continue;
    const q=camera.position.clone().set(...p).project(camera),r=canvas.getBoundingClientRect();
    return [r.left+(vp.x+(q.x+1)*vp.w/2)*r.width/canvas.width,
            r.top+r.height-(vp.y+(q.y+1)*vp.h/2)*r.height/canvas.height];
  }
};
proof.conicGhost = () => {
  for(const [scene,{canvas}] of proof.frames) {
    if(!canvas.isConnected)continue;
    const object=scene.getObjectByName('preview_curve_0');
    if(object?.geometry?.attributes?.position?.count >= 16) {
      const pos=object.geometry.attributes.position;
      return {count:pos.count,closed:object.isLineLoop===true,
        start:[pos.getX(0),pos.getY(0),pos.getZ(0)],
        end:[pos.getX(pos.count-1),pos.getY(pos.count-1),pos.getZ(pos.count-1)]};
    }
  }
  return null;
};'''
def vec(obj): return [obj[key] for key in 'xyz']
def assert_near(a,b,e=1e-7): assert math.dist(a,b)<e,(a,b)
cases=[
    ('circle-radius','Circle',[[0,0,0]],[4,0,0],'2m','circle',[0,0,0],2,None),
    ('circle-diameter','Circle _Diameter',[[-2,0,0]],[2,0,0],None,'circle',[0,0,0],2,None),
    ('circle-three','Circle _3Point',[[2,0,0],[0,2,0]],[-2,0,0],None,'circle',[0,0,0],2,None),
    ('arc-center','Arc',[[0,0,0],[2,0,0]],[0,4,0],'90','arc',[0,0,0],2,math.pi/2),
    ('arc-start','Arc _StartPoint',[[2,0,0],[0,2,0]],[-2,0,0],None,'arc',[0,0,0],2,3*math.pi/2),
]
with sync_playwright() as p:
    browser=p.chromium.launch(executable_path=os.environ['CHROMIUM_PATH'],args=['--use-angle=swiftshader','--enable-unsafe-swiftshader'])
    evidence=[]
    ctx=browser.new_context(locale='en-US',viewport={'width':1500,'height':950})
    ctx.add_init_script(obs+extra)
    page=ctx.new_page()
    page.set_default_timeout(15000)
    errors=[]
    page.on('pageerror', lambda e:errors.append(str(e)))
    page.goto(url,wait_until='domcontentloaded')
    cmd=page.locator('.command-bar__input')
    def run(text):
        if cmd.evaluate('el=>el.readOnly'):
            cmd.focus()
            cmd.evaluate('''(el,text)=>{
                el.select(); const data=new DataTransfer(); data.setData('text/plain',text);
                el.dispatchEvent(new ClipboardEvent('paste',{clipboardData:data,bubbles:true,cancelable:true}));
            }''',text)
            expect(cmd).to_have_value(text)
        else: cmd.fill(text)
        cmd.press('Enter')
    def until(js,arg=None): return page.wait_for_function(js,arg=arg)
    def xy(v):
        coord=page.evaluate('v=>proof.projectAny(v)',v)
        assert coord, v
        rect=page.locator('.viewport3d canvas').first.bounding_box()
        assert rect['x']<coord[0]<rect['x']+rect['width'] and rect['y']<coord[1]<rect['y']+rect['height'],(v,coord,rect)
        return coord
    page.locator('.viewport3d canvas').first.wait_for()
    until('()=>!!proof.projectAny([0,0,0])')
    page.locator('[data-osnap-dock]').get_by_role('checkbox',name='Disable',exact=True).check()
    run('SnapSize Size=1')
    grid=page.locator('.rhino-aid-toggle').filter(has_text=re.compile(r'^Grid Snap(?:\s|$)')).first
    if grid.get_attribute('aria-pressed')!='true': grid.click()
    expect(grid).to_have_attribute('aria-pressed','true')
    for key,name,points,cursor,typed,kind,center,radius,sweep in cases:
        mark=page.evaluate('proof.calls.length')
        group='circle' if kind=='circle' else 'arc'
        nav=page.get_by_role('navigation',name='Rhino tool palette')
        slot=nav.locator(f'[data-slot-id="{group}"]')
        if key in ('circle-radius','arc-center'):
            button=slot.get_by_role('button',name=group.title(),exact=True)
        else:
            slot.get_by_role('button',name=f'Open {group.title()} flyout',exact=True).click()
            variant={'circle-diameter':'circle-1-2','circle-three':'circle-1-3','arc-start':'arc-1-2'}[key]
            button=page.locator(f'[data-flyout-group="{group}"] [data-item-id="{variant}"]').get_by_role("button")
        expect(button).to_be_enabled(timeout=6000)
        button.click()
        prompt=page.locator('.command-bar__prompt-text').first
        expect(prompt).to_have_text(re.compile(r'(Center|Start|First)',re.I))
        for pt in points: page.mouse.click(*xy(pt))
        page.mouse.move(*xy(cursor))
        ghost=until('()=>proof.conicGhost()').json_value()
        assert ghost['closed']==(kind=='circle'),ghost
        assert page.evaluate('m=>proof.calls.slice(m).filter(r=>r.request.op==="execute").length',mark)==0, 'preview wrote geometry'
        page.screenshot(path=str(out/(key+'-ghost.png')))
        if typed: run(typed)
        else: page.mouse.click(*xy(cursor))
        r=until("""([m,k])=>proof.calls.slice(m).find(x=>x.request.command?.type===k&&x.reply.ok)""",[mark,kind]).json_value()
        req=r['request']; identity=req['command']['id']; rev=r['reply']['revision']
        assert_near(vec(req['command']['placement']['origin']),center)
        assert abs(req['command']['radius']-radius)<1e-7,req
        if sweep is not None: assert abs(req['command']['angles']['max']-sweep)<1e-9,req
        until("""([id,doc,rev])=>proof.calls.some(r=>r.request.op==='read'&&r.reply.ok&&r.reply.documentId===doc&&r.reply.revision===rev&&r.reply.result?.views?.some(v=>v.entityId===id&&v.display.representation==='conic_polyline'))""",[identity,req['documentId'],rev])
        assert page.evaluate('m=>proof.calls.slice(m).filter(r=>r.request.op==="execute"&&r.reply.ok).length',mark)==1
        run('Undo')
        undo=until("""([m,rev])=>proof.calls.slice(m).find(r=>r.request.command?.type==='undo'&&r.reply.ok&&r.reply.revision===rev+1)""",[mark,rev]).json_value()
        until("""([id,doc,rev])=>proof.calls.some(r=>r.request.op==='read'&&r.reply.ok&&r.reply.documentId===doc&&r.reply.revision===rev&&!r.reply.result?.views?.some(v=>v.entityId===id))""",[identity,req['documentId'],rev+1])
        evidence.append({'name':key,'ghost':ghost,'author':r,'undo':undo})
        print('PASS',key,identity,'radius',radius,'revision',rev,'one Undo',rev+1,flush=True)
    assert not errors,errors
    (out/'results.json').write_text(json.dumps(evidence,indent=2)+'\n')
    browser.close()
