"""Physical Chromium interactions against the native exact document graph."""
import os
import re
import runpy
import sys
from pathlib import Path
from urllib.parse import urlsplit

from playwright.sync_api import expect, sync_playwright

url = sys.argv[1]
assert urlsplit(url).hostname in {"localhost", "127.0.0.1", "::1"}
root = Path(__file__).resolve().parent
observe = runpy.run_path(str(root / "rhino-protected-picker.py"))["OBSERVE"]
extra = """
proof.space=()=>[...proof.frames.entries()].find(([,x])=>x.canvas.isConnected);
proof.xy=xyz=>{
  const [, {canvas,camera,vp}]=proof.space(),r=canvas.getBoundingClientRect();
  const p=camera.position.clone().set(...xyz).project(camera);
  return [r.left+(vp.x+(p.x+1)*vp.w/2)*r.width/canvas.width,r.bottom-(vp.y+(p.y+1)*vp.h/2)*r.height/canvas.height];
};
proof.selected=()=>{
  const [scene]=proof.space(),out={curve:0,body:0};
  scene.traverseVisible(o=>{
    const color=o.material?.color?.getHex();
    if(o.isLine&&color===0x11bde8)out.curve++;
    if(o.isMesh&&color===0xffd43b)out.body++;
  });
  return out;
};
"""
cases = set(sys.argv[2:]) or {"group", "properties"}

with sync_playwright() as pw:
    browser = pw.chromium.launch(executable_path=os.environ["CHROMIUM_PATH"], args=["--use-angle=swiftshader", "--enable-unsafe-swiftshader"])
    page = browser.new_page(viewport={"width":1600,"height":950}, locale="en-US")
    page.add_init_script(observe + extra)
    page.set_default_timeout(17000)
    errors = []
    page.on("pageerror", lambda e: errors.append(str(e)))
    cmd = page.locator(".command-bar__input")
    canvas = page.locator(".viewport3d canvas").first
    prompt = page.locator(".command-bar__prompt-text")

    def wait(js, arg=None): return page.wait_for_function(js, arg=arg).json_value()
    def mark(): return page.evaluate("proof.calls.length")
    def issue(text):
        cmd.fill(text)
        cmd.press("Enter")
    def xy(point): return page.evaluate("p=>proof.xy(p)", point)
    def click(point): page.mouse.click(*xy(point))
    def execute(start, cmd_type):
        return wait("([m,t])=>proof.calls.slice(m).find(c=>c.request.command?.type===t&&c.reply.ok)", [start,cmd_type])
    def edit(start, kind, first_type=None):
        return wait("""([m,k,t])=>proof.calls.slice(m).find(c=>c.request.command?.type==='document_edit'&&c.reply.ok
          &&c.request.command.edit.kind===k&&(!t||c.request.command.edit.edit[0]?.type===t))""", [start,kind,first_type])
    def graph(rev):
        return wait("""r=>proof.calls.findLast(c=>c.request.op==='read'&&c.reply.revision===r&&
          c.reply.result?.documentGraph?.status==='ready')?.reply.result.documentGraph""", rev)
    def selected(curve,body):
        wait("([c,b])=>{const s=proof.selected();return s.curve===c&&s.body===b;}",[curve,body])
    def setup():
        page.goto(url, wait_until="domcontentloaded");canvas.wait_for();wait("()=>!!proof.space()")
        start=mark();issue("Line From=-8m,-5m,0m To=-3m,-5m,0m")
        curve=execute(start,"line")["request"]["command"]["id"]
        start=mark();issue("Box Width=4m Depth=4m Height=4m")
        solid=execute(start,"box")["request"]["command"]["id"]
        disable=page.locator("[data-osnap-dock]").get_by_role("checkbox",name="Disable",exact=True)
        if disable.is_visible():disable.check()
        issue("SnapSize Size=1")
        grid=page.locator(".rhino-aid-toggle").filter(has_text=re.compile(r"^Grid Snap(?:\s|$)")).first
        if grid.get_attribute("aria-pressed")!="true":grid.click()
        return curve,solid
    def marquee():
        pts=[xy([x,y,z]) for x in (-9,4) for y in (-7,4) for z in (-4,5)]
        p=[min(a[i] for a in pts)-12 for i in (0,1)]
        q=[max(a[i] for a in pts)+12 for i in (0,1)]
        page.mouse.move(*p);page.mouse.down();page.mouse.move(*q,steps=8);page.mouse.up()
        selected(1,1)
    def keypress(key): canvas.focus();page.keyboard.press(key)
    def row_modes(g): return {x["entityId"]:x["mode"] for x in g["objects"]}
    def pick_protected(entity, graph_result):
        uid=next(x["id"] for x in graph_result["objects"] if x["entityId"]==entity)
        p=wait("id=>proof.protected()?.[id]?.xy",uid)
        page.mouse.click(*p)
        expect(prompt).to_contain_text("Selected: 1")
        page.keyboard.press("Enter")

    if "properties" in cases:
        curve,solid=setup()
        marquee();start=mark();issue("Lock")
        lock=edit(start,"properties","set_locked")
        locked=graph(lock["reply"]["revision"])
        assert row_modes(locked)=={curve:"locked",solid:"locked"}
        selected(0,0);click([-5,-5,0]);selected(0,0)
        start=mark();issue("UnlockSelected")
        expect(prompt).to_contain_text("UnlockSelected");pick_protected(curve,locked)
        assert row_modes(graph(edit(start,"properties","set_locked")["reply"]["revision"]))=={curve:"normal",solid:"locked"}
        start=mark();issue("UnlockAll")
        assert set(row_modes(graph(edit(start,"properties","set_locked")["reply"]["revision"])).values())=={"normal"}
        marquee();start=mark();issue("Hide")
        hidden=graph(edit(start,"properties","set_visibility")["reply"]["revision"])
        assert row_modes(hidden)=={curve:"hidden",solid:"hidden"}
        start=mark();issue("ShowSelected")
        expect(prompt).to_contain_text("ShowSelected");pick_protected(curve,hidden)
        assert row_modes(graph(edit(start,"properties","set_visibility")["reply"]["revision"]))=={curve:"normal",solid:"hidden"}
        start=mark();issue("Show")
        assert set(row_modes(graph(edit(start,"properties","set_visibility")["reply"]["revision"])).values())=={"normal"}
        marquee();start=mark();issue("ChangeLayer Layer=\"Layer 01\"")
        moved=graph(edit(start,"properties","change_layer")["reply"]["revision"])
        alternate=next(l["id"] for l in moved["layers"] if l["name"]=="Layer 01")
        assert set(o["layer"] for o in moved["objects"])=={alternate}
        start=mark();keypress("Control+z")
        undone=graph(execute(start,"undo")["reply"]["revision"])
        assert all(r["layer"]!=alternate for r in undone["objects"])
        panel=page.get_by_role("region",name="Layer Manager")
        if not panel.is_visible():page.locator(".right-rail [data-panel=Layers]").click()
        panel.get_by_role("button",name="Set current layer: Layer 01",exact=True).click()
        marquee();start=mark();issue("ChangeToCurrentLayer")
        moved_again=graph(edit(start,"properties","change_layer")["reply"]["revision"])
        assert all(o["layer"]==alternate for o in moved_again["objects"])
        start=mark();panel.get_by_role("button",name="Hide layer Layer 01",exact=True).click()
        hide_layer=graph(edit(start,"layer")["reply"]["revision"])
        assert not next(l["visible"] for l in hide_layer["layers"] if l["id"]==alternate)
        assert set(row_modes(hide_layer).values())=={"normal"}
        start=mark();keypress("Control+z")
        assert next(l["visible"] for l in graph(execute(start,"undo")["reply"]["revision"])["layers"] if l["id"]==alternate)
        print("PASS mixed Lock/UnlockSelected/UnlockAll, Hide/ShowSelected/Show, ChangeLayer, current layer, native layer visibility and undo",flush=True)

    if "group" in cases:
        curve,solid=setup()
        marquee();start=mark();issue("Group Name=Study")
        grouped=graph(edit(start,"group")["reply"]["revision"])
        assert len(grouped["groups"])==1 and grouped["groups"][0]["name"]=="Study"
        assert {r["id"] for r in grouped["objects"] if r["entityId"] in (curve,solid)}==set(grouped["groups"][0]["members"])
        click([-5,-5,0]);selected(1,1)
        # Both objects must be in the same physical operation axis movement.
        giz=wait("""()=>{const ball=proof.space()[0].getObjectByName('RhinoGumball');
          if(!ball?.visible||ball.position.x===0)return;
          let handle;ball.traverseVisible(o=>{if(o.userData?.rhinoHandle?.kind==='move'&&o.userData.rhinoHandle.axisIndex===0)handle=o;});
          if(!handle)return;
          const w=o=>proof.xy(o.getWorldPosition(o.position.clone()).toArray());
          return {origin:w(ball),tip:w(handle)};
        }""")
        c,h=giz["origin"],giz["tip"]
        v=[h[i]-c[i] for i in (0,1)]
        p=[c[i]+1.22*v[i] for i in (0,1)];q=[p[i]+1.65*v[i] for i in (0,1)]
        start=mark();page.mouse.move(*p);page.mouse.down();page.mouse.move(*q,steps=9);page.mouse.up()
        moved=execute(start,"transform_batch")
        assert {r["id"] for r in moved["request"]["command"]["targets"]}=={curve,solid}
        start=mark();keypress("Control+z");graph(execute(start,"undo")["reply"]["revision"])
        p=xy([-5,-5,0]);page.mouse.dblclick(*p);selected(1,0)
        keypress("Escape");click([-5,-5,0]);selected(1,1)
        start=mark();issue("Ungroup")
        assert graph(edit(start,"group")["reply"]["revision"])["groups"]==[]
        click([-5,-5,0]);selected(1,0)
        print("PASS mixed Group full click selection, shared Gumball, double-click entry/Esc, Ungroup",flush=True)
    assert not errors,errors
