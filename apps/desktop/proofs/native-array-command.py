"""Physical native ArrayLinear with real Worker receipts, optionally with a mixed point target."""
import os
import runpy
import sys
from pathlib import Path
from urllib.parse import urlsplit
from playwright.sync_api import expect, sync_playwright

url=sys.argv[1]
assert urlsplit(url).hostname in ("localhost", "127.0.0.1", "::1")
mixed="--point" in sys.argv[2:]
observe=runpy.run_path(str(Path(__file__).with_name("exact-interactions.py")))["OBSERVE"]
extra="""
proof.activeFrame=()=>[...proof.frames.entries()].find(([,v])=>v.canvas.isConnected);
proof.project=(xyz)=>{
  const [, {canvas,camera,vp}]=proof.activeFrame();
  const r=canvas.getBoundingClientRect(),p=camera.position.clone().set(...xyz).project(camera);
  return [r.left+(vp.x+(p.x+1)*vp.w/2)*r.width/canvas.width,r.bottom-(vp.y+(p.y+1)*vp.h/2)*r.height/canvas.height];
};
"""
with sync_playwright() as pw:
    browser=pw.chromium.launch(executable_path=os.environ["CHROMIUM_PATH"],
        args=["--use-gl=angle","--use-angle=swiftshader","--enable-unsafe-swiftshader"])
    page=browser.new_page(viewport={"width":1600,"height":950},locale="en-US")
    page.set_default_timeout(20000)
    page.add_init_script(observe+extra)
    page.goto(url,wait_until="domcontentloaded")
    canvas=page.locator(".viewport3d canvas").first
    field=page.locator(".command-bar__input")
    canvas.wait_for()
    def wait(fn,p=None):
        return page.wait_for_function(fn,arg=p).json_value()
    wait("()=>!!proof.activeFrame()")
    def issue(text):
        if field.evaluate("el=>el.readOnly"):
            field.focus();field.evaluate("""(el,t)=>{el.select();const d=new DataTransfer();d.setData('text/plain',t);
                el.dispatchEvent(new ClipboardEvent('paste',{clipboardData:d,bubbles:true,cancelable:true}));}""",text)
            expect(field).to_have_value(text)
        else:
            field.fill(text)
        field.press("Enter")
    def click(point):
        page.mouse.click(*page.evaluate("p=>proof.project(p)",point))
    def mark():
        return page.evaluate("proof.calls.length")
    def event(start,name):
        return wait("([m,n])=>proof.calls.slice(m).find(c=>c.request.command?.type===n&&c.reply.ok)",[start,name])
    source_call=mark()
    issue("Line From=-8m,-5m,0m To=-3m,-5m,0m")
    source=event(source_call,"line")
    rev=source["reply"]["revision"]
    line_id=source["request"]["command"]["id"]
    # Do not place the added point under the selected line's Gumball.
    point_xyz=[1,5,0]
    read=wait("""r=>proof.calls.find(c=>c.request.op==='read'&&!c.request.previewLease&&c.reply.ok&&
        c.reply.revision===r&&c.reply.result.views.length>0)""",rev)
    assert read
    disable=page.locator("[data-osnap-dock]").get_by_role("checkbox",name="Disable",exact=True)
    if disable.is_visible():
        disable.check()
    if mixed:
        start=mark()
        issue("Point");click(point_xyz);canvas.press("Enter")
        point=event(start,"point")
        rev=point["reply"]["revision"]
        assert rev==2,point
        source_point=point["request"]["command"]["point"]
        point_xyz=[source_point[axis] for axis in "xyz"]
        point_id=point["request"]["command"]["id"]
        before=wait("r=>proof.committedRead(r)",rev)
        assert {v["entityId"] for v in before["views"]}=={line_id,point_id}
    def draft(revision):
        click([-5,-5,0])
        if mixed:
            page.keyboard.down("Shift")
            click(point_xyz)
            page.keyboard.up("Shift")
        start=mark()
        issue("ArrayLinear")
        issue("3")
        click([0,0,0])
        click([0,8,0])
        native=event(start,"preview")
        assert native["request"]["command"]["edit"]["type"]=="array_batch",native
        result=wait("""m=>proof.calls.slice(m).find(c=>c.request.op==='read'&&Array.isArray(c.request.entityIds)&&
            c.request.previewLease&&c.reply.ok)""",start)
        ids=result["request"]["entityIds"]
        assert result["reply"]["revision"]==revision
        assert ids==[o["entity_id"] for o in native["request"]["command"]["edit"]["outputs"]]
        expected_kinds=["curve","point","curve","point"] if mixed else ["curve","curve"]
        assert len(ids)==len(expected_kinds),native["request"]["command"]["edit"]["targets"]
        rows=result["reply"]["result"]["views"]
        assert [v["entityId"] for v in rows]==ids
        assert [v["display"]["kind"] for v in rows]==expected_kinds
        assert all(v["display"]["status"]=="ready" for v in rows)
        if mixed:
            assert [t["id"] for t in native["request"]["command"]["edit"]["targets"]]==[line_id,point_id]
            step=native["request"]["command"]["edit"]["pattern"]["world_step"]
            for i,row in enumerate(rows[1::2],1):
                assert row["display"]["point"]=={axis:source_point[axis]+i*step[axis] for axis in "xyz"}
        assert not page.evaluate("m=>proof.calls.slice(m).some(c=>['array_batch','commit_preview'].includes(c.request.command?.type))",start)
        return start,ids
    start,ids=draft(rev)
    page.keyboard.press("Enter")
    committed=event(start,"commit_preview")
    assert committed["reply"]["revision"]==rev+1
    assert sorted(committed["reply"]["result"]["reply"]["output"]["change"]["upserted"])==sorted(ids)
    undone_at=mark();canvas.focus();page.keyboard.press("Control+z")
    undone=event(undone_at,"undo")
    assert sorted(undone["reply"]["result"]["reply"]["output"]["change"]["removed"])==sorted(ids)
    draft_start,_=draft(undone["reply"]["revision"])
    page.keyboard.press("Escape")
    cancelled=event(draft_start,"cancel_preview")
    assert cancelled["reply"]["revision"]==undone["reply"]["revision"]
    assert not page.evaluate("m=>proof.calls.slice(m).some(c=>['array_batch','commit_preview'].includes(c.request.command?.type))",draft_start)
    print("PASS ArrayLinear "+("point + curve" if mixed else "curve")+": two physical picks, targeted exact preview, Enter commits once, Ctrl+Z undoes, Esc cancels")
    browser.close()
