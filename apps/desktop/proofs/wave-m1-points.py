"""Physical point placement, marquee and Gumball with actual production WASM receipts."""
import os, runpy, sys
from pathlib import Path
from urllib.parse import urlsplit
from playwright.sync_api import expect, sync_playwright

url=sys.argv[1]
assert urlsplit(url).hostname in {"localhost","127.0.0.1","::1"}
observe=runpy.run_path(str(Path(__file__).with_name("exact-interactions.py")))["OBSERVE"]
probe="""
proof.space=()=>[...proof.frames.entries()].find(([,x])=>x.canvas.isConnected);
proof.xy=([x,y,z])=>{
  const [, {canvas,camera,vp}]=proof.space(),r=canvas.getBoundingClientRect();
  const p=camera.position.clone().set(x,y,z).project(camera);
  return [r.left+(vp.x+(p.x+1)*vp.w/2)*r.width/canvas.width,r.bottom-(vp.y+(p.y+1)*vp.h/2)*r.height/canvas.height];
};
proof.gizmo=()=>{
  const ball=proof.space()[0].getObjectByName('RhinoGumball');if(!ball?.visible)return;
  let tip;ball.traverseVisible(o=>{if(o.userData?.rhinoHandle?.kind==='move'&&o.userData.rhinoHandle.axisIndex===0)tip=o;});
  const world=o=>o.getWorldPosition(o.position.clone()).toArray();
  return tip&&{tip:proof.xy(world(tip)),origin:proof.xy(world(ball)),world:world(ball)};
};
proof.selectedPoints=()=>{let n=0;proof.space()[0].traverseVisible(o=>{
  if(o.isPoints&&o.name.startsWith('Exact point ')&&o.material.color.getHex()===0x11bde8)n++;
});return n;};
"""
with sync_playwright() as pw:
    browser=pw.chromium.launch(executable_path=os.environ.get("CHROMIUM_PATH","/usr/bin/chromium"),
                               args=["--use-angle=swiftshader","--enable-unsafe-swiftshader"])
    page=browser.new_page(viewport={"width":1600,"height":950},locale="en-US")
    page.set_default_timeout(25000)
    page.add_init_script(observe+probe); errors=[]
    page.on("pageerror",lambda e:errors.append(str(e)))
    page.goto(url,wait_until="domcontentloaded");canvas=page.locator(".viewport3d canvas").first;canvas.wait_for()
    def wait(fn,arg=None):return page.wait_for_function(fn,arg=arg).json_value()
    wait("()=>!!proof.space()")
    def mark():return page.evaluate("proof.calls.length")
    def receipt(start,typ):
        return wait("([m,t])=>proof.calls.slice(m).find(c=>c.request.command?.type===t&&c.reply.ok)",[start,typ])
    def model(rev):
        ack=wait("r=>proof.calls.findLast(c=>c.request.op==='read'&&!c.request.entityId&&!c.request.previewLease&&c.reply.revision===r&&c.reply.ok)",rev)
        return {v["entityId"]:v["display"] for v in ack["reply"]["result"]["views"]}
    def open_tool(name):
        page.locator('[data-slot-id="points-edit"] .rhino-left-palette__corner').click()
        btn=page.locator(f'[data-flyout-group="points-edit"] [data-exact-command="{name}"] button.rhino-left-palette__action')
        expect(btn).to_be_enabled();btn.click()
        expect(page.locator(".command-bar__log-text").last).to_contain_text("Place point")
    def xy(p):return page.evaluate("p=>proof.xy(p)",p)
    def click(p):page.mouse.click(*xy(p))
    open_tool("Point");start=mark();click([-5,-3,0]);canvas.focus();page.keyboard.press("Enter")
    r=receipt(start,"point");rev=r["reply"]["revision"];first=r["request"]["command"]["id"]
    initial=model(rev);assert set(initial)=={first},initial
    open_tool("Points");start=mark();click([4,0,0]);click([2,4,0]);canvas.focus();page.keyboard.press("Enter")
    batch=receipt(start,"point_batch");assert batch["reply"]["revision"]==rev+1
    rev+=1;before=model(rev);assert len(before)==3
    for r in before.values():assert r["kind"]=="point" and r["status"]=="ready"
    def coords(d):return [d["point"][k] for k in "xyz"]
    screen=[xy(coords(v)) for v in before.values()]
    a=[min(p[0] for p in screen)-15,min(p[1] for p in screen)-15]
    b=[max(p[0] for p in screen)+15,max(p[1] for p in screen)+15]
    page.mouse.move(*a);page.mouse.down();page.mouse.move(*b,steps=10);page.mouse.up()
    wait("()=>proof.selectedPoints()===3")
    for copy in (False,True):
        click(coords(before[first]));pivot=coords(before[first])
        g=wait("p=>{const g=proof.gizmo();return proof.selectedPoints()===1&&g&&Math.hypot(...g.world.map((x,i)=>x-p[i]))<1e-6&&g;}",pivot)
        c,h=g["origin"],g["tip"];v=[h[i]-c[i] for i in (0,1)]
        a=[c[i]+1.22*v[i] for i in (0,1)];b=[a[i]+1.65*v[i] for i in (0,1)]
        page.mouse.move(*a)
        if copy:page.keyboard.down("Alt")
        start=mark();page.mouse.down();page.mouse.move(*b,steps=12);page.mouse.up()
        if copy:page.keyboard.up("Alt")
        ack=receipt(start,"copy_batch" if copy else "transform_batch")
        assert ack["reply"]["revision"]==rev+1
        cmd=ack["request"]["command"]
        ids=[row["source"] for row in cmd["copies"]] if copy else cmd["targets"]
        assert ids==[{"kind":"entity","id":first}],cmd
        after=model(rev+1);assert len(after)==len(before)+int(copy)
        assert (after[first]==before[first])==copy
        start=mark();canvas.focus();page.keyboard.press("Control+z")
        rev=receipt(start,"undo")["reply"]["revision"];assert model(rev)==before
    assert not errors,errors
    print("PASS physical Point and Points flyouts, three native point residents, marquee, single point X Gumball move and Alt-copy; one Undo restores every exact display.")
    browser.close()
