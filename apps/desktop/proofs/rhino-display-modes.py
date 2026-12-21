#!/usr/bin/env python3
"""Physical five-mode shortcut and selection proof on a loopback production build."""
import argparse
import io
import os
import runpy
from pathlib import Path
from urllib.parse import urlsplit
from PIL import Image, ImageChops
from playwright.sync_api import expect, sync_playwright

observe = runpy.run_path(str(Path(__file__).with_name("exact-interactions.py")))["OBSERVE"]
sample = r"""
proof.modeSample = () => {
  if(!proof.geom())return null;
  const box=proof.box, edge=box.parent.children.find(c=>c.isLineSegments);
  if(!edge)return null;
  const fill=box.material, wire=edge.material;
  return {geometry:box.geometry.uuid, edgeGeometry:edge.geometry.uuid,
    fill:fill.colorWrite, wire:wire.colorWrite, opacity:fill.opacity, depth:wire.depthTest,
    color:fill.color.getHex()};
};
"""
p = argparse.ArgumentParser(description=__doc__)
p.add_argument("url")
p.add_argument("--out", required=True, type=Path)
args = p.parse_args()
if urlsplit(args.url).hostname not in {"localhost", "127.0.0.1", "::1"}:
    p.error("Use a production loopback URL.")
args.out.mkdir(parents=True, exist_ok=True)
modes=(("W","Wireframe",[False,True,1,True]),("S","Shaded",[True,True,1,True]),
       ("R","Rendered",[True,False,1,True]),("G","Ghosted",[True,True,.47,True]),
       ("X","XRay",[True,True,.19,False]))
with sync_playwright() as pw:
    browser=pw.chromium.launch(executable_path=os.getenv("CHROMIUM_PATH"),
        args=["--use-angle=swiftshader","--enable-unsafe-swiftshader"])
    page=browser.new_page(viewport={"width":1560,"height":980},locale="en-US")
    page.add_init_script(observe+sample)
    errors=[]
    page.on("pageerror",lambda e:errors.append(str(e)))
    page.goto(args.url,wait_until="domcontentloaded")
    cmd=page.locator(".command-bar__input")
    canvas=page.locator(".viewport3d canvas").first
    expect(canvas).to_be_visible(timeout=30000)
    def run(value):
        if cmd.evaluate("el=>el.readOnly"):
            cmd.focus()
            cmd.evaluate("""(el,value)=>{el.select();const d=new DataTransfer();d.setData('text/plain',value);
              el.dispatchEvent(new ClipboardEvent('paste',{clipboardData:d,bubbles:true,cancelable:true}));}""",value)
            expect(cmd).to_have_value(value)
        else: cmd.fill(value)
        cmd.press("Enter")
    run("Box Width=6m Depth=4m Height=3m")
    page.wait_for_function("""()=>proof.calls.some(c=>c.request.command?.type==='box'&&c.reply.ok)&&proof.modeSample()""")
    run("4View")
    run("ZoomExtents")
    page.wait_for_function("""()=>{const r=proof.geom();return r&&r.canvas[2]-r.canvas[0]>
      [...proof.frames.values()].find(x=>x.canvas.isConnected)?.vp.w/(window.devicePixelRatio||1)*1.4;}""")
    canvas.click(position={"x": 18, "y": 45})
    expect(canvas).to_be_focused()
    mark=page.evaluate("proof.calls.filter(c=>c.request.op==='execute').length")
    baseline=page.evaluate("proof.modeSample()")
    images=[]
    for key,name,want in modes:
        page.keyboard.press("Control+Alt+"+key)
        observed=page.wait_for_function("""want=>{
          const s=proof.modeSample(); if(!s)return;
          return [s.fill,s.wire,s.opacity,s.depth].every((value,i)=>value===want[i])&&s;
        }""",arg=want).json_value()
        assert [observed["geometry"],observed["edgeGeometry"]]==[baseline["geometry"],baseline["edgeGeometry"]],observed
        page.wait_for_timeout(160)
        images.append(Image.open(io.BytesIO(canvas.screenshot(path=str(args.out/(name+".png"))))).convert("RGB"))
        print("PASS",name,observed,flush=True)
    # Every mode is rendered differently, not merely a DOM label or material enum.
    width,height=images[0].size
    for x in (0,width//2):
        for y in (0,height//2):
            bounds=(x+12,y+25,min(width,x+width//2)-12,min(height,y+height//2)-12)
            for i,first in enumerate(images):
                for j,second in enumerate(images[i+1:],start=i+1):
                    assert ImageChops.difference(first.crop(bounds),second.crop(bounds)).getbbox() is not None,(modes[i][1],modes[j][1],bounds)
    assert page.evaluate("proof.calls.filter(c=>c.request.op==='execute').length")==mark
    point=page.evaluate("proof.geom().hit")
    assert isinstance(point,list),point
    page.mouse.click(*point)
    page.wait_for_function("()=>proof.modeSample()?.color===0xffd43b")
    assert not errors,errors
    browser.close()
