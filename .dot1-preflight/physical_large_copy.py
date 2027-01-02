#!/usr/bin/env python3
"""Cold-open, select exact native roots, then use trusted Copy command/Space."""
import argparse,json,pathlib,re,time
from playwright.sync_api import sync_playwright,expect
OBS=r"""
window.events=[];window.packets=[];
document.addEventListener('keydown',e=>events.push({key:e.key,t:performance.now(),trusted:e.isTrusted,active:e.target?.className}),true);
let Orig=window.Worker;window.Worker=class extends Orig{constructor(url,opts){super(url,opts);if(!String(url).includes('kernelSessionV2.worker'))return;
 let pending=new Map(),post=this.postMessage.bind(this);this.postMessage=(msg,...rest)=>{if(typeof msg.input==='string'){
 let i=msg.input;let op=i.match(/"op":"([^"]+)"/)?.[1];let type=i.match(/"command":\{"type":"([^"]+)"/)?.[1];
 let packet={id:msg.id,op,type,post:performance.now(),inBytes:i.length};packets.push(packet);pending.set(msg.id,packet);
 }return post(msg,...rest);};
 this.addEventListener('message',e=>{let p=pending.get(e.data?.id);if(p){p.received=performance.now();let o=e.data?.output;
 if(typeof o==='string'){p.outBytes=o.length;p.ok=o.slice(0,300).includes('"ok":true');p.summary=o.slice(0,300).includes('"copyReceipt"');}
 else p.transportError=e.data?.transportError;pending.delete(p.id);}});
}};
"""
p=argparse.ArgumentParser();p.add_argument('url');p.add_argument('fixture');p.add_argument('output');p.add_argument('--chromium',required=True);p.add_argument('--count',type=int,default=4096);p.add_argument('--require-success',action='store_true');a=p.parse_args()
out=pathlib.Path(a.output);out.mkdir(parents=True,exist_ok=True)
with sync_playwright() as pw:
 browser=pw.chromium.launch(executable_path=a.chromium,headless=True,args=['--no-sandbox','--disable-dev-shm-usage','--use-angle=swiftshader','--enable-unsafe-swiftshader'])
 page=browser.new_page(locale='en-US',viewport={'width':1000,'height':700},accept_downloads=True)
 page.set_default_timeout(120000);page.add_init_script(OBS);errors=[];page.on('pageerror',lambda e:errors.append(str(e)));page.on('console',lambda e:print('console',e.type,e.text[:350],flush=True) if e.type=='error' else None)
 begin=time.monotonic();report={}
 def save(stage):
  report.update({'stage':stage,'wallSeconds':time.monotonic()-begin,'packets':page.evaluate('window.packets ?? []'),'keys':page.evaluate('window.events ?? []'),'errors':errors,'logs':page.locator('.command-bar__log-text').all_text_contents(),'selectionTotal':page.locator('.rhino-status-bar__selection-total').all_text_contents()})
  (out/'receipt.json').write_text(json.dumps(report,indent=2));print(stage,report['selectionTotal'],report['logs'][-4:],flush=True)
 def status(count):expect(page.locator('.rhino-status-bar__selection-total')).to_have_text(re.compile(r"/\s*"+str(count)+r"\s*(?:objects|个对象)"),timeout=120000)
 def cmd(s,key='Enter'):
  field=page.locator('.command-bar__input');field.fill(s);field.press(key)
 try:
  page.goto(a.url,wait_until='domcontentloaded');page.get_by_label('Open TOMO3D project').set_input_files(a.fixture);save('submitted-open');status(a.count);save('opened')
  canvas=page.locator('.pane--viewport .viewport3d canvas').first
  canvas.wait_for(state='visible')
  hit=canvas.evaluate('el=>{const b=el.getBoundingClientRect();for(const [u,v] of [[.50,.55],[.25,.60],[.65,.32],[.35,.72]]){const x=b.left+b.width*u,y=b.top+b.height*v;if(document.elementFromPoint(x,y)===el)return {x,y};}}')
  assert hit, "No physically reachable viewport canvas point"
  page.mouse.click(hit['x'],hit['y']);page.keyboard.press('Control+a')
  expect(page.locator('.rhino-status-bar__selection-count')).to_have_text(re.compile(r'^'+str(a.count)+r'\s'),timeout=120000);save('selected')
  cmd('Copy');cmd('0,0,0');cmd('131,0,0');save('staged')
  page.locator('.command-bar__input').press('Space')
  result=page.locator('.command-bar__log-text').filter(has_text=re.compile(r'Exact Copy complete|kernel result could not be confirmed|Copy:.*refused'))
  expect(result.last).to_be_visible(timeout=150000);save('copy-result')
  if 'Exact Copy complete.' in result.last.inner_text():
    status(a.count*2);page.screenshot(path=str(out/'copied.png'))
    cmd('Undo');status(a.count);save('undo')
    cmd('Redo');status(a.count*2);save('redo')
    with page.expect_download(timeout=150000) as d:cmd('Save')
    saved=json.loads(pathlib.Path(d.value.path()).read_text());assert saved['kernelRevision']==4
    report.update({'archiveBytes':len(saved['kernelCheckpoint']),'savedRev':saved['kernelRevision']});save('copy-undo-redo-save')
  else:
    page.screenshot(path=str(out/'quarantine.png'))
    if a.require_success:raise AssertionError("Candidate did not confirm exact Copy")
  if a.require_success:
    copies=[p for p in report['packets'] if p.get('type')=='copy_batch']
    assert len(copies)==1 and copies[0]['received']>copies[0]['post'] and copies[0]['outBytes']<1024*1024,copies
    assert any(e['trusted'] and e['key']==' ' for e in report['keys'])
    assert report['stage']=='copy-undo-redo-save' and not errors,report
 except BaseException as e:
  print('ERROR',str(e),flush=True)
  try:save('error');page.screenshot(path=str(out/'failure.png'))
  except BaseException as evidence_error:print('EVIDENCE ERROR',str(evidence_error),flush=True)
  raise
 finally:browser.close()
