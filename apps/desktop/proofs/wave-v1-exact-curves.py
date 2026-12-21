"""Production Chromium proof: physical Rhino curve picks and native Worker replies."""
import os
import runpy
import sys
from pathlib import Path
from urllib.parse import urlsplit
from playwright.sync_api import expect, sync_playwright

OBSERVE = runpy.run_path(str(Path(__file__).with_name("exact-interactions.py")))["OBSERVE"]
EXTRA = """
proof.xy = xyz => {
  for (const {canvas,camera,vp} of proof.frames.values()) {
    if (!canvas.isConnected) continue;
    const r=canvas.getBoundingClientRect(), p=camera.position.clone().set(...xyz).project(camera);
    return [r.left+(vp.x+(p.x+1)*vp.w/2)*r.width/canvas.width,
            r.bottom-(vp.y+(p.y+1)*vp.h/2)*r.height/canvas.height];
  }
};
proof.highlightedCurves = () => {
  for (const [scene,{canvas}] of proof.frames) {
    if (!canvas.isConnected) continue;
    let n=0;
    scene.traverseVisible(o=>{if(o.isLine&&o.material?.color?.getHex()===0x11bde8)n++;});
    return n;
  }
};
proof.candidateArc = () => {
  for (const [scene,{canvas}] of proof.frames) {
    if (!canvas.isConnected) continue;
    let n=0;
    scene.traverseVisible(o=>{
      if(o.isLine&&o.geometry?.attributes?.position?.count>3&&
         (o.name==='exact-corner-preview'||o.name?.startsWith('preview_')||o.parent?.name?.toLowerCase().includes('preview'))) n++;
    });
    if(n)return n;
  }
  return 0;
};
"""
url = sys.argv[1]
if urlsplit(url).hostname not in {"127.0.0.1", "localhost", "::1"}:
    raise SystemExit("Use a production loopback URL.")
cases = set(sys.argv[2:]) or {"delete", "fillet"}
with sync_playwright() as pw:
    browser = pw.chromium.launch(executable_path=os.environ["CHROMIUM_PATH"],
        args=["--use-angle=swiftshader", "--enable-unsafe-swiftshader"])
    page = browser.new_page(viewport={"width": 1600, "height": 940}, locale="en-US")
    page.add_init_script(OBSERVE + EXTRA)
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    field = page.locator(".command-bar__input")
    canvas = page.locator(".viewport3d canvas").first
    page.set_default_timeout(9000)

    def wait(js, arg=None):
        return page.wait_for_function(js, arg=arg).json_value()

    def mark():
        return page.evaluate("proof.calls.length")

    def init():
        page.goto(url, wait_until="domcontentloaded")
        canvas.wait_for()
        wait("()=>!!proof.xy([0,0,0])")
        disable = page.locator("[data-osnap-dock]").get_by_role("checkbox", name="Disable", exact=True)
        if disable.is_visible():
            disable.check()

    def run(command):
        if field.evaluate("el=>el.readOnly"):
            field.focus()
            field.evaluate("""(el,t)=>{el.select();const d=new DataTransfer();d.setData('text/plain',t);
              el.dispatchEvent(new ClipboardEvent('paste',{clipboardData:d,bubbles:true,cancelable:true}));}""", command)
            expect(field).to_have_value(command)
        else:
            field.fill(command)
        field.press("Enter")

    def model_ids(start, ids, present):
        wait("""([m,ids,yes])=>proof.calls.slice(m).findLast(c=>c.request.op==='read'&&!c.request.previewLease&&!c.request.entityId&&c.reply.ok&&
          ids.every(id=>c.reply.result.views.some(v=>v.entityId===id)===yes))""", [start, ids, present])

    def xy(p):
        pos=page.evaluate("p=>proof.xy(p)", p)
        assert pos and page.evaluate("p=>!!document.elementFromPoint(...p)?.closest('.viewport3d canvas')",pos), (p,pos)
        return pos

    def line(a,b):
        start=mark()
        points=lambda p: ",".join(f"{i}m" for i in p)
        run(f"Line From={points(a)} To={points(b)}")
        req=wait("m=>proof.calls.slice(m).find(c=>c.request.command?.type==='line')", start)
        assert req["reply"]["ok"], req
        identifier=req["request"]["command"]["id"]
        model_ids(start,[identifier],True)
        return identifier

    def physical_line(a,b):
        start=mark()
        run("Line")
        expect(page.locator(".command-bar__prompt-text").filter(has_text="Start of line:")).to_be_visible()
        page.mouse.click(*xy(a))
        expect(page.locator(".command-bar__prompt-text").filter(has_text="End of line:")).to_be_visible()
        page.mouse.click(*xy(b))
        req=wait("m=>proof.calls.slice(m).find(c=>c.request.command?.type==='line')", start)
        assert req["reply"]["ok"], req
        identifier=req["request"]["command"]["id"]
        model_ids(start,[identifier],True)
        return identifier

    if "delete" in cases:
        init()
        first=physical_line([-3,-1,0],[3,-1,0])
        second=physical_line([-3,1,0],[3,1,0])
        # Preserve the current camera while computing physical inputs.
        corners=[xy(p) for p in ([-3,-1,0],[3,-1,0],[-3,1,0],[3,1,0])]
        lower=[min(p[0] for p in corners)-14,min(p[1] for p in corners)-14]
        upper=[max(p[0] for p in corners)+14,max(p[1] for p in corners)+14]
        page.mouse.move(*lower)
        page.mouse.down()
        page.mouse.move(*upper,steps=9)
        page.mouse.up()
        wait("()=>proof.highlightedCurves()===2")
        start=mark()
        page.keyboard.press("Delete")
        model_ids(start,[first,second],False)
        page.mouse.click(*xy([0,-1,0]))
        wait("()=>proof.highlightedCurves()===0")
        start=mark()
        page.keyboard.press("Control+z")
        model_ids(start,[first,second],True)
        page.mouse.click(*xy([0,-1,0]))
        wait("()=>proof.highlightedCurves()===1")
        field.focus()
        expect(field).to_be_focused()
        expect(field).to_have_value("")
        if not field.evaluate("el=>el.readOnly"):
            field.fill("abc")
            field.evaluate("el=>el.setSelectionRange(0,2)")
            text_edit=mark()
            field.press("Backspace")
            expect(field).to_have_value("c")
            assert not page.evaluate("m=>proof.calls.slice(m).some(c=>c.request.command?.type==='remove')",text_edit)
            field.fill("")
        start=mark()
        field.press("Delete")
        model_ids(start,[first],False)
        model_ids(start,[second],True)
        page.mouse.click(*xy([0,1,0]))
        wait("()=>proof.highlightedCurves()===1")
        field.focus()
        start=mark()
        field.press("Backspace")
        model_ids(start,[second],False)
        print("PASS physical mouse Line drawing, marquee Delete, unpickable result, one Ctrl+Z, empty focused command Delete and Backspace",flush=True)

    if "fillet" in cases:
        for label,a,b in [
            ("intersecting", ([-5,0,0],[2,0,0]), ([0,-2,0],[0,5,0])),
            ("shared end", ([-5,0,0],[0,0,0]), ([0,0,0],[0,5,0])),
            ("extended supports", ([-5,0,0],[-2,0,0]), ([0,2,0],[0,5,0])),
        ]:
            init()
            first,second=line(*a),line(*b)
            # Preserve the current camera while computing physical inputs.
            button=page.locator('[data-slot-id="curve-tools"]').get_by_role("button",name="Curve Tools",exact=True)
            expect(button).to_be_enabled()
            button.click()
            run("Radius=1m")
            page.mouse.click(*xy([-3,0,0]))
            start=mark()
            target=xy([0,3,0])
            page.mouse.move(*target)
            wait("()=>proof.candidateArc()>0")
            assert not page.evaluate("""m=>proof.calls.slice(m).some(c=>c.reply.ok&&
                ['curve_edit','commit_preview'].includes(c.request.command?.type))""", start)
            committed=mark()
            page.mouse.click(*target)
            edit=wait("m=>proof.calls.slice(m).find(c=>c.request.command?.type==='curve_edit'&&c.reply.ok)",committed)
            assert edit["reply"]["revision"]==edit["request"]["expectedRevision"]+1,edit
            read=wait("""([m,a,b])=>proof.calls.slice(m).find(c=>c.request.op==='read'&&!c.request.previewLease&&!c.request.entityId&&c.reply.ok&&
                c.reply.result.views.some(v=>v.entityId!==a&&v.entityId!==b&&v.display.representation==='conic_polyline'))""",
                [committed,first,second])
            connector=next(v["entityId"] for v in read["reply"]["result"]["views"] if v["entityId"] not in {first,second})
            start=mark()
            page.keyboard.press("Control+z")
            model_ids(start,[connector],False)
            model_ids(start,[first,second],True)
            print(f"PASS {label}: Rhino Fillet hover, second click commits native arc, one Ctrl+Z",flush=True)
    assert not errors, errors
