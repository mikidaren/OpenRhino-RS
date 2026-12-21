"""Real Rhino toolbar/viewport Rectangle and Polygon proof on a production build."""
import argparse
import os
import re
from urllib.parse import urlsplit
from playwright.sync_api import expect, sync_playwright

OBSERVE="""
window.sectionShapeCalls=[];
const send=Worker.prototype.postMessage, owners=new WeakMap();
Worker.prototype.postMessage=function(msg,...rest){
  if(!owners.has(this)){
    const pending=new Map(); owners.set(this,pending);
    this.addEventListener('message',({data})=>{
      if(typeof data?.output!=='string'||!pending.has(data.id))return;
      try{ sectionShapeCalls.push({request:pending.get(data.id),reply:JSON.parse(data.output)}); }
      catch{} finally{ pending.delete(data.id); }
    });
  }
  if(typeof msg?.input==='string'){
    try{const request=JSON.parse(msg.input);if(request.protocolVersion===2)owners.get(this).set(msg.id,request);}
    catch{}
  }
  return send.call(this,msg,...rest);
};
"""
p=argparse.ArgumentParser(description=__doc__)
p.add_argument("url")
args=p.parse_args()
if urlsplit(args.url).hostname not in {"localhost","127.0.0.1","::1"}:p.error("Use a loopback URL.")
with sync_playwright() as pw:
    browser=pw.chromium.launch(executable_path=os.getenv("CHROMIUM_PATH"),
        args=["--use-angle=swiftshader","--enable-unsafe-swiftshader"])
    ctx=browser.new_context(viewport={"width":1400,"height":920},locale="en-US")
    ctx.add_init_script(OBSERVE)
    page=ctx.new_page()
    page.goto(args.url)
    cmd=page.locator(".command-bar__input")
    canvas=page.locator(".viewport3d canvas").first
    expect(canvas).to_be_visible(timeout=30000)
    def enter(text):
        cmd.focus()
        if cmd.evaluate("el=>el.readOnly"):
            cmd.evaluate("""(el,text)=>{
              el.select();const payload=new DataTransfer();payload.setData('text/plain',text);
              el.dispatchEvent(new ClipboardEvent('paste',{clipboardData:payload,bubbles:true,cancelable:true}));
            }""",text)
            expect(cmd).to_have_value(text)
        else:cmd.fill(text)
        cmd.press("Enter")
    def marker():return page.evaluate("sectionShapeCalls.length")
    def no_write(mark):
        assert not page.evaluate("n=>sectionShapeCalls.slice(n).some(c=>c.request.op==='execute')",mark)
    def receipt(mark,n):
        page.wait_for_function("n=>sectionShapeCalls.slice(n).some(c=>c.request.op==='execute')",arg=mark,timeout=30000)
        rows=page.evaluate("n=>sectionShapeCalls.slice(n).filter(c=>c.request.op==='execute')",mark)
        assert len(rows)==1 and rows[0]["reply"]["ok"],rows
        row=rows[0];command=row["request"]["command"]
        assert command["type"]=="polyline" and command["closed"] and len(command["points"])==n,command
        assert row["reply"]["revision"]==row["request"]["expectedRevision"]+1,row
        return row
    def at(u,v,click=True):
        r=canvas.bounding_box()
        x,y=r["x"]+r["width"]*u,r["y"]+r["height"]*v
        if click:page.mouse.click(x,y)
        else:page.mouse.move(x,y)
    def app_text(phrase):
        expect(page.locator(".command-bar").get_by_text(re.compile(phrase)).last).to_be_visible()

    enter("Top")
    base=page.locator('[data-slot-id="rectangle"] .rhino-sidebar-btn')
    expect(base).not_to_have_attribute("aria-disabled","true")
    mark=marker();base.click()
    app_text("First corner")
    at(.39,.43);app_text("Other corner");at(.60,.59,False)
    expect(page.locator(".viewport3d").get_by_text(re.compile(r"\d.*×.*\d")).last).to_be_visible()
    no_write(mark)
    at(.60,.59);rectangle=receipt(mark,4)

    for variant, prompt in (("Center and corner","Center point"),("Three-point rectangle","First corner")):
        page.locator('[data-slot-id="rectangle"] .rhino-left-palette__corner').click()
        tool=page.get_by_role("button",name=variant,exact=True)
        expect(tool).not_to_have_attribute("aria-disabled","true")
        mark=marker();tool.click();app_text(prompt)
        at(.35,.33)
        if variant=="Three-point rectangle":
            at(.49,.38);app_text("Third corner");no_write(mark)
            at(.57,.21)
        else:
            enter("Width=1000mm Height=2000mm")
        receipt(mark,4)

    mark=marker();page.locator('[data-slot-id="polygon"] .rhino-sidebar-btn').click()
    app_text("Number of sides");no_write(mark);enter("5")
    app_text("Center point");at(.55,.44);app_text("Vertex point");at(.65,.34,False);no_write(mark)
    at(.65,.34);polygon=receipt(mark,5)
    app_text("exact result published")
    cmd.evaluate("el=>el.blur()")
    mark=marker();page.keyboard.press("Control+z")
    page.wait_for_function("""([n,r,id,retained])=>{
      const calls=sectionShapeCalls.slice(n);
      const undo=calls.find(c=>c.request.op==='execute'&&c.request.command?.type==='undo'&&c.reply.ok&&
        c.request.expectedRevision===r&&c.reply.revision===r+1);
      return !!undo&&calls.some(c=>c.request.op==='read'&&c.reply.ok&&
        c.reply.revision===r+1&&c.reply.result?.views?.some(v=>v.entityId===retained)&&
        !c.reply.result.views.some(v=>v.entityId===id));
    }""",arg=[mark,polygon["reply"]["revision"],polygon["request"]["command"]["id"],rectangle["request"]["command"]["id"]])
    print("PASS real Rhino palette variants, no preview transaction, measured exact closed curve receipts, single Undo.")
    browser.close()
