"""Cold/abort/regression cases complementing the M2 native-vs-WASM and palette suite.
Set CHROMIUM_PATH and TOMO_M2_DIST. All inputs pass through the production app.
"""
import math
import os
import runpy
from pathlib import Path
from playwright.sync_api import expect,sync_playwright

here=Path(__file__).resolve().parent
m=runpy.run_path(str(here/"wave-m2-workbench.py"));Live=m["Live"]
VISIBLE="[...proof.frames].some(([s,f])=>f.canvas.isConnected&&!!s.getObjectByName('exact-native-batch-preview')?.visible)"
def vector(o):return tuple(o[k] for k in ("x","y","z"))
def undo(t,rev,before):
    start=t.mark();t.canvas.focus();t.p.keyboard.press("Control+z")
    assert t.committed(start,"undo")["reply"]["revision"]==rev+1
    restored=t.read(rev+1)
    assert restored["views"]==before["views"] and restored["undoDepth"]==before["undoDepth"]
    assert restored.get("documentGraph")==before.get("documentGraph")

def sphere(t):
    start=t.mark();t.slot("Sphere");expect(t.log).to_contain_text("Start of diameter")
    before=t.read(0);assert not before["views"]
    t.issue("-2m,0m,1m");expect(t.log).to_contain_text("End of diameter")
    t.p.mouse.move(*t.xy((3,2,0)));t.inspect_ghost(start,0,1)
    assert not t.p.evaluate("m=>proof.calls.slice(m).some(c=>c.request.command?.type==='sphere')",start)
    # Zero actual displacement must preserve the pending capture. The third coordinate is deliberate.
    t.issue("-2m,0m,1m");expect(t.log).to_contain_text("distinct")
    assert not t.p.evaluate("m=>proof.calls.slice(m).some(c=>c.request.command?.type==='sphere')",start)
    t.canvas.focus();t.p.keyboard.press("Escape");t.wait("()=>!("+VISIBLE+")")
    assert t.read(0)==before
    t.slot("Sphere");expect(t.log).to_contain_text("Start of diameter")
    t.issue("-2m,0m,1m");t.issue("4m,6m,4m")
    ev=t.committed(start,"sphere");cmd=ev["request"]["command"]
    assert ev["reply"]["revision"]==1 and vector(cmd["placement"]["origin"])==(1,3,2.5) and cmd["radius"]==4.5,cmd
    assert len(t.read(1)["views"])==1;undo(t,1,before)
    before=t.read(2);start=t.mark();t.issue("Sphere")
    t.click((-2,0,0));t.click((4,0,0))
    ev=t.committed(start,"sphere");cmd=ev["request"]["command"]
    assert ev["reply"]["revision"]==3 and math.dist(vector(cmd["placement"]["origin"]),(-2,0,0))<.22 and abs(cmd["radius"]-6)<.3,cmd
    undo(t,3,before)
    print("PASS cold Sphere slot, real native sphere preview, coincident/ESC rejection; nonplanar diameter gives exact midpoint/radius, ordinary center/radius preserved; one Undo each.",flush=True)

def split(t):
    def line(a,b):
        to=lambda p: ",".join(str(c)+"m" for c in p)
        start=t.mark();t.issue("Line From="+to(a)+" To="+to(b));ev=t.committed(start,"line");t.read(ev["reply"]["revision"]);return ev["request"]["command"]["id"]
    source=line((-8,0,0),(8,0,0));knife=line((0,-7,0),(0,7,0));parallel=line((-8,5,0),(8,5,0))
    before=t.read(3);t.issue("SelNone");t.slot("Split");start=t.mark();t.click((-5,0,0));t.enter();expect(t.log).to_contain_text("cutting objects")
    t.click((5,5,0));t.wait("m=>proof.calls.slice(m).some(c=>c.request.command?.type==='preview'&&!c.reply.ok)",start)
    assert not t.p.evaluate(VISIBLE);t.enter()
    v=t.wait("m=>proof.calls.slice(m).find(c=>c.request.command?.type==='replace_exact')",start)
    assert not v["reply"]["ok"] and v["reply"]["revision"]==3 and t.read(3)==before
    t.issue("SelNone");t.slot("Split");start=t.mark();t.click((-5,0,0));t.enter();expect(t.log).to_contain_text("cutting objects")
    t.click((0,-5,0));t.inspect_ghost(start,3,2)
    assert not t.p.evaluate("m=>proof.calls.slice(m).some(c=>c.request.command?.type==='replace_exact')",start)
    t.enter();q=t.committed(start,"replace_exact");edit=q["request"]["command"]["edit"]
    assert q["reply"]["revision"]==4 and edit["targets"]==[source] and edit["cutters"]==[knife]
    after=t.read(4);ids={v["entityId"] for v in after["views"]}
    assert len(ids)==4 and {knife,parallel}<=ids and source not in ids
    undo(t,4,before)
    print("PASS Split slot, native rejection without mutation for parallel cutter, two native staged result curves rendered before Enter, one Undo.",flush=True)

if __name__=="__main__":
    dist=Path(os.environ.get("TOMO_M2_DIST",str(here.parent/"dist")))
    with m["m"]["bridge"]["server"](dist) as url,sync_playwright() as pw:
        b=pw.chromium.launch(executable_path=os.environ["CHROMIUM_PATH"],args=["--use-angle=swiftshader","--enable-unsafe-swiftshader"])
        failures=[]
        for case in (sphere,split):
            t=Live(b,url)
            try:case(t);assert not t.errors,t.errors
            except Exception as e:print("FAIL",case.__name__,repr(e),flush=True);t.dump();failures.append(case.__name__)
            finally:t.p.close()
        b.close();assert not failures,failures
