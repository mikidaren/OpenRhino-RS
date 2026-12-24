"""Actual cold open & browser Save of a publicly generated empty V2 checkpoint."""
import hashlib,json,os,runpy,sys,tempfile
from pathlib import Path
from urllib.parse import urlsplit
from playwright.sync_api import sync_playwright

url,fixture,mode=sys.argv[1:];assert urlsplit(url).hostname in ('localhost','127.0.0.1','::1')
p=Path(fixture);source=p.read_bytes();doc=json.loads(source);assert doc['kernelRevision']==0
observer=runpy.run_path(str(Path(__file__).with_name('exact-interactions.py')))['OBSERVE']
with tempfile.TemporaryDirectory() as temp, sync_playwright() as pw:
 b=pw.chromium.launch(executable_path=os.environ['CHROMIUM_PATH'],args=['--use-angle=swiftshader','--enable-unsafe-swiftshader'])
 c=b.new_context(viewport={'width':1500,'height':940},locale='en-US',accept_downloads=True);c.add_init_script(observer);errors=[]
 def fresh():
    pg=c.new_page();pg.on('pageerror',lambda error:errors.append(str(error)));pg.goto(url);return pg
 def submit(pg,cmd):
    field=pg.locator('.command-bar__input');field.fill(cmd);field.press('Enter')
 def wait(pg,fn,arg=None):
    try:return pg.wait_for_function(fn,arg=arg).json_value()
    except Exception:
       print('diagnostic',fn,arg,pg.locator('.command-bar__log-text').all_text_contents()[-12:],pg.evaluate("proof.calls.map(c=>[c.request.op,c.reply.ok,c.reply.revision])"),flush=True)
       raise
 def log(pg,token):wait(pg,"s=>[...document.querySelectorAll('.command-bar__log-text')].at(-1)?.textContent.includes(s)",token)
 def save(pg):
    with pg.expect_download() as d:submit(pg,'Save')
    raw=Path(d.value.path()).read_bytes();return raw,json.loads(raw)
 def writes(pg):return pg.evaluate("proof.calls.filter(c=>c.request.op==='execute')")
 def settle_open(pg,raw):
    pg.get_by_label('Open TOMO3D project').set_input_files({'name':'public-r0.tomo3d.json','mimeType':'application/json','buffer':raw})
    wait(pg,"()=>proof.calls.some(c=>c.request.op==='stage_open'&&c.reply.ok&&c.reply.revision===0)")
    wait(pg,"()=>proof.committedRead(0)?.views?.length===0")
    log(pg,"Opened project")
    pg.evaluate("()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)))")
    submit(pg,'SelAll');log(pg,'SelAll: 0 exact whole object(s) selected.')
 ordinary=fresh();_,blank=save(ordinary);assert 'kernelRevision' not in blank and not writes(ordinary);ordinary.close()
 pg=fresh();settle_open(pg,source)
 before_raw,before=save(pg)
 print('settled r0 Save',json.dumps({'schemaVersion':before['schemaVersion'],'kernelRevision':before.get('kernelRevision'),'checkpoint':before.get('kernelCheckpoint'),'nativeCheckpointRequests':pg.evaluate("proof.calls.filter(c=>c.request.op==='checkpoint').length")}),flush=True)
 if mode=='red':
    assert 'kernelRevision' not in before and 'kernelCheckpoint' not in before and not writes(pg)
    assert pg.evaluate("proof.calls.filter(c=>c.request.op==='checkpoint').length")==0 and not errors and p.read_bytes()==source
    print('RED: ordinary file silently lost the settled native owner',flush=True);sys.exit()
 assert before['schemaVersion']=='tomo3d.project.kernel-session/2' and before['kernelRevision']==0 and before['kernelCheckpoint']==doc['kernelCheckpoint']
 initial=pg.evaluate("proof.calls.filter(c=>c.request.op==='checkpoint')")
 assert len(initial)==1 and initial[0]['request']['expectedRevision']==0 and initial[0]['reply']['revision']==0 and initial[0]['reply']['result']['archive']==doc['kernelCheckpoint']
 # Metadata is compared semantically apart from the actual save timestamp.
 def metadata(data):return {k:v for k,v in data['projectMetadata'].items() if k!='savedAt'}
 expected=metadata(doc)
 # Existing project reader normalizes the omitted optional commentGroups to an empty array.
 expected.setdefault('commentGroups',[])
 assert metadata(before)==expected,[(k,metadata(before).get(k),expected.get(k)) for k in set(metadata(before))|set(expected) if metadata(before).get(k)!=expected.get(k)]
 assert not writes(pg)
 # Save with a live command must be rejected, not downgraded to a legacy file.
 submit(pg,'Line');wait(pg,"()=>document.querySelector('.command-bar__prompt-text')?.textContent.includes('Start of line')")
 downloads=[];pg.on('download',lambda download:downloads.append(download.suggested_filename))
 pg.locator('.viewport3d canvas').first.focus();pg.keyboard.press('Control+s');log(pg,'No file was written.')
 assert pg.evaluate("proof.calls.filter(c=>c.request.op==='checkpoint').length")==1 and not downloads and not writes(pg)
 pg.keyboard.press('Escape');wait(pg,"()=>!document.querySelector('.command-bar__prompt-text')?.textContent.includes('Start of line')")
 _,after_cancel=save(pg);assert after_cancel['kernelRevision']==0 and after_cancel['kernelCheckpoint']==before['kernelCheckpoint']
 assert metadata(after_cancel)==metadata(before);assert not writes(pg)
 pg.close()
 # A fresh browser page cold-opens the actual downloaded archive (not the fixture).
 cold=fresh();settle_open(cold,before_raw);_,again=save(cold)
 assert again['kernelRevision']==0 and again['kernelCheckpoint']==before['kernelCheckpoint'] and metadata(again)==metadata(before)
 for token in ['SelAll','SelCrv','SelPt','Invert']:
    submit(cold,token);log(cold,f'{token}: 0 exact whole object(s) selected.')
 assert not writes(cold)
 # Prove native ownership still works on the cold-opened document.
 submit(cold,'Box Width=2m Depth=3m Height=4m');wait(cold,'()=>proof.committedRead(1)?.views?.length===1')
 submit(cold,'SelAll');log(cold,'SelAll: 1 exact whole object(s)')
 submit(cold,'Undo');wait(cold,'()=>proof.committedRead(2)?.views?.length===0');submit(cold,'SelAll');log(cold,'SelAll: 0 exact whole object(s)')
 _,r2=save(cold);assert r2['kernelRevision']==2 and not json.loads(r2['kernelCheckpoint'])['current']
 assert [row['request']['command']['type'] for row in writes(cold)]==['box','undo']
 assert not errors and p.read_bytes()==source
 print(json.dumps({'browser':b.version,'source_sha256':hashlib.sha256(source).hexdigest(),'r0_checkpoint_sha256':hashlib.sha256(before['kernelCheckpoint'].encode()).hexdigest(),'same_native_checkpoint_after_cold_reopen':True,'metadata_preserved':True,'source_default_normalization':'omitted commentGroups -> []','ordinary_no_owner_save':True,'interactive_save_refused':True,'cold_native_writes':[row['request']['command']['type'] for row in writes(cold)],'page_errors':errors}),flush=True);b.close()
