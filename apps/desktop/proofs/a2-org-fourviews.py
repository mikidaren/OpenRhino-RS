"""Physical exact root selection and protection in model view panes, no private file."""
import json,os,sys,runpy,hashlib
from pathlib import Path
from playwright.sync_api import sync_playwright
from urllib.parse import urlsplit
url,fixture,mode=sys.argv[1:];assert urlsplit(url).hostname in ("localhost","127.0.0.1","::1")
p=Path(fixture);source=p.read_bytes();doc=json.loads(source)
here=Path(__file__).parent
s=runpy.run_path(str(here/"rhino-zoom-scope.py"))
with sync_playwright() as pw:
 b=pw.chromium.launch(executable_path=os.environ["CHROMIUM_PATH"],args=["--use-angle=swiftshader","--enable-unsafe-swiftshader"])
 page=b.new_page(viewport={"width":1500,"height":940},locale="en-US")
 page.add_init_script(s["OBSERVER"]+s["CAMERAS"]);errors=[];page.on("pageerror",lambda e:errors.append(str(e)));page.goto(url)
 page.get_by_label("Open TOMO3D project").set_input_files(str(p))
 wait=lambda fn,arg=None:page.wait_for_function(fn,arg=arg).json_value()
 wait("r=>proof.calls.some(c=>c.reply.ok&&c.reply.result?.op==='read'&&c.reply.revision===r)",doc["kernelRevision"])
 def submit(text):
    f=page.locator(".command-bar__input");f.fill(text);f.press("Enter")
 def prompt(s):
    wait("s=>document.querySelector('.command-bar__prompt-text')?.textContent?.includes(s)",s)
 def issue(text):
    submit(text)
    wait("s=>{const o=[...document.querySelectorAll('.command-bar__log-text')].at(-1);return o&&o.textContent.trim()!==s}",text)
    return page.locator(".command-bar__log-text").last.inner_text()
 def click(key,p,keymod=None):
    if keymod:page.keyboard.down(keymod)
    try:page.mouse.click(*page.evaluate("([k,p])=>proof.pixel(k,p)",[key,p]))
    finally:
       if keymod:page.keyboard.up(keymod)
 def receipts():return page.evaluate("()=>proof.calls.filter(c=>c.request.op==='execute').map(c=>[c.request.command,c.reply.revision,c.reply.ok])")
 def graph(revision):
    return wait("r=>proof.calls.find(c=>c.request.op==='read'&&c.reply.ok&&c.reply.revision===r)?.reply.result.documentGraph",revision)
 issue("4View");wait("()=>Object.keys(proof.poses()).length===4");issue("ZEA")
 page.evaluate("()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)))")
 click("top",[50.25,.25,.25])
 red=issue("Lock")
 if mode=="red":
    assert "standalone Rhino exact document" in red and not receipts(),(red,receipts())
    print(json.dumps({"viewport":"top/four views","lock":red,"native_writes":receipts()}),flush=True)
    sys.exit()
 print(red,flush=True)
 id=lambda x:"00000000-0000-4000-8000-0000000000"+x
 nonlocal_cursor=[1]
 def native_edit(kind,operation,target=None):
    nonlocal_cursor[0]+=1
    wait("n=>proof.calls.filter(c=>c.request.op==='execute').length===n",nonlocal_cursor[0])
    command,revision,ok=receipts()[-1];assert ok and command["type"]=="document_edit" and command["edit"]["kind"]==kind,command
    if kind=="properties":
        edit=command["edit"]["edit"];assert edit[0]["type"]==operation and (target is None or edit[0]["target"]==target),command
    if kind=="group":assert command["edit"]["edit"]["op"]==operation,command
    g=graph(revision);assert g["status"]=="ready",g
    if kind=="properties":
        for change in command["edit"]["edit"]:
            row=next(o for o in g["objects"] if o["id"]==change["target"])
            if change["type"]=="set_visibility":assert row["mode"]==("normal" if change["visible"] else "hidden"),row
            if change["type"]=="set_locked":assert row["mode"]==("locked" if change["locked"] else "normal"),row
            if change["type"]=="change_layer":assert row["layer"]==change["layer"],row
        assert all(l["visible"] and not l["locked"] for l in g["layers"])
    else:
        edit=command["edit"]["edit"]
        if edit["op"]=="group":assert next(r for r in g["groups"] if r["id"]==edit["id"])["members"]==edit["members"]
        else:assert all(r["id"]!=edit["id"] for r in g["groups"])
    return command,revision
 # Lock has already dispatched; the graph receipt identifies the exact sentinel.
 result=receipts()[-1];assert result[0]["edit"]["edit"]==[{"type":"set_locked","target":id("06"),"locked":True}]
 rev=result[1]
 assert next(o for o in graph(rev)["objects"] if o["id"]==id("06"))["mode"]=="locked"
 # Locked hit must not turn into an editable object. UnlockSelected is a
 # protected-object viewport selection, rather than guessing its ID.
 n=len(receipts());click("front",[50.25,.25,.25]);submit("Hide");prompt("select exact objects")
 assert len(receipts())==n,"locked surface unexpectedly hid"
 page.keyboard.press("Escape")
 # Global restore is model-wide and does not rely on selection.
 submit("UnlockSelected");prompt("UnlockSelected: click locked");click("front",[50.25,.25,.25]);prompt("Selected: 1");page.locator(".command-bar__input").press("Enter")
 command,rev=native_edit("properties","set_locked",id("06"));assert command["edit"]["edit"][0]["locked"] is False
 click("front",[50.25,.25,.25]);issue("Lock");command,rev=native_edit("properties","set_locked",id("06"));assert command["edit"]["edit"][0]["locked"] is True
 # Clipping never manufactures selected IDs. Hide now requests a valid
 # whole-root selection instead of rejecting a model view solely for clipping.
 # With nothing selected it still cannot publish; global UnlockAll is separate.
 issue("ClippingPlane");n=len(receipts());submit("Hide");prompt("select exact objects");assert len(receipts())==n
 page.keyboard.press("Escape")
 issue("UnlockAll");command,rev=native_edit("properties","set_locked",id("06"));assert command["edit"]["edit"][0]["locked"] is False
 issue("ClippingPlane")
 click("front",[50.25,.25,.25]);issue("Hide");command,rev=native_edit("properties","set_visibility",id("06"));assert command["edit"]["edit"][0]["visible"] is False
 submit("ShowSelected");prompt("ShowSelected: click hidden");click("front",[50.25,.25,.25]);prompt("Selected: 1");page.locator(".command-bar__input").press("Enter")
 command,rev=native_edit("properties","set_visibility",id("06"));assert command["edit"]["edit"][0]["visible"] is True
 click("top",[50.25,.25,.25]);issue("Hide");command,rev=native_edit("properties","set_visibility",id("06"));assert command["edit"]["edit"][0]["visible"] is False
 issue("ClippingPlane");issue("Show");command,rev=native_edit("properties","set_visibility",id("06"));assert command["edit"]["edit"][0]["visible"] is True
 issue("ClippingPlane")
 # ChangeLayer targets selected real entity rather than renderer ID.
 click("top",[50.25,.25,.25]);issue("ChangeLayer Name=Target");command,rev=native_edit("properties","change_layer",id("06"));assert command["edit"]["edit"][0]["layer"]==id("30")
 # Geometry roots are loose and the existing graph is fully authored. Select
 # two real roots in different panes and Group/Ungroup atomically.
 page.keyboard.press("Escape");submit("Group Name=A2Test");prompt("Group: select exact")
 click("front",[50.25,.25,.25]);click("right",[.25,6.25,.25],"Shift");page.locator(".command-bar__input").press("Enter")
 command,rev=native_edit("group","group");assert set(command["edit"]["edit"]["members"])=={id("06"),id("07")}
 groupid=command["edit"]["edit"]["id"]
 click("top",[50.25,.25,.25]);issue("Ungroup");_,rev=native_edit("group","ungroup")
 page.locator(".viewport3d canvas").first.focus();page.keyboard.press("Control+z")
 wait("r=>proof.calls.some(c=>c.request.command?.type==='undo'&&c.reply.ok&&c.reply.revision===r)",rev+1)
 assert set(next(g for g in graph(rev+1)["groups"] if g["id"]==groupid)["members"])=={id("06"),id("07")}
 page.locator(".viewport3d canvas").first.focus();page.keyboard.press("Control+y")
 wait("r=>proof.calls.some(c=>c.request.command?.type==='redo'&&c.reply.ok&&c.reply.revision===r)",rev+2)
 assert not graph(rev+2)["groups"]
 final=graph(rev+2);assert next(o for o in final["objects"] if o["id"]==id("06"))["layer"]==id("30")
 assert len(receipts())==13 and p.read_bytes()==source and not errors
 print(json.dumps({"viewport":"top/front/right four views","source_sha256":hashlib.sha256(source).hexdigest(),"native_receipts":receipts(),"page_errors":errors}),flush=True)
 b.close()
