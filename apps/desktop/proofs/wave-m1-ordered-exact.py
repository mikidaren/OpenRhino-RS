"""Production Chromium acceptance for M1. Set CHROMIUM_PATH, serve the built app
on localhost, then run: python proofs/wave-m1-ordered-exact.py URL [Join Split SplitPoint Trim Offset Extend].
Input is real command-bar/key/pointer input; the observer only reads actual Worker responses and rendered Three objects.
"""
import os
import re
import runpy
import sys
from pathlib import Path
from urllib.parse import urlsplit
from playwright.sync_api import expect, sync_playwright

url=sys.argv[1]
assert urlsplit(url).hostname in {"localhost","127.0.0.1","::1"}
cases=sys.argv[2:] or ["Join","Split","SplitPoint","Trim","Offset","Extend"]
observer=runpy.run_path(str(Path(__file__).with_name("exact-interactions.py")))["OBSERVE"]
observer+="""
proof.world=p=>{
  const it=[...proof.frames].find(([,f])=>f.canvas.isConnected);
  if(!it)return;
  const [, {canvas,camera,vp}]=it, r=canvas.getBoundingClientRect(), n=camera.position.clone().set(...p).project(camera);
  return [r.left+(vp.x+(n.x+1)*vp.w/2)*r.width/canvas.width,r.bottom-(vp.y+(n.y+1)*vp.h/2)*r.height/canvas.height];
};
proof.hasGhost=()=>[...proof.frames].some(([scene,f])=>f.canvas.isConnected&&!!scene.getObjectByName('exact-corner-preview'));
"""
def verify(browser,name):
    page=browser.new_page(viewport={"width":1600,"height":950},locale="en-US")
    errors=[]
    page.on("pageerror",lambda e:errors.append(str(e)))
    page.add_init_script(observer);page.set_default_timeout(23000)
    field=page.locator(".command-bar__input")
    canvas=page.locator(".viewport3d canvas").first
    log=page.locator(".command-bar__log-text").last
    wait=lambda fn,arg=None:page.wait_for_function(fn,arg=arg).json_value()
    def issue(value):
        if field.evaluate("e=>e.readOnly"):
            field.focus()
            field.evaluate("""(e,t)=>{e.select();const d=new DataTransfer();d.setData('text/plain',t);
              e.dispatchEvent(new ClipboardEvent('paste',{clipboardData:d,bubbles:true,cancelable:true}));}""",value)
            expect(field).to_have_value(value)
        else: field.fill(value)
        field.press("Enter")
    def xy(p):return page.evaluate("p=>proof.world(p)",p)
    def click(p):page.mouse.click(*xy(p))
    def mark():return page.evaluate("proof.calls.length")
    def command(start,name):
        q=wait("([i,k])=>proof.calls.slice(i).find(x=>x.request.command?.type===k)",[start,name])
        assert q["reply"].get("ok"),q
        return q
    def views(rev):
        r=wait("""r=>proof.calls.findLast(x=>x.request.op==='read'&&!x.request.entityId&&!x.request.previewLease&&x.reply.revision===r&&x.reply.ok)""",rev)
        return {v["entityId"]:v["display"] for v in r["reply"]["result"]["views"]}
    def make(a,b):
        fmt=lambda p:",".join(str(c)+"m" for c in p)
        start=mark();issue("Line From="+fmt(a)+" To="+fmt(b))
        q=command(start,"line");views(q["reply"]["revision"])
        return q["request"]["command"]["id"],q["reply"]["revision"]
    def ends(row):
        o=row["placement"]["origin"]
        return {(round(o["x"]+p[0],6),round(o["y"]+p[1],6),round(o["z"]+p[2],6)) for p in [row["positions"][0],row["positions"][-1]]}
    try:
        page.goto(url,wait_until="domcontentloaded");canvas.wait_for();wait("()=>!!proof.world([0,0,0])")
        a,rev=make([-8,0,0],[0 if name in ("Join","Extend") else 8,0,0])
        b=None
        if name=="Join":b,rev=make([0,0,0],[0,7,0])
        if name in ("Split","Trim","Extend"):
            x=4 if name=="Extend" else 0
            b,rev=make([x,-7,0],[x,7,0])
        if name=="SplitPoint":
            disable=page.locator("[data-osnap-dock]").get_by_role("checkbox",name="Disable",exact=True)
            if disable.is_visible():disable.check()
            issue("SnapSize Size=1")
            grid=page.locator(".rhino-aid-toggle").filter(has_text=re.compile(r"^Grid Snap(?:\s|$)")).first
            if grid.get_attribute("aria-pressed")!="true":grid.click()
            pos=mark();issue("Point");click([0,0,0]);canvas.press("Enter")
            point=command(pos,"point");b=point["request"]["command"]["id"];rev=point["reply"]["revision"]
            views(rev)
        issue("SelNone");before=views(rev)
        start=mark();issue("Split" if name=="SplitPoint" else name)
        if name=="Join":
            click([-5,0,0]);click([0,5,0]);canvas.press("Enter")
        elif name in ("Split","SplitPoint"):
            click([-5,0,0]);canvas.press("Enter");expect(log).to_contain_text("cutting objects")
            click([0,0 if name=="SplitPoint" else 5,0]);canvas.press("Enter")
        elif name in ("Trim","Extend"):
            click([4 if name=="Extend" else 0,5,0]);canvas.press("Enter")
            click([-1 if name=="Extend" else 5,0,0])
            if name=="Trim":canvas.press("Enter")
        else:
            click([-5,0,0]);issue("Distance=2m");p=xy([-5,3,0]);page.mouse.move(*p)
            wait("()=>proof.hasGhost()")
            native_preview=wait("m=>proof.calls.slice(m).find(x=>x.request.op==='read'&&x.request.previewLease&&x.reply.ok)",start)
            assert native_preview["reply"]["revision"]==rev
            page.mouse.click(*p)
        q=command(start,"replace_exact" if name in ("Join","Split","SplitPoint") else "curve_edit")
        assert q["reply"]["revision"]==rev+1,q
        after=views(rev+1);cmd=q["request"]["command"]
        if name=="Join":
            assert cmd["edit"]["sources"]==[a,b] and set(after).isdisjoint(before) and len(after)==1
            assert ends(next(iter(after.values())))=={(-8,0,0),(0,7,0)}
        if name in ("Split","SplitPoint"):
            assert cmd["edit"]["targets"]==[a] and cmd["edit"]["cutters"]==[b]
            assert after[b]==before[b] and a not in after and len(after)==3
            assert {tuple(sorted(ends(row))) for id,row in after.items() if id!=b}=={
                ((-8,0,0),(0,0,0)),((0,0,0),(8,0,0))}
        if name in ("Trim","Extend"):
            assert cmd["edits"][0]["curve"]==a and cmd["edits"][0]["cutters"]==[b] and len(after)==2 and after[b]==before[b]
            survivor=next(row for id,row in after.items() if id!=b)
            assert ends(survivor)=={(-8,0,0),(4 if name=="Extend" else 0,0,0)}
        if name=="Offset":
            assert after[a]==before[a] and len(after)==2
            offset=next(row for id,row in after.items() if id!=a)
            assert ends(offset)=={(-8,2,0),(8,2,0)}
        start=mark();canvas.focus();page.keyboard.press("Control+z")
        assert command(start,"undo")["reply"]["revision"]==rev+2 and views(rev+2)==before
        assert not errors,errors
        print(f"PASS {name}: native geometry checked after physical input; single Undo restored all source displays",flush=True)
    except Exception:
        print(name,"last logs",page.locator(".command-bar__log-text").all_text_contents()[-12:],
              "receipt tail",page.evaluate("proof.calls.slice(-8).map(x=>[x.request.op,x.request.command?.type,x.reply.ok,x.reply.error])"),flush=True)
        raise
    finally:page.close()
with sync_playwright() as pw:
    browser=pw.chromium.launch(executable_path=os.environ["CHROMIUM_PATH"],args=["--use-angle=swiftshader","--enable-unsafe-swiftshader"])
    try:
        failures=[]
        for case in cases:
            try: verify(browser,case)
            except Exception as error:
                print(f"FAIL {case}: {error}",flush=True)
                failures.append(case)
        if failures:raise SystemExit("Failed physical cases: "+", ".join(failures))
    finally:browser.close()
