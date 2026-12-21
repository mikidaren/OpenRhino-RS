"""Production Chromium witness: real IndexedDB commits and opt-in reload recovery."""
import json
import os
import re
import runpy
import sys
from pathlib import Path
from urllib.parse import urlsplit
from playwright.sync_api import expect, sync_playwright

url = sys.argv[1]
assert urlsplit(url).hostname in {"localhost", "127.0.0.1", "::1"}
root = Path(os.environ.get("TOMO_PROOFS", str(Path(__file__).parent)))
shared = runpy.run_path(str(root / "rhino-shortcut-routing.py"))
OBSERVE, issue, project, open_project = (shared[k] for k in ("OBSERVE", "issue", "project", "open_project"))
TRACK_DB = """
proof.localSnapshots = [];
const written = new WeakSet(), put = IDBObjectStore.prototype.put;
IDBObjectStore.prototype.put = function(...args) {
  const tx = this.transaction, db = tx.db.name;
  if (/autosave|recovery/i.test(db) && !written.has(tx)) {
    written.add(tx);
    tx.addEventListener('complete',()=>proof.localSnapshots.push(db), {once:true});
  }
  return put.apply(this,args);
};
"""
cases = set(sys.argv[2:]) or {"exact", "ordinary", "blocked"}
with sync_playwright() as pw:
    browser = pw.chromium.launch(executable_path=os.environ["CHROMIUM_PATH"],
        args=["--use-angle=swiftshader", "--enable-unsafe-swiftshader"])
    def setup(context, page=None):
        if page is not None:
            page.reload(wait_until="domcontentloaded")
        else:
            page = context.new_page()
            page.goto(url, wait_until="domcontentloaded")
        page.set_default_timeout(20000)
        page.locator(".command-bar__input").wait_for()
        return page
    def read_native(page, predicate, args):
        return page.wait_for_function(predicate, arg=args).json_value()
    def save_visible(page):
        with page.expect_download() as d:
            issue(page, "Save")
        return json.loads(Path(d.value.path()).read_bytes())
    def new_context():
        ctx=browser.new_context(locale="en-US", viewport={"width": 1600,"height":940})
        ctx.add_init_script(OBSERVE+TRACK_DB)
        return ctx

    if "exact" in cases:
        ctx=new_context()
        ctx.add_init_script("""if(!localStorage.getItem('tomo3d.namedViews.v1')) {
          localStorage.setItem('tomo3d.namedViews.v1',JSON.stringify([{
            id:'prior-device-view',name:'Prior view',position:[8,5,12],target:[0,0,0],createdAt:1000
          }]));
        }""")
        page=setup(ctx)
        errors=[];page.on("pageerror", lambda err: errors.append(str(err)))
        issue(page,"Box Width=6m Depth=4m Height=5m")
        made=read_native(page,"()=>proof.calls.find(c=>c.request.command?.type==='box'&&c.reply.ok)",None)
        body=made["request"]["command"]["id"]
        read_native(page,"id=>proof.calls.some(c=>c.request.op==='read'&&c.reply.result?.views?.some(v=>v.entityId===id))",body)
        page.wait_for_function("()=>proof.localSnapshots.length>0")
        setup(ctx,page)
        assert not page.evaluate("id=>proof.calls.some(c=>c.request.op==='read'&&c.reply.result?.views?.some(v=>v.entityId===id))",body)
        issue(page,"RestoreAutosave")
        read_native(page,"id=>proof.calls.some(c=>c.request.op==='read'&&c.reply.result?.views?.some(v=>v.entityId===id))",body)
        page.wait_for_function("()=>!!proof.geom()")
        expect(page.locator(".command-bar__log-text").filter(has_text="RestoreAutosave: local recovery restored.").last).to_be_visible()
        issue(page,"RestoreAutosave")
        expect(page.locator(".command-bar__log-text").filter(has_text="The current project was not changed.").last).to_be_visible()
        page.locator(".viewport3d canvas").first.focus()
        mark=page.evaluate("proof.calls.length")
        page.keyboard.press("Control+z")
        read_native(page,"m=>proof.calls.slice(m).find(c=>c.request.command?.type==='undo'&&c.reply.ok)",mark)
        read_native(page,"([m,id])=>proof.calls.slice(m).find(c=>c.request.op==='read'&&c.reply.ok&&!c.reply.result.views.some(v=>v.entityId===id))",[mark,body])
        assert not errors,errors
        ctx.close()
        print("PASS real Chromium: exact Box auto-saved to IndexedDB, not reopened until RestoreAutosave, native Undo still restores history",flush=True)

    if "ordinary" in cases:
        ctx=new_context();page=setup(ctx)
        errors=[];page.on("pageerror", lambda err: errors.append(str(err)))
        record={"id":"autosave-witness", "name":"Ordinary line", "layer":"Default","kind":"Line",
            "closed":False,"points":[{"x":-4,"y":0,"z":0},{"x":5,"y":0,"z":0}]}
        open_project(page,project(curves=[record]))
        log=page.locator(".command-bar__log-text")
        expect(log.filter(has_text=re.compile("opened|loaded",re.I)).last).to_be_visible()
        issue(page,"SelAll")
        issue(page,"Move Delta=0,2,0")
        edited=save_visible(page)
        named=next(c for c in edited["curves"] if c["id"]==record["id"])
        assert named["points"][0]["y"]==2,edited
        page.wait_for_function("()=>proof.localSnapshots.length>0")
        setup(ctx,page)
        expect(log.filter(has_text="Type RestoreAutosave to recover the last local snapshot.").last).to_be_visible()
        occupied=page.get_by_role("button",name=re.compile(r"Default: 1 total"))
        expect(occupied).to_have_count(0)
        issue(page,"RestoreAutosave")
        expect(occupied).to_be_visible(timeout=20000)
        saved=save_visible(page)
        recovered=next(c for c in saved["curves"] if c["id"]==record["id"])
        assert recovered["points"]==named["points"],(recovered,named)
        assert not errors,errors
        ctx.close()
        print("PASS real Chromium: edited ordinary curve survives reload and restores from IndexedDB by command",flush=True)


    if "blocked" in cases:
        ctx=new_context()
        ctx.add_init_script("""const openIDB=IDBFactory.prototype.open; IDBFactory.prototype.open=function(name,...args){
           if(/autosave|recovery/i.test(name))throw new DOMException("Test denied local snapshot storage","SecurityError");
           return openIDB.call(this,name,...args);
        };""")
        page=setup(ctx)
        errors=[];page.on("pageerror", lambda err: errors.append(str(err)))
        issue(page,"Box Width=6m Depth=4m Height=5m")
        read_native(page,"()=>proof.calls.some(c=>c.request.command?.type==='box'&&c.reply.ok)",None)
        issue(page,"Line From=8m,0m,0m To=10m,0m,0m")
        read_native(page,"()=>proof.calls.some(c=>c.request.command?.type==='line'&&c.reply.ok)",None)
        assert not errors,errors
        ctx.close()
        print("PASS real Chromium: simulated IndexedDB SecurityError does not prevent exact modeling",flush=True)
