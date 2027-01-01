#!/usr/bin/env python3
"""Verify real Rust WASM Bake, project round-trip, and exact body equality.

First run blueprint-cluster-ui.py to produce its ordinary packed/unpacked fixture.
Run Vite with VITE_PRISM_WASM=1 VITE_CANONICAL_KERNEL=1 VITE_CANONICAL_ARCHIVE_READ=1
and the actual generated matching-protocol WASM, or serve the packaged build.
CHROMIUM_PATH=/path/to/chromium python blueprint-cluster-native-ui.py URL OUTPUT_DIR
"""
import json,os,sys,re
from pathlib import Path
from playwright.sync_api import sync_playwright,expect

def issue(cmd,text):
    if cmd.evaluate('e=>e.readOnly'):
        cmd.focus();cmd.evaluate("""(e,t)=>{e.select();let d=new DataTransfer();d.setData('text/plain',t);e.dispatchEvent(new ClipboardEvent('paste',{clipboardData:d,bubbles:true,cancelable:true}));}""",text)
        expect(cmd).to_have_value(text)
    else: cmd.fill(text)
    cmd.press('Enter')

url=sys.argv[1]; root=Path(sys.argv[2]); out=root/'wasm';out.mkdir(exist_ok=True)
with sync_playwright() as pw:
 b=pw.chromium.launch(executable_path=os.environ['CHROMIUM_PATH'],headless=True,args=['--no-sandbox','--disable-dev-shm-usage','--use-angle=swiftshader','--enable-unsafe-swiftshader'])
 results=[]
 for name in ['packed-edited','unpacked-edited']:
  p=b.new_page(viewport={'width':1920,'height':1080},locale='en-US',accept_downloads=True); p.set_default_timeout(120000)
  errors=[];p.on('pageerror',lambda e:errors.append(str(e)))
  p.goto(url,wait_until='domcontentloaded',timeout=120000)
  p.get_by_label('Open TOMO3D project').set_input_files(root/(name+'.orbp'))
  cmd=p.locator('.command-bar__input')
  if not p.locator('.bp-root').is_visible(): issue(cmd,'Grasshopper')
  p.locator('.bp-root').wait_for(timeout=120000)
  expect(p.get_by_test_id('gh-component-ribbon').get_by_role('tabpanel')).to_have_attribute('aria-busy','false',timeout=120000)
  p.get_by_role('button',name='Fit View',exact=True).click()
  p.locator('.bp-btn--compile').click()
  expect(p.get_by_test_id('bp-bake-all-btn')).to_be_enabled(timeout=120000)
  p.get_by_test_id('bp-bake-all-btn').click()
  expect(p.locator('.command-bar__log-text').filter(has_text='Bake: 1 exact B-Rep bodies in one Rust edit.').last).to_be_visible(timeout=120000)
  with p.expect_download(timeout=120000) as dl: issue(cmd,'Save')
  path=out/(name+'.tomo3d.json');dl.value.save_as(path)
  saved=json.loads(path.read_text());history=json.loads(saved['kernelCheckpoint'])
  assert len(history['current'])==1 and saved['kernelRevision']==1
  fixture=json.loads((root/(name+'.orbp')).read_text())
  assert saved['projectMetadata']['blueprint'].get('clusters')==fixture.get('clusters')
  assert saved['projectMetadata']['commentGroups']==fixture['commentGroups']
  p.screenshot(path=out/(name+'.png'))
  results.append((path,saved))
  assert not errors,errors
  p.close()
 # Each independent Bake assigns a new root ID; compare all geometry and
 # internal B-Rep topology, not mutable application identities across bakes.
 def exact_body(saved):
  history=json.loads(saved['kernelCheckpoint'])
  archive=json.loads(history['snapshots'][history['current'][0]]['archive'])
  del archive['id']
  return archive
 assert exact_body(results[0][1])==exact_body(results[1][1])
 print([(p.name,d['kernelRevision']) for p,d in results],flush=True)
 # Cold reopen packed native project, not just a standalone graph.
 p=b.new_page(viewport={'width':1920,'height':1080},locale='en-US',accept_downloads=True);p.set_default_timeout(120000)
 p.goto(url,wait_until='domcontentloaded',timeout=120000)
 p.get_by_label('Open TOMO3D project').set_input_files(results[0][0])
 expect(p.locator('.rhino-status-bar__selection-total')).to_have_text(re.compile(r'/\s*1\s*objects'),timeout=120000)
 cmd=p.locator('.command-bar__input');issue(cmd,'Grasshopper')
 p.locator('[data-bp-cluster="1"]').wait_for(timeout=120000)
 with p.expect_download(timeout=120000) as dl: issue(cmd,'Save')
 cold=json.loads(Path(dl.value.path()).read_text())
 assert cold['kernelRevision']==results[0][1]['kernelRevision']
 assert json.loads(cold['kernelCheckpoint'])==json.loads(results[0][1]['kernelCheckpoint'])
 assert cold['projectMetadata']['blueprint']['clusters']==results[0][1]['projectMetadata']['blueprint']['clusters']
 assert cold['projectMetadata']['commentGroups']==results[0][1]['projectMetadata']['commentGroups']
 print('native project cold reopen: exact checkpoint, cluster metadata identical',flush=True)
 p.close();b.close()
