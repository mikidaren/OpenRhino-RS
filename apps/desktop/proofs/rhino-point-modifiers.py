"""Run actual Rhino viewport Alt/Tab and exact Line receipts on a production build."""
import argparse
import os
import re
import runpy
from pathlib import Path
from urllib.parse import urlsplit
from playwright.sync_api import expect, sync_playwright

parser=argparse.ArgumentParser(description=__doc__)
parser.add_argument("url")
args=parser.parse_args()
if urlsplit(args.url).hostname not in {"127.0.0.1","localhost","::1"}:
    parser.error("Use a loopback URL.")
observe=runpy.run_path(str(Path(__file__).with_name("exact-interactions.py")))["OBSERVE"]
observe+="""
proof.directionGuide=()=>{
  for(const scene of proof.frames.keys()){
    const object=scene.getObjectByName("pick_point_rhino_direction");
    if(!object)continue;
    const position=object.geometry.attributes.position;
    return Array.from({length:position.count},(_,i)=>[position.getX(i),position.getY(i),position.getZ(i)]);
  }
};
"""
with sync_playwright() as pw:
    browser=pw.chromium.launch(executable_path=os.getenv("CHROMIUM_PATH"),
      args=["--use-angle=swiftshader","--enable-unsafe-swiftshader"])
    ctx=browser.new_context(viewport={"width":1400,"height":900},locale="en-US")
    ctx.add_init_script(observe)
    page=ctx.new_page()
    page.goto(args.url)
    command=page.locator(".command-bar__input")
    expect(page.locator(".viewport3d canvas").first).to_be_visible(timeout=30000)
    def issue(text):
        if command.evaluate("el=>el.readOnly"):
            command.focus()
            command.evaluate("""(el,text)=>{
              el.select();const payload=new DataTransfer();payload.setData('text/plain',text);
              el.dispatchEvent(new ClipboardEvent('paste',{clipboardData:payload,bubbles:true,cancelable:true}));
            }""",text)
        else:command.fill(text)
        command.press("Enter")
    def line(count):
        return page.wait_for_function("""n=>{
          const rows=proof.calls.filter(c=>c.request.command?.type==='line'&&c.reply.ok);
          return rows.length===n&&rows.at(-1);
        }""",arg=count,timeout=15000).json_value()
    def distance(v, xyz):
        return sum((v[k]-x)**2 for k,x in zip("xyz",xyz))**.5
    issue("Box Width=12m Depth=9m Height=6m")
    state=page.wait_for_function("proof.geom()").json_value()
    corner=[v+1 for v in state["corner"]]
    x0,y0,x1,y1=state["canvas"]
    def xy(u,v):return [x0+u*(x1-x0),y0+v*(y1-y0)]
    prompt=page.locator(".command-bar__prompt-text").first
    end_marker=page.locator(".viewport3d [aria-hidden] span").filter(has_text=re.compile(r"^(End|端点)$"))
    issue("Line")
    expect(prompt).to_contain_text("Start of line")
    page.mouse.move(*corner)
    expect(end_marker.first).to_be_visible()
    # Focus the canvas with the first click, then hold Alt beside the same
    # Box endpoint. The native endpoint must not reuse the previous End.
    page.mouse.click(*xy(.35,.63))
    expect(prompt).to_contain_text("End of line")
    page.mouse.move(*corner)
    expect(end_marker.first).to_be_visible()
    page.keyboard.down("Alt")
    expect(end_marker).to_have_count(0)
    page.keyboard.up("Alt")
    expect(end_marker.first).to_be_visible()
    page.keyboard.down("Alt")
    expect(end_marker).to_have_count(0)
    page.mouse.click(*corner)
    r=line(1)
    page.keyboard.up("Alt")
    assert distance(r["request"]["command"]["end"],state["cornerWorld"])>.01,r
    expect(prompt).not_to_be_visible()

    # Remove the Alt-drawn endpoint before retesting the same Box corner.
    # Otherwise the next Line can legally snap to the new endpoint instead.
    page.keyboard.press("Control+z")
    page.wait_for_function("""([id,rev])=>proof.calls.some(c=>c.request.op==='read'&&c.reply.ok&&
      c.reply.revision===rev+1&&c.reply.result?.views&&!c.reply.result.views.some(v=>v.entityId===id))""",
      arg=[r["request"]["command"]["id"],r["reply"]["revision"]])

    # Without touching the persistent checkbox, KeyUp restores the same end.
    issue("Line")
    expect(prompt).to_contain_text("Start of line")
    page.mouse.move(*corner)
    expect(end_marker.first).to_be_visible()
    page.mouse.click(*corner)
    page.mouse.click(*xy(.31,.48))
    restored=line(2)
    assert distance(restored["request"]["command"]["start"],state["cornerWorld"])<1e-7,restored
    print("PASS stationary Alt release and restored native Box endpoint",flush=True)
    expect(prompt).not_to_be_visible()

    # Use a deliberately oblique direction, then move off that direction.
    issue("Line")
    expect(prompt).to_contain_text("Start of line")
    page.mouse.click(*xy(.32,.65))
    expect(prompt).to_contain_text("End of line")
    page.mouse.move(*xy(.43,.52))
    page.keyboard.press("Tab")
    guide=page.wait_for_function("proof.directionGuide()",timeout=8000).json_value()
    a,b=guide
    dir0=[y-x for x,y in zip(a,b)]
    assert abs(dir0[0])>.01 and abs(dir0[1])>.01,guide
    page.mouse.move(*xy(.46,.57))
    changed=page.wait_for_function("""b=>{const g=proof.directionGuide();return g&&g[1].some((x,i)=>Math.abs(x-b[i])>.1)&&g;}""",arg=b).json_value()
    page.mouse.click(*xy(.46,.57))
    r=line(3)
    cmd=r["request"]["command"]
    assert distance(cmd["start"],a)<1e-5 and distance(cmd["end"],changed[1])<1e-4,(cmd,a,changed)
    assert r["reply"]["revision"]==r["request"]["expectedRevision"]+1
    page.wait_for_function("!proof.directionGuide()")
    print("PASS real Alt suspension/restoration, Tab oblique forward guide and exact native Line coordinates.")
    browser.close()
