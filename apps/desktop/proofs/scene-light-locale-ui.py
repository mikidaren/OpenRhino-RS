"""Actual zh-CN light command catalog and staged placement prompts."""
import os,sys,re,runpy
from pathlib import Path
from playwright.sync_api import sync_playwright,expect
issue=runpy.run_path(str(Path(__file__).with_name('blueprint-cluster-ui.py')))['issue']
with sync_playwright() as pw:
 b=pw.chromium.launch(executable_path=os.environ['CHROMIUM_PATH'],args=['--enable-gpu','--use-angle=d3d11','--disable-software-rasterizer']);p=b.new_page(locale='zh-CN',viewport={'width':1600,'height':950});errors=[];p.on('pageerror',lambda e:errors.append(str(e)))
 p.goto(sys.argv[1],wait_until='domcontentloaded');p.locator('.viewport3d canvas').first.wait_for();cmd=p.locator('.command-bar__input');prompt=p.locator('.command-bar__prompt-text')
 assert p.evaluate("asset=>performance.getEntriesByType('resource').some(r=>r.name.endsWith(asset))",os.environ['LIGHT_PROOF_INDEX'])
 def verify():
  expect(prompt).to_contain_text(re.compile(r'[\u3400-\u9fff]'));text=prompt.inner_text();assert 'Pick ' not in text,text;return text
 for name,points in [('PointLight',[]),('Spotlight',['0,0,3']),('DirectionalLight',['0,0,5']),('LinearLight',['0,0,3']),('RectangularLight',['0,0,3','2,0,3'])]:
  if cmd.evaluate('e=>e.readOnly'):
   cmd.focus();cmd.evaluate("""(e,t)=>{e.select();let d=new DataTransfer();d.setData('text/plain',t);e.dispatchEvent(new ClipboardEvent('paste',{clipboardData:d,bubbles:true,cancelable:true}));}""",name)
   expect(cmd).to_have_value(name)
  else:cmd.fill(name)
  suggest=p.locator('.command-suggest-item').filter(has_text=name).first;expect(suggest.locator('.command-suggest-item__summary')).to_contain_text(re.compile(r'[\u3400-\u9fff]'))
  cmd.press('Enter');found=[verify()]
  for point in points:issue(cmd,point);found.append(verify())
  print(name,found,flush=True);p.keyboard.press('Escape')
 assert not errors,errors;print('PASS five Chinese command summaries and all ten staged placement prompts',flush=True);b.close()
