import os,sys,json,math,runpy,time
from pathlib import Path
from playwright.sync_api import sync_playwright,expect
H=Path(__file__).resolve().parents[1]/"apps/desktop/proofs"
Live=runpy.run_path(str(H/"wave-m2-workbench.py"))["Live"]
serve=runpy.run_path(str(H/"wave2-parity.py"))["server"]
dist=Path(os.environ["COPY_SERVE"])
mode=os.environ.get("COPY_EXPECT","green"); mixed=os.environ.get("COPY_MIXED")=="1"
records=[]
def snap(t,point,offset=(0,0)):
    xy=t.xy(point);t.p.mouse.move(xy[0]+offset[0],xy[1]+offset[1])
    t.p.wait_for_timeout(350)
    return t.p.evaluate("""()=>[...proof.frames].flatMap(([s,{canvas}])=>{
      if(!canvas.isConnected)return []; const p=s.getObjectByName('pick_point_dot');return p?[{point:p.position.toArray(),color:p.material.color.getHex()}]:[]})[0]""")
def close(a,b,tol=1e-8):return math.dist(a,b)<tol
def no_write(t,n,rev):
    assert not t.p.evaluate("([n,r])=>proof.calls.slice(n).some(c=>c.reply.ok&&c.reply.revision>r)",[n,rev])
def end(t):
    t.canvas.focus();t.p.keyboard.press("Enter")
with serve(dist) as url,sync_playwright() as pw:
    browser=pw.chromium.launch(executable_path=os.environ["CHROMIUM_PATH"],args=["--use-angle=swiftshader","--enable-unsafe-swiftshader"])
    t=Live(browser,url+"/TOMO3D/")
    if os.environ.get("COPY_PROFILE")=="sketchup":t.p.get_by_label("Controls",exact=True).select_option("sketchup")
    try:
        t.issue("Line From=-4m,0m,0m To=-2m,0m,0m");a=t.committed(0,"line");rev=1;before=t.read(rev)
        if mixed:
            mark=t.mark();t.issue("Box Width=4m Depth=4m Height=3m");ack=t.committed(mark,"box");rev=ack["reply"]["revision"];before=t.read(rev)
            mark=t.mark()
            t.p.locator('[data-slot-id="surface-creation"] .rhino-left-palette__corner').click()
            action=t.p.locator('[data-flyout-group="surface-creation"] [data-row="2"][data-column="2"] .rhino-left-palette__action')
            expect(action).to_be_enabled();action.click()
            expect(t.log).to_contain_text("Start of plane edge")
            for point in ("-8m,1m,0m","-6m,1m,0m","-6m,4m,0m"):t.issue(point)
            ack=t.committed(mark,"planar_srf");rev=ack["reply"]["revision"];before=t.read(rev)
            assert len(before["views"])==3
        t.issue("SelAll");m=t.mark();t.issue("Copy")
        expect(t.log).to_contain_text("Point to move from")
        first=snap(t,[-4,0,0]);print("base",first,flush=True)
        assert first and close(first["point"],[-4,0,0]),first
        t.click([-4,0,0]);expect(t.p.locator(".command-bar__prompt-text").first).to_contain_text("Point to move to")
        station_world=[0,7,0] if mixed else [0,3,0]
        q=snap(t,station_world);print("first station",q,flush=True)
        assert q; t.click(station_world);expect(t.log).to_contain_text("1 positions staged")
        station=q["point"];target=[station[0]+2,station[1],station[2]]
        if os.environ.get("COPY_SHIFT")=="1":t.p.keyboard.down("Shift")
        staged=snap(t,target,(4,3));print("subsequent End",target,staged,flush=True)
        ghost=t.p.evaluate("""()=>[...proof.frames].flatMap(([s,{canvas}])=>{
          if(!canvas.isConnected)return [];const rows=[];s.traverse(o=>{if(/^preview_mesh_\d+__edges$/.test(o.name)&&o.visible)rows.push(Array.from(o.geometry.attributes.position.array));});return rows;})""")
        print("actual preview edge buffers",ghost,flush=True)
        assert len(ghost)>=2,ghost
        no_write(t,m,rev)
        records.append({"base":first,"station":station,"target":target,"staged":staged,"ghost":ghost})
        if mode=="red":
            assert not staged or not close(staged["point"],target),"unexpected RED reproduction passed"
        else:
            assert staged and close(staged["point"],target) and staged["color"]==0xffd84d,staged
            xy=t.xy(target);t.p.mouse.click(xy[0]+4,xy[1]+3)
            if os.environ.get("COPY_SHIFT")=="1":t.p.keyboard.up("Shift")
            expect(t.log).to_contain_text("2 positions staged")
            target2=[station[0]+3,station[1],station[2]]
            mid=snap(t,target2,(3,3));print("second Mid",mid,flush=True)
            assert mid and mid["color"]==0xffd84d,mid
            if mixed:
                # In Perspective the staged box corner projects within the same
                # aperture as this line midpoint. Admit only the actual native
                # source topology translated to one accepted station, not an
                # arbitrary nearby 3D point.
                native=[]
                for row in before["views"]:
                    d=row["display"]
                    if d.get("kind")!="body":continue
                    pose=d["placement"]
                    for v in d.get("topologyVertices",[]):
                        p=v["position"]
                        world=[pose["origin"][k]+sum(p[i]*pose[axis][k] for i,axis in enumerate(["x_axis","y_axis","normal"])) for k in "xyz"]
                        for snap_at in (station,target):
                            native.append([world[i]+snap_at[i]-first["point"][i] for i in range(3)])
                assert close(mid["point"],target2) or any(close(mid["point"],v) for v in native),(mid,native)
            else:assert close(mid["point"],target2),mid
            xy=t.xy(target2);t.p.mouse.click(xy[0]+3,xy[1]+3);expect(t.log).to_contain_text("3 positions staged")
            t.issue("U");expect(t.log).to_contain_text("last staged position removed")
            if not mixed:
                stale_target=[target2[0]+2,target2[1],target2[2]]
                stale=snap(t,stale_target,(4,3));print("removed station hover",stale,flush=True)
                assert not stale or not close(stale["point"],stale_target),stale
            no_write(t,m,rev);end(t);ack=t.committed(m,"array_batch");after=t.read(rev+1)
            print("commit",ack["request"]["command"],flush=True)
            assert len(after["views"])==3*len(before["views"]) and after["undoDepth"]==before["undoDepth"]+1
            targets=ack["request"]["command"]["pattern"]["world_displacements"]
            assert close([targets[1][k] for k in "xyz"],[target[0]+4,target[1],target[2]])
            x=t.mark();t.canvas.focus();t.p.keyboard.press("Control+z");t.committed(x,"undo");old=t.read(rev+2);assert old["views"]==before["views"]
            x=t.mark();t.canvas.focus();t.p.keyboard.press("Control+y");t.committed(x,"redo");new=t.read(rev+3);assert new["views"]==after["views"]
            records.append({"mid":mid,"ack":ack,"before":before,"after":after,"undo":old,"redo":new})
            # Verify native committed Move's new geometry can snap immediately
            # in a subsequent point session; no invented continuous Move mode.
            t.issue("SelNone");t.click([-3,0,0])
            if not mixed:
                cancelmark=t.mark();t.issue("Copy");expect(t.log).to_contain_text("Point to move from")
                t.click([-4,0,0]);t.issue("w-4m,-9m,0m");expect(t.log).to_contain_text("1 positions staged")
                t.canvas.focus();t.p.keyboard.press("Escape");no_write(t,cancelmark,rev+3)
                t.issue("Line");stale=snap(t,[-2,-9,0],(4,3));print("cancelled station hover",stale,flush=True)
                assert not stale or not close(stale["point"],[-2,-9,0]),stale
                t.canvas.focus();t.p.keyboard.press("Escape");no_write(t,cancelmark,rev+3)
                t.issue("SelNone");t.click([-3,0,0])
            move=t.mark();t.issue("Move Delta=0m,-5m,0m")
            ma=t.committed(move,"transform_batch");moved=t.read(rev+4)
            assert len(moved["views"])==len(new["views"])
            t.issue("Line")
            landed=snap(t,[-2,-5,0],(4,3));print("post-Move End",landed,flush=True)
            assert landed and landed["color"]==0xffd84d,landed
            if mixed:
                moved_targets={r["id"] for r in ma["request"]["command"]["targets"]}
                native=[]
                for row in moved["views"]:
                    if row["entityId"] not in moved_targets:continue
                    d=row["display"];pose=d["placement"]
                    def world(p):return [pose["origin"][k]+sum(p[i]*pose[a][k] for i,a in enumerate(["x_axis","y_axis","normal"])) for k in "xyz"]
                    if d["kind"]=="body":
                        native.extend(world(v["position"]) for v in d.get("topologyVertices",[]))
                        native.extend(world(e["midpoint"]) for e in d.get("topologyEdgeSnaps",[]))
                    elif d["kind"]=="curve":
                        native.extend(world(p) for p in (d["positions"][0],d["positions"][-1]))
                assert any(close(landed["point"],v) for v in native),(landed,native)
            else:assert close(landed["point"],[-2,-5,0]),landed
            t.p.keyboard.press("Escape");no_write(t,move+2,rev+4)
            records.append({"move":ma,"moved":moved,"snappedCommittedMove":landed})
        assert not t.errors,t.errors
    finally:
        t.dump();Path(os.environ["COPY_RECEIPT"]).write_text(json.dumps({"mode":mode,"records":records,"raw":t.p.evaluate("proof.calls"),"errors":t.errors},indent=2))
        t.p.close();browser.close()
