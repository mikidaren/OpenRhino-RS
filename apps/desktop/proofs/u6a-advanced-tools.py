"""Physical stepped and native-receipt proof for three reviewed U6a slots."""
import json
import os
import runpy
import sys
from pathlib import Path
from playwright.sync_api import sync_playwright, expect

HERE = Path(__file__).resolve().parent
OBSERVE = runpy.run_path(str(HERE / "exact-interactions.py"))["OBSERVE"]
WORLD = """xyz=>{
 for(const {canvas,camera,vp} of proof.frames.values()){
   if(!canvas.isConnected)continue;
   const r=canvas.getBoundingClientRect(),p=camera.position.clone().set(...xyz).project(camera);
   return [r.left+(vp.x+(p.x+1)*vp.w/2)*r.width/canvas.width,r.bottom-(vp.y+(p.y+1)*vp.h/2)*r.height/canvas.height];
 }
}"""

with sync_playwright() as pw:
    browser = pw.chromium.launch(executable_path=os.getenv("CHROMIUM_PATH"),
                                  args=["--use-angle=swiftshader", "--enable-unsafe-swiftshader"])
    page = browser.new_page(viewport={"width": 1650, "height": 940}, locale="en-US")
    page.add_init_script(OBSERVE)
    errors = []
    page.on("pageerror", lambda err: errors.append(str(err)))
    url = sys.argv[1]
    page.set_default_timeout(20000)
    field = page.locator(".command-bar__input")
    log = page.locator(".command-bar__log-text")

    def call(text):
        if field.evaluate("el=>el.readOnly"):
            field.focus()
            field.evaluate("""(el,t)=>{el.select();const d=new DataTransfer();d.setData('text/plain',t);
                el.dispatchEvent(new ClipboardEvent('paste',{clipboardData:d,bubbles:true,cancelable:true}));}""", text)
            expect(field).to_have_value(text)
        else:
            field.fill(text)
        field.press("Enter")

    def wait(js, arg=None):
        return page.wait_for_function(js, arg=arg).json_value()

    def mark():
        return page.evaluate("proof.calls.length")

    def open_slot(group,row,col):
        page.locator(f'[data-slot-id="{group}"] .rhino-left-palette__corner').click()
        action = page.locator(f'[data-flyout-group="{group}"] [data-row="{row}"][data-column="{col}"] .rhino-left-palette__action')
        expect(action).to_be_enabled()
        action.click()

    def undo(doc, revision, body):
        start = mark()
        page.keyboard.press("Control+z")
        ack=wait("""m=>proof.calls.slice(m).find(c=>c.request.command?.type==='undo')""",start)
        assert ack["reply"]["ok"] and ack["reply"]["revision"]==revision+1
        wait("""([d,v,b])=>proof.calls.some(c=>c.request.op==='read'&&c.reply.ok&&c.reply.documentId===d&&
             c.reply.revision===v&&!c.reply.result.views.some(x=>x.entityId===b))""",[doc,revision+1,body])

    def init():
        page.goto(url,wait_until="domcontentloaded")
        field.wait_for()
        wait("()=>[...proof.frames.values()].some(r=>r.canvas.isConnected)")

    def mouse(xyz, pick=True):
        xy=page.evaluate(WORLD,xyz)
        assert xy and page.evaluate("xy=>!!document.elementFromPoint(...xy)?.closest('.viewport3d canvas')",xy),xy
        page.mouse.move(*xy)
        if pick:
            page.mouse.click(*xy)

    def ghost(minimum):
        wait("""n=>[...proof.frames.keys()].some(s=>{let guides=0;s.traverseVisible(o=>{
            if(o.name?.startsWith('preview_guide_'))guides++;
        });return guides>=n;})""",minimum)

    for vertical in (False, True):
        init()
        start=mark()
        open_slot("surface-creation",2,3 if vertical else 2)
        expect(log.last).to_contain_text("Start of plane edge")
        mouse([0,0,0]); expect(log.last).to_contain_text("End of plane edge")
        mouse([3,0,0]); expect(log.last).to_contain_text("Height of vertical plane" if vertical else "Opposite side of plane")
        mouse([0,0,2] if vertical else [0,2,0],pick=False)
        ghost(4)
        assert not page.evaluate("m=>proof.calls.slice(m).some(c=>c.request.op==='planar_srf')",start)
        call("2m")
        op=wait("m=>proof.calls.slice(m).find(c=>c.request.op==='planar_srf')",start)
        data=op["request"]["profile"]
        profile=json.loads(data) if isinstance(data,str) else data
        assert op["reply"]["ok"] and len(profile["outer"])==4 and profile["holes"]==[]
        normal=profile["frame"]["normal"]
        assert abs(normal[2])<1e-8 if vertical else abs(normal[2])>1-1e-8
        doc,rev=op["reply"]["documentId"],op["reply"]["revision"]
        body=profile["bodyId"]
        page.locator(".viewport3d canvas").first.focus()
        undo(doc,rev,body)
        print("PASS physical pick/preview/typed height/exact planar sheet + one undo:",vertical,flush=True)

    init()
    start=mark()
    call("Rectangle Origin=0m,0m,0m Width=3m Height=2m")
    rect=wait("m=>proof.calls.slice(m).find(c=>c.request.command?.type==='rectangle')",start)
    doc=rect["reply"]["documentId"]
    source=rect["request"]["command"]["id"]
    assert rect["reply"]["ok"]
    call("ZoomExtents")
    open_slot("solid-creation",3,5)
    expect(log.last).to_contain_text("Select an exact curve and confirm with Enter")
    pos=page.evaluate(WORLD,[1.5,0,0])
    assert pos
    page.mouse.click(*pos)
    page.keyboard.press("Enter")
    expect(log.last).to_contain_text("Pick extrusion height or type a distance")
    mouse([0,0,1.5],pick=False)
    ghost(4)
    before=mark()
    call("2m")
    prepared=wait("m=>proof.calls.slice(m).find(c=>c.request.op==='prepare_surface_feature')",before)
    assert prepared["reply"]["ok"],prepared
    req=prepared["request"]["feature"]
    assert req["type"]=="extrude_curve" and req["profile"]==source and req["distance"]==2 and req["solid"] is True
    applied=wait("m=>proof.calls.slice(m).find(c=>c.request.command?.type==='import_brep')",before)
    assert applied["reply"]["ok"] and applied["reply"]["revision"]==rect["reply"]["revision"]+1
    archive=json.loads(applied["request"]["command"]["archive"])
    assert archive["schema"]=="tomo.brep/2" and len(archive["faces"])==6 and archive["shells"][0]["kind"]=="outer"
    page.locator(".viewport3d canvas").first.focus()
    undo(doc,applied["reply"]["revision"],archive["id"])
    assert not errors,errors
    print("PASS left Solid=Yes selects the actual curve then commits one capped exact body; undo restores only the source",flush=True)
