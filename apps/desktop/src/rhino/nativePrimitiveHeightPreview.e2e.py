"""Physical native Box height regression against a served desktop build.

CHROMIUM_PATH=/path/to/chrome python src/rhino/nativePrimitiveHeightPreview.e2e.py http://127.0.0.1:1420/
Set TOMO_BOX_EVIDENCE to retain Worker receipts and screenshots for each case.
"""
import argparse
import json
import os
import re
import runpy
import time
from pathlib import Path

from playwright.sync_api import expect, sync_playwright

DESKTOP = Path(__file__).resolve().parents[2]
Live = runpy.run_path(str(DESKTOP / "proofs/wave-m2-workbench.py"))["Live"]


# Delay a genuine preview reply, without modifying its bytes or geometry, so
# a true third click reaches the picker while a passive native read is pending.
QUICK_PREVIEW = r"""
let delayed = new WeakMap();
proof.quickPending = false;
proof.quickClickWhilePending = false;
proof.quickWriteWhilePending = false;
const sendWithObserver = Worker.prototype.postMessage;
Worker.prototype.postMessage = function(msg,...rest) {
  if (typeof msg?.input === 'string') {
    try {
      const r = JSON.parse(msg.input), c=r.command;
      if (proof.quickPending && (c?.type==='box'||c?.type==='box_mm')) proof.quickWriteWhilePending=true;
      if (r.op === 'read' && r.boxDraft) {
        delayed.set(this,msg.id);
        proof.quickPending=true;
      }
    } catch { /* Other Worker protocols. */ }
  }
  return sendWithObserver.call(this,msg,...rest);
};
const {get,set,enumerable,configurable}=Object.getOwnPropertyDescriptor(Worker.prototype,'onmessage');
Object.defineProperty(Worker.prototype,'onmessage',{get,enumerable,configurable,set(handler) {
  if(typeof handler!=='function')return set.call(this,handler);
  const worker=this;
  return set.call(this,function(event) {
    if(delayed.get(worker)!==event.data?.id)return handler.call(worker,event);
    setTimeout(()=>{
      delayed.delete(worker);proof.quickPending=false;
      handler.call(worker,event);
    },750);
  });
}});
document.addEventListener('pointerdown',e=>{
  if(proof.quickPending && e.target.closest?.('.viewport3d canvas'))proof.quickClickWhilePending=true;
},true);
"""


def check(browser, url, case, evidence):
    config=Live.__init__.__globals__
    observer=config["observer"]
    try:
        if case=="quick":
            config["observer"]+=QUICK_PREVIEW
        # Read-only Box drafts must never trigger the public authoring-lock banner.
        config["observer"]+=r"""
proof.previewLockFlashes=0;
new MutationObserver(records=>{
  for (const record of records) for (const added of record.addedNodes)
    if (added.nodeType===1 && (added.matches?.('[data-testid=exact-preview-lock-banner]') || added.querySelector?.('[data-testid=exact-preview-lock-banner]'))) proof.previewLockFlashes++;
}).observe(document,{childList:true,subtree:true});
"""
        app = Live(browser, url)
    finally:
        config["observer"]=observer
    axis = 1 if case == "front" else 2
    primitive = "Cylinder" if case == "cylinder" else "Box"
    proof = []

    def prompt(pattern):
        expect(app.p.locator(".command-bar__prompt-text")).to_contain_text(re.compile(pattern, re.I))

    def pointer(world, click=False):
        xy = app.xy(world)
        assert app.p.evaluate("p => !!document.elementFromPoint(...p)?.closest('.viewport3d canvas')", xy), xy
        (app.p.mouse.click if click else app.p.mouse.move)(*xy)

    def assert_no_write(mark):
        assert not app.p.evaluate("n=>proof.calls.slice(n).some(c=>c.reply.ok&&c.reply.revision>1)", mark)

    def no_ghost():
        app.wait("""()=>[...proof.frames].every(([s,{canvas}])=>!canvas.isConnected||
            !s.getObjectByName('exact-native-batch-preview')?.children.length)""")

    def native_hover(mark):
        return app.wait("""n=>proof.calls.slice(n).find(c=>c.request.op==='read'&&(c.request.boxDraft||c.request.previewLease)&&
            c.reply.ok&&c.reply.revision===1&&c.reply.result.views.length===1&&
            c.reply.result.views[0].display.kind==='body'&&proof.paintedRows(c.reply.result.views))""", mark)

    def placed_span(view):
        d = view["display"]
        f = d["placement"]
        component = "xyz"[axis]
        vals = [f["origin"][component] + sum(p[i]*f[key][component]
                for i,key in enumerate(("x_axis","y_axis","normal"))) for p in d["positions"]]
        return max(vals)-min(vals)

    try:
        app.issue("Line From=-6m,-4m,0m To=-2m,-4m,0m")
        app.committed(0, "line")
        before = app.read(1)
        app.p.locator("[data-osnap-mode=disable]").check()
        assert app.p.evaluate("()=>[...proof.frames.values()].some(v=>v.canvas.isConnected&&v.camera.isPerspectiveCamera)")
        if case == "front":
            app.issue("CPlaneWorldFront")
            expect(app.p.locator(".command-bar__log-text").filter(has_text=re.compile("World Front")).last).to_be_visible()
        a, b, h = ((-2,0,1),(1,0,3),((1,-1.25,3),(1,-2.45,3))) if case == "front" else (
            ((-2,0,0),(0,0,0),((-2,0,1.25),(-2,0,2.45))) if case == "cylinder" else
            ((-2,-1,0),(1,1,0),((1,1,1.25),(1,1,2.45))))
        mark = app.mark()
        app.cmd.focus()
        app.p.keyboard.type(primitive, delay=25)
        app.cmd.press("Space")
        prompt("first corner|center of (base|cylinder)")
        if case == "typed-mm":
            app.issue("0,0,1.001")
            prompt("other corner")
            app.issue("150mm 600mm")
            prompt("height")
            app.issue("3001mm")
            commit = app.committed(mark, "box_mm")["request"]["command"]
            assert commit["origin_mm"] == [0,0,1001] and commit["size_mm"] == [150,600,3001], commit
        else:
            pointer(a, True)
            prompt("other corner|radius")
            pointer(b, True)
            prompt("height")
            if case == "quick":
                pointer(h[-1])
                app.wait("()=>proof.quickPending")
                pointer(h[-1], True)
                assert app.p.evaluate("proof.quickClickWhilePending"), "No click observed during the native hover"

            else:
                for i, point in enumerate(h):
                    step_mark = app.mark()
                    start = time.perf_counter()
                    pointer(point)
                    receipt = native_hover(step_mark)
                    latency_ms=round((time.perf_counter()-start)*1000,2)
                    row = receipt["reply"]["result"]["views"][0]
                    span = placed_span(row)
                    assert abs(span-abs(point[axis])) < .035, (span,point,row)
                    lease=receipt["request"].get("previewLease")
                    edit=receipt["request"].get("boxDraft") or app.wait("""l=>proof.calls.find(c=>c.request.command?.type==='preview'&&
                        c.reply.result?.reply?.output?.lease?.session===l.session&&
                        c.reply.result.reply.output.lease.generation===l.generation)?.request.command.edit""",lease)
                    proof.append({"span":span,"entity":row["entityId"],"lease":lease,"edit":edit,"pointerToActualDrawMs":latency_ms})
                    assert_no_write(mark)
                    if evidence:
                        app.canvas.screenshot(path=str(evidence / f"height{i}.png"))
                assert proof[0]["span"] < proof[1]["span"], proof
                if case=="burst":
                    burst_mark=app.mark()
                    pointer(h[0])
                    start=time.perf_counter()
                    app.p.mouse.move(*app.xy(h[-1]),steps=32)
                    app.wait("""n=>proof.calls.slice(n).some(c=>c.request.boxDraft&&c.reply.ok&&
                        Math.abs(c.request.boxDraft.height-2.45)<.035&&proof.paintedRows(c.reply.result.views))""",burst_mark)
                    burst={"pointerSteps":32,"toFinalDrawMs":round((time.perf_counter()-start)*1000,2),
                           "passiveReads":app.p.evaluate("n=>proof.calls.slice(n).filter(c=>c.request.boxDraft).length",burst_mark)}
                    assert 0<burst["passiveReads"]<=33, burst
                if primitive=="Box":
                    assert all(p["lease"] is None for p in proof), proof
                    assert app.p.evaluate("n=>!proof.calls.slice(n).some(c=>c.request.command?.type==='preview'||c.request.command?.type==='cancel_preview')",mark)
                    assert app.p.evaluate("proof.previewLockFlashes")==0
                else:
                    assert proof[0]["lease"] != proof[1]["lease"], proof
                if case == "escape":
                    app.p.keyboard.press("Escape")
                    no_ghost()
                    assert_no_write(mark)
                    assert app.read(1)["views"] == before["views"]
                    return {"case":case,"heightDraws":proof,"escapeZeroWrite":True}
                pointer(h[-1], True)
            commit = app.committed(mark, primitive.lower())["request"]["command"]
            if case == "top":
                shown=proof[-1]["edit"]
                assert commit["id"] == proof[-1]["entity"] == shown["id"], commit
                assert commit["placement"] == shown["placement"] and commit["width"] == shown["width"] and commit["depth"] == shown["depth"], commit
                # Chromium ray arithmetic on pointermove versus pointerdown
                # can differ in the last bits; the display is also float32.
                assert abs(commit["height"]-shown["height"]) < 1e-10, (commit,shown)

        published = app.read(2)
        if primitive=="Box":
            assert app.p.evaluate("proof.previewLockFlashes")==0
        if case=="quick":
            assert app.p.evaluate("proof.quickWriteWhilePending"), "Final confirmation queued behind the delayed read"
            app.wait("()=>!proof.quickPending")
        no_ghost()
        assert published["undoDepth"] == before["undoDepth"]+1
        assert sum(v["display"]["kind"]=="body" and v["display"]["status"]=="ready" for v in published["views"])==1
        assert app.p.evaluate("""n => proof.calls.slice(n).filter(c=>c.request.op==='execute'&&
            c.reply.ok&&c.reply.revision===2).length===1""", mark)
        for key, command, rev, views in (("z","undo",3,before["views"]),("y","redo",4,published["views"])):
            history_mark=app.mark()
            app.canvas.focus()
            app.p.keyboard.press("Control+"+key)
            assert app.committed(history_mark,command)["reply"]["revision"] == rev
            assert app.read(rev)["views"] == views
        extra={"clickDuringPreview":True} if case=="quick" else {"burst":burst} if case=="burst" else {}
        if case=="top":
            with app.p.expect_download() as download:
                app.issue("Save File=box-height-cold.tomo3d.json")
            project=Path(download.value.path()).read_bytes()
            if evidence:
                (evidence/"published.tomo3d.json").write_bytes(project)
            cold=Live(browser,url)
            try:
                cold.p.locator('input[type=file][accept*=".3dm"]').set_input_files({
                    "name":"box-height-cold.tomo3d.json","mimeType":"application/json","buffer":project,
                })
                cold.wait("()=>proof.calls.some(c=>c.request.op==='stage_open'&&c.reply.ok)")
                assert cold.read(4)["views"] == published["views"]
                for key, command, rev, views in (("z","undo",5,before["views"]),("y","redo",6,published["views"])):
                    history_mark=cold.mark()
                    cold.canvas.focus()
                    cold.p.keyboard.press("Control+"+key)
                    assert cold.committed(history_mark,command)["reply"]["revision"] == rev
                    assert cold.read(rev)["views"] == views
                if evidence:
                    (evidence/"cold-worker.json").write_text(json.dumps(cold.p.evaluate("proof.calls"),indent=2))
            finally:
                cold.p.close()
            extra["independentColdUndoRedo"]=True
        return {"case":case,"heightDraws":proof,"singleCommit":commit,"undoRedo":True,
                "previewLockFlashes":app.p.evaluate("proof.previewLockFlashes"),**extra}
    finally:
        if evidence:
            (evidence / "worker.json").write_text(json.dumps(app.p.evaluate("proof.calls"),indent=2))
            (evidence / "errors.json").write_text(json.dumps(app.errors))
            (evidence / "dom.txt").write_text(app.p.locator("body").aria_snapshot(),encoding="utf-8")
        app.p.close()


def check_cold(browser,url):
    # Blank document: three physical clicks are permitted even while the kernel opens.
    app=Live(browser,url)
    try:
        start=time.perf_counter();mark=app.mark()
        app.issue("Box")
        expect(app.p.locator(".command-bar__prompt-text")).to_contain_text(re.compile("first corner",re.I))
        app.click((-2,-1,0));app.click((1,1,0));app.click((1,1,2.45))
        commit=app.committed(mark,"box")
        assert commit["reply"]["revision"]==1
        published=app.read(1)
        assert published["undoDepth"]==1 and len(published["views"])==1
        assert app.p.evaluate("n=>!proof.calls.slice(n).some(c=>c.request.command?.type==='preview'||c.request.command?.type==='cancel_preview')",mark)
        assert not app.p.locator('[data-testid="exact-preview-lock-banner"]').count()
        return {"case":"cold","initialCommandToPublishedMs":round((time.perf_counter()-start)*1000,2),"singleCommit":True}
    finally: app.p.close()


def main():
    cli=argparse.ArgumentParser(description=__doc__)
    cli.add_argument("url")
    cli.add_argument("cases",nargs="*")
    args=cli.parse_args()
    root=os.getenv("TOMO_BOX_EVIDENCE")
    cases=args.cases or ["top","escape","quick","typed-mm","front","burst","cold","cylinder"]
    with sync_playwright() as pw:
        browser=pw.chromium.launch(executable_path=os.environ["CHROMIUM_PATH"],
                                  args=["--use-angle=swiftshader","--enable-unsafe-swiftshader"])
        for case in cases:
            directory=Path(root)/case if root else None
            if directory:
                directory.mkdir(parents=True,exist_ok=True)
            print(json.dumps(check_cold(browser,args.url) if case=="cold" else check(browser,args.url,case,directory)),flush=True)
        browser.close()


if __name__=="__main__":
    main()
