"""Production native Line through physical four-view picks and command coordinates."""
import hashlib,json,math,os,runpy,sys
from pathlib import Path
from urllib.parse import urlsplit
from playwright.sync_api import sync_playwright

url,fixture,mode=sys.argv[1:];assert urlsplit(url).hostname in ("localhost","127.0.0.1","::1")
p=Path(fixture);source=p.read_bytes();doc=json.loads(source);rev=doc["kernelRevision"]
s=runpy.run_path(str(Path(__file__).with_name("rhino-zoom-scope.py")))
with sync_playwright() as pw:
 b=pw.chromium.launch(executable_path=os.environ['CHROMIUM_PATH'],args=['--use-angle=swiftshader','--enable-unsafe-swiftshader'])
 page=b.new_page(viewport={'width':1500,'height':940},locale='en-US')
 page.add_init_script(s['OBSERVER']+s['CAMERAS']);errors=[];page.on('pageerror',lambda e:errors.append(str(e)));page.goto(url)
 page.get_by_label('Open TOMO3D project').set_input_files(str(p))
 def wait(fn,arg=None):return page.wait_for_function(fn,arg=arg).json_value()
 wait('r=>proof.committedRead(r)',rev)
 field=page.locator('.command-bar__input')
 def submit(text):field.fill(text);field.press('Enter')
 def prompt(text):wait("s=>document.querySelector('.command-bar__prompt-text')?.textContent.includes(s)",text)
 def log(text):wait("s=>[...document.querySelectorAll('.command-bar__log-text')].at(-1)?.textContent.includes(s)",text)
 def at(pane,xyz):return page.evaluate('([k,p])=>proof.pixel(k,p)',[pane,xyz])
 def click(pane,xyz):page.mouse.click(*at(pane,xyz))
 def assert_near(actual,wanted,tol=.4):assert max(abs(actual[k]-wanted[i]) for i,k in enumerate(['x','y','z']))<tol,(actual,wanted)
 def writes():return page.evaluate("proof.calls.filter(c=>c.request.op==='execute').map(c=>[c.request.command,c.reply.revision,c.reply.ok])")
 def read(r):return wait('r=>proof.committedRead(r)',r)
 submit('4View');wait('()=>Object.keys(proof.poses()).length===4');submit('ZEA');log('ZoomExtents: fitting all objects in all viewports')
 page.evaluate('()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)))')
 click('top',[18,4,0]);submit('Line')
 if mode=='red':
    log('single Perspective view');assert not writes();print(json.dumps({'line':'single Perspective view refused','native_writes':writes()}));sys.exit()
 prompt('Start of line:');click('top',[18,4,0]);prompt('End of line:')
 page.mouse.move(*at('front',[22,4,4]))
 preview=wait("""()=>{for (const scene of proof.frames.keys()) {
    const c=scene.getObjectByName('RhinoInteractivePreview')?.getObjectByName('preview_curve_0');
    const a=c?.geometry?.getAttribute('position')?.array;
    if(a&&a.length===6&&Math.abs(a[5]-4)<.4)return Array.from(a);
 }}""")
 assert max(abs(a-b) for a,b in zip(preview,[18,4,0,22,4,4]))<.4,preview
 assert not writes()
 if os.getenv("A3_PREVIEW_PNG"):page.screenshot(path=os.environ["A3_PREVIEW_PNG"])
 click('front',[22,4,4]);log('Exact Line complete.')
 first=writes()[-1];assert first[2] and first[1]==rev+1 and first[0]['type']=='line';print('physical',first,flush=True)
 assert_near(first[0]['start'],[18,4,0]);assert_near(first[0]['end'],[22,4,4])
 assert any(v['entityId']==first[0]['id'] for v in read(rev+1)['views'])
 # Four-view second line starts in Right, ends in Perspective, both real physical picks.
 mid=[(first[0]['start'][k]+first[0]['end'][k])/2 for k in ['x','y','z']]
 submit('Line');prompt('Start of line:');click('right',mid);prompt('End of line:')
 click('perspective',[18,-4,0]);log('Exact Line complete.')
 second=writes()[-1];assert second[2] and second[1]==rev+2 and second[0]['type']=='line';print('physical',second,flush=True)
 assert_near(second[0]['start'],mid,1e-7);assert_near(second[0]['end'],[18,-4,0]) # real off-plane midpoint Osnap retained
 assert any(v['entityId']==second[0]['id'] for v in read(rev+2)['views'])
 # Current project units are irrelevant for suffix-labelled explicit points; no mouse source is synthesized.
 submit('Line');prompt('Start of line:');submit('r1m,2m,3m');log('choose a start point');prompt('Start of line:')
 submit('w20m,5m,0m');prompt('End of line:');submit('500mm');log('Length requires a verified direction');assert len(writes())==2
 submit('r500mm,0m,2m');log('Exact Line complete.');typed=writes()[-1];assert typed[2] and typed[1]==rev+3
 assert_near(typed[0]['start'],[20,5,0],1e-10);assert_near(typed[0]['end'],[20.5,5,2],1e-10)
 assert any(v['entityId']==typed[0]['id'] for v in read(rev+3)['views'])
 # Native one-step Undo and Redo, with exact identity and all other bodies unchanged.
 page.locator('.viewport3d canvas').first.focus();page.keyboard.press('Control+z');after=read(rev+4)
 assert not any(v['entityId']==typed[0]['id'] for v in after['views'])
 page.locator('.viewport3d canvas').first.focus();page.keyboard.press('Control+y');after=read(rev+5)
 assert any(v['entityId']==typed[0]['id'] for v in after['views'])
 assert set(v['entityId'] for v in read(rev)['views']).issubset(v['entityId'] for v in after['views'])
 submit('Line');prompt('Start of line:');submit('w20m,5m,0m');prompt('End of line:');page.keyboard.press('Escape')
 wait("()=>!document.querySelector('.command-bar__prompt-text')?.textContent.includes('End of line:')")
 submit('ClippingPlane');log('ClippingPlane: ON');submit('Line');log('unclipped model viewport');assert len(writes())==5
 assert not errors and p.read_bytes()==source,(errors,writes())
 print(json.dumps({'browser':b.version,'source_sha256':hashlib.sha256(source).hexdigest(),'native_receipts':writes(),'preview_world':preview,'page_errors':errors}));b.close()
