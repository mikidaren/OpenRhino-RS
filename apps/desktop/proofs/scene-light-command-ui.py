"""Full desktop command/viewport integration proof after both scene-light lanes land.

Run against local Vite with real native WASM. No page hooks mutate the application;
the observer only reads its actual renderer scene and coordinate projection.
"""
import os,sys,runpy,json,math,io,urllib.request
from pathlib import Path
from playwright.sync_api import sync_playwright, expect
from PIL import Image
Live=runpy.run_path(str(Path(__file__).with_name("wave-m2-workbench.py")))["Live"]
mode=sys.argv[2] if len(sys.argv)>2 else "all"
assert mode in ("all","lights","pick")
expected_asset=os.environ.get("TOMO_LIGHT_BUILD_ASSET")
if expected_asset:
    index=urllib.request.urlopen(sys.argv[1]).read().decode("utf8")
    assert expected_asset in index,("wrong production asset",expected_asset,index[-800:])
    print("Production bundle verified",expected_asset,flush=True)
with sync_playwright() as pw:
    browser=pw.chromium.launch(executable_path=os.environ["CHROMIUM_PATH"],args=["--use-angle=swiftshader","--enable-unsafe-swiftshader"])
    t=Live(browser,sys.argv[1])
    if expected_asset:assert t.p.evaluate("asset=>performance.getEntriesByType('resource').some(x=>x.name.endsWith(asset))",expected_asset)
    # Renderer scene only; no fabricated geometry or state.
    t.p.evaluate("""()=>proof.lightRows=()=>{
      const latest=[...proof.frames].find(([,v])=>v.canvas.isConnected);
      const root=latest?.[0].getObjectByName('sceneLights');
      return root?.children.map(h=>{
        const l=h.children.find(x=>x.isLight);
        return {id:h.userData.lightId,kind:h.userData.lightKind,position:l.position.toArray(),
          target:l.target?.position.toArray()??null,width:l.width??null,height:l.height??null,
          visible:l.visible, type:l.type};
      })??[];
    }""")
    def rows(n):return t.wait("n=>proof.lightRows().length===n&&proof.lightRows()",n)
    def point(s):t.issue(s)
    def close(a,b):assert math.dist(a,b)<1e-8,(a,b)
    def createBox(command,points=()):
        start=t.mark();t.issue(command)
        for value in points:t.issue(value)
        try:
            box=t.wait("m=>proof.calls.slice(m).find(c=>c.request.op==='execute'&&['box','box_mm'].includes(c.request.command?.type)&&c.reply.ok)",start)
        except Exception:
            print("BOX DIAGNOSTIC",t.log.inner_text(),t.p.evaluate("m=>proof.calls.slice(m).map(c=>({request:c.request,ok:c.reply.ok,error:c.reply.error}))",start),flush=True)
            raise
        return box,t.read(box["reply"]["revision"])
    if mode!="pick":
        t.issue("PointLight");expect(t.log).to_contain_text("Pick PointLight position")
        t.p.locator('[data-osnap-mode=disable]').check()
        t.click([1,2,0]);actual=rows(1)[-1]["position"]
        assert math.dist(actual,[1,2,0])<.08,actual
        print("PASS physical viewport PointLight",actual,flush=True)
        first,firstRead=createBox("Box Width=4m Depth=4m Height=1m")
        assert len(firstRead["views"])==1 and firstRead["views"][0]["display"]["kind"]=="body"
        rows(1)
        print("PASS first light before native exact Box",first["reply"]["revision"],flush=True)
        t.issue("Spotlight");expect(t.log).to_contain_text("Pick light source position")
        point("w4m,1m,5m");expect(t.p.locator(".command-bar__prompt-text").first).to_contain_text("Pick light target point")
        point("w1m,1m,0m");r=rows(2)[-1];close(r["position"],[4,1,5]);close(r["target"],[1,1,0])
        t.issue("DirectionalLight");point("w-4m,1m,5m");point("w-1m,1m,0m")
        r=rows(3)[-1];close(r["position"],[-4,1,5]);close(r["target"],[-1,1,0])
        t.issue("LinearLight");point("w0m,0m,3m");point("w4m,0m,3m")
        r=rows(4)[-1];close(r["position"],[2,0,3]);assert abs(r["width"]-4)<1e-8 and r["height"]>0
        t.issue("RectangularLight");point("w0m,3m,4m");point("w4m,3m,4m")
        point("w2m,6m,4m");r=rows(5)[-1];close(r["position"],[2,4.5,4]);assert abs(r["width"]-4)<1e-8 and abs(r["height"]-3)<1e-8
        # Degenerate point retains selection prompt; escape commits nothing.
        t.issue("RectangularLight");point("w1m,1m,1m");point("w1m,1m,1m")
        expect(t.log).to_contain_text("distinct light points")
        t.canvas.focus();t.p.keyboard.press("Escape");rows(5)
        print(json.dumps(rows(5)),flush=True)
        # Fixed-camera, actual product Rendered view and real native Box surface.
        # Two otherwise-identical authored lights are created through the real command
        # path, changing only Enabled. The crop is inside the native Box top face,
        # never a decorative lamp or the sky.
        t.issue("ClearLights");rows(0)
        box,secondRead=createBox("Box",("w8m,0m,0m","w9m,1m,0m","1m"))
        assert len(secondRead["views"])==2 and firstRead["views"][0] in secondRead["views"]
        print("PASS ClearLights then second native Box (three point), earlier exact body unchanged",box["reply"]["revision"],flush=True)
        t.issue("Rendered");t.issue("ZoomExtents");t.issue("SelNone")
        t.wait("()=>proof.geom()")
        t.p.evaluate("""()=>proof.pixelBox=()=>{const latest=[...proof.frames].find(([,v])=>v.canvas.isConnected);let box;
          latest?.[0].traverseVisible(o=>{if(o.isMesh&&o.parent?.matrixAutoUpdate===false&&o.geometry.index?.count===36){
          o.geometry.computeBoundingBox();const b=o.geometry.boundingBox,s=b.max.clone().sub(b.min);
          if(Math.abs(s.x-4)<1e-5&&Math.abs(s.y-4)<1e-5&&Math.abs(s.z-1)<1e-5)box=o;}});return box;}""")
        t.wait("()=>!!proof.pixelBox()")
        top=t.p.evaluate("""()=>{const m=proof.pixelBox(),b=m.geometry.boundingBox,c=b.min.clone().add(b.max).multiplyScalar(.5);c.z=b.max.z;return c.applyMatrix4(m.matrixWorld).toArray()}""")
        source=[top[0],top[1],top[2]+4]
        xyz=lambda p:",".join(f"{x}m" for x in p)
        results=[]
        def cameraStamp():
            return t.p.evaluate("()=>{const {camera}= [...proof.frames.values()].find(v=>v.canvas.isConnected);return [...camera.matrixWorld.elements,...camera.projectionMatrix.elements]}")
        def image():
            xy=t.xy(top);x,y=map(round,xy)
            return Image.open(io.BytesIO(t.p.screenshot(clip={"x":x-8,"y":y-8,"width":16,"height":16}))).convert("RGB")
        for kind in ["PointLight","Spotlight","DirectionalLight","LinearLight","RectangularLight"]:
            def capture(enabled):
                t.issue("ClearLights");rows(0)
                t.issue(f"{kind} Position={xyz(source)} Target={xyz(top)} Width=2m Height=1m Up=0,1,0 Intensity=30 CastShadow=No Enabled={'Yes' if enabled else 'No'} Color=\"#ff3322\"")
                r=rows(1)[0];assert r["visible"]==enabled,r
                t.issue("SelNone");t.p.wait_for_timeout(400)
                return image(), cameraStamp()
            off,coff=capture(False);on,con=capture(True);assert all(abs(a-b)<1e-7 for a,b in zip(coff,con)),("camera moved",kind)
            changed=sum(sum(abs(a-b) for a,b in zip(x,y))>8 for x,y in zip(off.getdata(),on.getdata()))
            assert changed>=20,(kind,changed)
            results.append({"kind":kind,"changedNativeSurfacePixels":changed})
        print(json.dumps({"rendered":results}),flush=True)
    else:
        first,firstRead=createBox("Box Width=4m Depth=4m Height=1m")
        t.issue("Shaded");t.issue("ZoomExtents");t.issue("SelNone")
        t.wait("()=>proof.geom()")
        t.p.evaluate("()=>proof.pixelBox=()=>{proof.geom();return proof.box}")
        top=t.p.evaluate("""()=>{const m=proof.pixelBox();m.geometry.computeBoundingBox();const b=m.geometry.boundingBox,c=b.min.clone().add(b.max).multiplyScalar(.5);c.z=b.max.z;return c.applyMatrix4(m.matrixWorld).toArray()}""")
        xyz=lambda p:",".join(f"{x}m" for x in p)
    if mode=="lights":
        assert not t.errors,t.errors
        browser.close()
        sys.exit(0)
    # Prove the genuine model is still selectable through empty lamp outlines.
    t.issue("ClearLights");rows(0);t.issue("Shaded")
    areaSource=[top[0],top[1],top[2]+.08]
    t.issue(f"RectangularLight Position={xyz(areaSource)} Target={xyz(top)} Width=4m Height=4m Up=0,1,0 Enabled=No Name=OutlineProofLamp")
    r=rows(1)[0];assert abs(r["width"]-4)<1e-8 and abs(r["height"]-4)<1e-8

    t.issue("SelNone")
    # A world-space interior point can lie close to a projected diagonal in
    # perspective. Certify the chosen screen point is genuinely empty with
    # the actual renderer lines, never by guessing world-to-screen proximity.
    empty=t.p.evaluate("""top=>{
      const [scene,{camera,canvas,vp}]=[...proof.frames].find(([,v])=>v.canvas.isConnected),r=canvas.getBoundingClientRect();
      const line=scene.getObjectByName("rectangular_panel");
      line.updateWorldMatrix(true,true);
      const project=v=>{const p=v.clone().project(camera);return [r.left+(vp.x+(p.x+1)*vp.w/2)*r.width/canvas.width,r.bottom-(vp.y+(p.y+1)*vp.h/2)*r.height/canvas.height]};
      const attr=line.geometry.getAttribute("position"),segments=[];
      for(let i=0;i+1<attr.count;i+=2)segments.push([project(line.position.clone().fromBufferAttribute(attr,i).applyMatrix4(line.matrixWorld)),project(line.position.clone().fromBufferAttribute(attr,i+1).applyMatrix4(line.matrixWorld))]);
      const center=project(line.getWorldPosition(line.position.clone()));
      const distance=(p,a,b)=>{const x=b[0]-a[0],y=b[1]-a[1],q=x*x+y*y,t=q>0?Math.max(0,Math.min(1,((p[0]-a[0])*x+(p[1]-a[1])*y)/q)):0;return Math.hypot(p[0]-a[0]-t*x,p[1]-a[1]-t*y)};
      let choice;
      for(let a=-1.3;a<=1.31;a+=.13)for(let b=-1.3;b<=1.31;b+=.13){
        const world=[top[0]+a,top[1]+b,top[2]],p=project(line.position.clone().set(...world));
        const gap=Math.min(Math.hypot(p[0]-center[0],p[1]-center[1]),...segments.map(([x,y])=>distance(p,x,y)));
        if(!choice||gap>choice.gap)choice={world,p,gap};
      }
      return choice;
    }""",top)
    assert empty["gap"]>12,empty
    t.p.mouse.click(*empty["p"])
    t.wait("()=>proof.pixelBox()?.material?.color?.getHex()===0xffd43b")
    # Verify exact earlier body identity with real native Delete/Undo
    # rather than interpreting only a selection color.
    selected_id=firstRead["views"][0]["entityId"]
    start=t.mark();t.canvas.focus();t.p.keyboard.press("Delete")
    removed=t.wait("m=>proof.calls.slice(m).find(c=>c.request.op==='execute'&&['remove','remove_batch'].includes(c.request.command?.type)&&c.reply.ok)",start)
    deletion=removed["request"]["command"]
    assert deletion.get("entity")==selected_id or deletion.get("targets")==[{"kind":"entity","id":selected_id}],removed
    gone=t.read(removed["reply"]["revision"]);assert selected_id not in [v["entityId"] for v in gone["views"]]
    afterDelete=rows(1) # scene light must survive the native CAD delete
    assert afterDelete[0]["id"]==r["id"],afterDelete
    print("PASS certified screen gap",empty["gap"],"native Delete exact ID",selected_id,"light survives",r["id"],flush=True)
    t.canvas.focus();start=t.mark();t.p.keyboard.press("Control+z");undo=t.committed(start,"undo");restored=t.read(undo["reply"]["revision"])
    assert firstRead["views"][0] in restored["views"]
    t.issue("SelNone")
    t.click([areaSource[0]+2,areaSource[1]+.6,areaSource[2]])
    t.wait("""()=>[...proof.frames].some(([scene,{canvas}])=>canvas.isConnected&&
      scene.getObjectByName("rectangular_panel")?.material.color.getHex()===0xffd84d)""")
    expect(t.p.get_by_role("region",name="Light properties").get_by_role("textbox",name="Name")).to_have_value("OutlineProofLamp")
    print("Actual empty screen separation",empty["gap"],"native selected ID",selected_id,flush=True)
    print("PASS actual native Box selected through empty lamp panel; visible lamp edge selected light only",flush=True)
    assert not t.errors,t.errors
    browser.close()
