"""Real native read-only Angle, physical four panes and project-unit named input."""
import hashlib,json,math,os,runpy,sys,tempfile
from pathlib import Path
from urllib.parse import urlsplit
from playwright.sync_api import sync_playwright

url,fixture,mode=sys.argv[1:];assert urlsplit(url).hostname in ('localhost','127.0.0.1','::1')
p=Path(fixture);source=p.read_bytes();doc=json.loads(source);rev=doc['kernelRevision']
checkpoint=doc['kernelCheckpoint'];doc['projectMetadata']['options']['units']='mm'
assert json.loads(json.dumps(doc))['kernelCheckpoint']==checkpoint
s=runpy.run_path(str(Path(__file__).with_name('rhino-zoom-scope.py')))
with tempfile.TemporaryDirectory() as tmp, sync_playwright() as pw:
 mm=Path(tmp)/'angle-public-mm.tomo3d.json';mm.write_text(json.dumps(doc))
 b=pw.chromium.launch(executable_path=os.environ['CHROMIUM_PATH'],args=['--use-angle=swiftshader','--enable-unsafe-swiftshader'])
 page=b.new_page(viewport={'width':1500,'height':940},locale='en-US');page.add_init_script(s['OBSERVER']+s['CAMERAS']);errors=[];page.on('pageerror',lambda e:errors.append(str(e)));page.goto(url)
 page.get_by_label('Open TOMO3D project').set_input_files(str(mm));
 def wait(fn,arg=None):return page.wait_for_function(fn,arg=arg).json_value()
 baseline=wait('r=>proof.committedRead(r)',rev);field=page.locator('.command-bar__input')
 def submit(text):field.fill(text);field.press('Enter')
 def prompt(text):wait("s=>document.querySelector('.command-bar__prompt-text')?.textContent.includes(s)",text)
 def log(text):wait("s=>[...document.querySelectorAll('.command-bar__log-text')].at(-1)?.textContent.includes(s)",text)
 def click(pane,xyz):page.mouse.click(*page.evaluate('([k,p])=>proof.pixel(k,p)',[pane,xyz]))
 def measurements():return page.evaluate("proof.calls.filter(c=>c.request.op==='measure_angle')")
 def writes():return page.evaluate("proof.calls.filter(c=>c.request.op==='execute')")
 def saved_checkpoint(name):
    with page.expect_download() as download:submit('Save File='+name)
    data=json.loads(Path(download.value.path()).read_text());assert data['kernelRevision']==rev
    return data['kernelCheckpoint']
 def assert_query(n):
    wait("n=>proof.calls.filter(c=>c.request.op==='measure_angle').length===n",n)
    q=measurements()[-1];assert q['reply']['ok'] and q['reply']['revision']==rev and q['request']['expectedRevision']==rev,q
    log('Exact Angle: ');return q
 saved_before=saved_checkpoint('angle-before.tomo3d.json') if mode=='green' else None
 # Mixed bare and suffix lengths distinguish metres vs millimetres in the actual request and result.
 submit('Angle From1=0,0,0 To1=1000,0,0 From2=0,0,0 To2=1000,1m,0');typed=assert_query(1)
 print('mixed units',json.dumps(typed),flush=True)
 assert typed['request']['to1']=={'x':1000 if mode=='red' else 1,'y':0,'z':0}
 assert typed['request']['to2']=={'x':1000 if mode=='red' else 1,'y':1,'z':0}
 assert abs(typed['reply']['result']['degrees']-(math.degrees(math.atan2(1,1000)) if mode=='red' else 45))<1e-10
 submit('4View');wait('()=>Object.keys(proof.poses()).length===4');submit('ZEA');log('ZoomExtents: fitting all objects in all viewports')
 page.evaluate('()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)))');click('top',[18,4,0]);submit('Angle')
 if mode=='red':
    log('single Perspective view');click('front',[18,4,0]);submit('Angle');log('single Perspective view')
    assert len(measurements())==1 and not writes() and not errors
    print(json.dumps({'top_front':'single Perspective view refused','measurement':typed,'native_writes':0}),flush=True);sys.exit()
 prompt('Start of first leg:');click('top',[18,4,0]);prompt('End of first leg:')
 click('top',[18,4,0]);log('choose a different finite endpoint');prompt('End of first leg:');assert len(measurements())==1
 click('perspective',[22,4,0]);prompt('Start of second leg:')
 click('front',[18,4,0]);prompt('End of second leg:')
 click('right',[18,4,4]);picked=assert_query(2)
 print('mouse measurement',json.dumps(picked),flush=True)
 q=picked['request'];d=picked['reply']['result']['degrees'];assert 87<d<93,(d,q)
 assert abs(q['from1']['z'])<1e-6 and abs(q['to1']['z'])<1e-6 and abs(q['from2']['z'])<.4 and abs(q['to2']['z']-4)<.4,q
 # Report must contain only the native receipt angle. Cancel and invalid typed legs must never issue a query.
 submit('Angle');prompt('Start of first leg:');click('front',[18,4,0]);prompt('End of first leg:');page.keyboard.press('Escape')
 wait("()=>!document.querySelector('.command-bar__prompt-text')?.textContent.includes('End of first leg:')")
 submit('Angle From1=0,0,0 To1=0,0,0 From2=0,0,0 To2=1000,1m,0');log('each leg must have different endpoints');assert len(measurements())==2
 submit('ClippingPlane');log('ClippingPlane: ON');submit('Angle');log('unclipped model viewport');assert len(measurements())==2
 assert not writes() and not errors and p.read_bytes()==source and json.loads(mm.read_text())['kernelCheckpoint']==checkpoint
 saved_after=saved_checkpoint('angle-after.tomo3d.json')
 assert saved_before==saved_after and baseline==wait('r=>proof.committedRead(r)',rev)
 assert not writes()
 print(json.dumps({'browser':b.version,'source_sha256':hashlib.sha256(source).hexdigest(),'kernel_checkpoint_sha256':hashlib.sha256(checkpoint.encode()).hexdigest(),'saved_checkpoint_sha256':hashlib.sha256(saved_after.encode()).hexdigest(),'saved_before_after_equal':True,'measurements':measurements(),'native_writes':0,'page_errors':errors}),flush=True);b.close()
