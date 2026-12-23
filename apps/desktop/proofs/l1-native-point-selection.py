"""Physical Rhino selection in Chromium; observe real WASM replies and rendered point IDs (never inject geometry)."""
import json
import os
import runpy
import sys
from pathlib import Path
from urllib.parse import urlsplit
from playwright.sync_api import expect, sync_playwright

url=sys.argv[1]
out=Path(sys.argv[2]) if len(sys.argv)>2 else None
if out:out.mkdir(parents=True,exist_ok=True)
assert urlsplit(url).hostname in {"localhost","127.0.0.1","::1"}
observe=runpy.run_path(str(Path(__file__).with_name("exact-interactions.py")))["OBSERVE"]
probe="""
proof.projectPoint=xyz=>{
  for(const [,{canvas,camera,vp}] of proof.frames){if(!canvas.isConnected) continue;
    const p=camera.position.clone().set(...xyz).project(camera),r=canvas.getBoundingClientRect();
    return [r.left+(vp.x+(p.x+1)*vp.w/2)*r.width/canvas.width,r.bottom-(vp.y+(p.y+1)*vp.h/2)*r.height/canvas.height];}
};
proof.pointIds=()=>{
  const ids=[];
  for(const [scene,{canvas}] of proof.frames){if(!canvas.isConnected) continue;
    scene.traverseVisible(o=>{if(o.isPoints&&o.name.startsWith("Exact point ")&&o.material.color.getHex()===0x11bde8)
      ids.push(o.name.slice("Exact point ".length));});break;}
  return ids.sort();
};
"""
with sync_playwright() as pw:
    browser=pw.chromium.launch(executable_path=os.environ.get("CHROMIUM_PATH","/usr/bin/chromium"),
                               args=["--use-angle=swiftshader","--enable-unsafe-swiftshader"])
    page=browser.new_page(viewport={"width":1600,"height":950},locale="en-US");page.set_default_timeout(17000)
    errors=[]
    page.on("pageerror",lambda e:errors.append(str(e)))
    page.add_init_script(observe+probe);page.goto(url,wait_until="domcontentloaded")
    canvas=page.locator(".viewport3d canvas").first;canvas.wait_for()
    def wait(js,arg=None):return page.wait_for_function(js,arg=arg).json_value()
    def mark():return page.evaluate("proof.calls.length")
    def receipt(start,test):
        return wait("m=>proof.calls.slice(m).find(c=>c.reply.ok&&("+test+"))",start)
    def model(rev):return wait("r=>proof.committedRead(r)",rev)
    def xy(point):return wait("p=>proof.projectPoint(p)",point)
    def click(point,modifier=None):
        if modifier:page.keyboard.down(modifier)
        page.mouse.click(*xy(point))
        if modifier:page.keyboard.up(modifier)
    def selected(expected):
        want=sorted(expected)
        try:wait("ids=>JSON.stringify(proof.pointIds())===JSON.stringify(ids)",want)
        except Exception:
            print("expected/observed point IDs:",want,page.evaluate("proof.pointIds()"),flush=True)
            raise
    def issue(command):
        bar=page.locator(".command-bar__input");bar.fill(command);bar.press("Enter")
    page.locator('[data-slot-id="points-edit"] .rhino-left-palette__corner').click()
    tool=page.locator('[data-flyout-group="points-edit"] [data-exact-command="Points"] button.rhino-left-palette__action')
    expect(tool).to_be_enabled();tool.click()
    expect(page.locator(".command-bar__log-text").last).to_contain_text("Place point")
    start=mark()
    for xyz in [[-5,-3,0],[4,0,0],[2,4,0]]:click(xyz)
    canvas.focus();page.keyboard.press("Enter")
    born=receipt(start,"c.request.command?.type==='point_batch'")
    view=model(born["reply"]["revision"])
    points={v["entityId"]:[v["display"]["point"][k] for k in "xyz"] for v in view["views"] if v["display"]["kind"]=="point"}
    assert len(points)==3
    locked,q,r=sorted(points,key=lambda id:points[id][0])
    click(points[locked]);selected([locked]);start=mark();issue("Lock")
    ack=receipt(start,"c.request.command?.edit?.kind==='properties'&&c.request.command.edit.edit[0]?.type==='set_locked'")
    rev=ack["reply"]["revision"];current=model(rev);graph=current["documentGraph"]
    assert [(v["entityId"],v["mode"]) for v in graph["objects"]]==[(locked,"locked")]
    # This test is about object selection, not Gumball handle ownership;
    # disable handles through the production status bar so a handle cannot mask a point.
    toggle=page.get_by_role("button",name="Gumball",exact=True)
    if toggle.count() and toggle.first.get_attribute("aria-pressed")=="true":toggle.first.click()
    selected([]);start=mark()
    click(points[q]);selected([q])
    click(points[r],"Shift");selected([q,r])
    if out:page.screenshot(path=str(out/"shift-add-two.png"))
    click(points[q],"Control");selected([r])
    for key in ["Control","Shift"]:
        click(points[locked],key);selected([r])
    screens=[xy(p) for p in points.values()]
    a=[min(p[i] for p in screens)-18 for i in (0,1)]
    b=[max(p[i] for p in screens)+18 for i in (0,1)]
    page.mouse.move(*a);page.mouse.down();page.mouse.move(*b,steps=12);page.mouse.up()
    selected([q,r])
    if out:page.screenshot(path=str(out/"locked-excluded-marquee.png"))
    assert page.evaluate("m=>proof.calls.slice(m).filter(c=>c.request.op==='execute').length",start)==0
    # Press the locked target, undo the lock while held, then release on the now editable point.
    # If release is replayed against the new read, it can select that point.
    click(points[q]);selected([q]);canvas.focus();start=mark()
    page.mouse.move(*xy(points[locked]));page.mouse.down();page.keyboard.press("Control+z")
    undo=receipt(start,"c.request.command?.type==='undo'");restored=model(undo["reply"]["revision"])
    assert restored["undoDepth"]==current["undoDepth"]-1 and restored["redoDepth"]==current["redoDepth"]+1
    assert next(v["mode"] for v in restored["documentGraph"]["objects"] if v["entityId"]==locked)=="normal"
    selected([]);page.mouse.up()
    page.evaluate("()=>new Promise(ok=>requestAnimationFrame(()=>requestAnimationFrame(ok)))")
    assert page.evaluate("proof.pointIds()")==[]
    assert page.evaluate("m=>proof.calls.slice(m).filter(c=>c.request.op==='execute').length",start)==1
    print(json.dumps({"undoRevision":undo["reply"]["revision"],"staleReleaseSelection":[],
                      "chromium":browser.version,"document":ack["reply"]["documentId"],"revision":rev,
                      "undoDepth":current["undoDepth"],"locked":locked,"marquee":sorted([q,r]),
                      "input":"physical click, Shift add, Ctrl subtract, locked miss preserved, window excludes locked",
                      "selectionOnlyExecutes":0},ensure_ascii=False))
    if out:
        page.screenshot(path=str(out/"undo-old-press-refused.png"))
        (out/"wasm-receipts.json").write_text(json.dumps({"create":born,"lock":ack,"undo":undo,"points":points},ensure_ascii=False))
    assert not errors,errors
    browser.close()
