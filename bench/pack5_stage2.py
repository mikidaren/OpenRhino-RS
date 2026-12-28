"""Beta Stage 2: all new CAD geometry is authored from the actual command bar
and native physical pick steps. No fixture, native writer, or scene mutation."""
from __future__ import annotations

import math
from playwright.sync_api import TimeoutError as PlaywrightTimeout

GOLD = 0xffd43b


def stage2(ctx):
    p = ctx.page
    results = {}
    failures = []
    ids = ctx.entities
    layers = ids["layers"]

    def views(rev=None):
        return {r["entityId"]: r["display"] for r in ctx.read(rev)["views"]}

    def coords(point):
        return ",".join(f"{v}m" for v in point)

    def created(mark, prior, label, count=1, kind="curve", layer=None):
        row = ctx.wait_exec(mark)
        rev = row["reply"]["revision"]
        after = views(rev)
        fresh = [key for key in after if key not in prior]
        assert len(fresh) == count, (label, fresh, row)
        assert all(after[key]["status"] == "ready" and after[key]["kind"] == kind for key in fresh), (label, fresh)
        if layer:
            graph = ctx.graph(rev)
            by_id = {o["entityId"]: o for o in graph["objects"]}
            assert all(by_id[k]["layer"] == layers[layer] for k in fresh), (label, fresh, by_id)
        results[label] = {"revision": rev, "ids": fresh}
        print("Stage2", label, results[label], flush=True)
        return fresh

    def select_none():
        ctx.issue("SelNone")

    def command_line(a, b, name, layer="Grid"):
        prior = views()
        mark = ctx.mark()
        ctx.issue(f"Line From={coords(a)} To={coords(b)}")
        return created(mark, prior, name, layer=layer)[0]

    def pick_curve(name, points, pane="top", close=False, finish=True, label=None):
        select_none()
        prior = views()
        mark = ctx.mark()
        ctx.space(name)
        # Wait until an actual native point session has been installed.
        ctx.wait("()=>!!document.querySelector('.command-bar__prompt-text')?.textContent")
        for i, point in enumerate(points):
            if i:
                ctx.hover(pane, point)
            ctx.click(pane, point)
        if close:
            ctx.issue("Close")
        elif finish:
            p.keyboard.press("Enter")
        return created(mark, prior, label or f"{name}-{pane}", layer="Grid")[0]

    def object_point(display, fraction=0.45):
        positions = display["positions"]
        a = positions[min(len(positions)-1, int((len(positions)-1)*fraction))]
        b = positions[min(len(positions)-1, int((len(positions)-1)*fraction)+1)]
        local = [(x+y)/2 for x, y in zip(a,b)]
        frame = display["placement"]
        return [frame["origin"][k]+sum(frame[axis][k]*v for axis,v in zip(("x_axis","y_axis","normal"),local)) for k in ("x","y","z")]

    # Pure render observer: correlate the actual Rust resident through its
    # world placement and local position buffer, not synthetic object IDs.
    p.evaluate("""()=>{beta.curveColor=(d)=>{let c=null;const scene=beta.pane('top')?.scene;
      scene?.traverseVisible(o=>{
        if(!o.isLine||o.geometry?.attributes.position?.count!==d.positions.length||!o.material?.color)return;
        const pos=o.getWorldPosition(o.position.clone()), origin=d.placement.origin;
        if(Math.hypot(pos.x-origin.x,pos.y-origin.y,pos.z-origin.z)>1e-7)return;
        const attr=o.geometry.attributes.position;
        if(!d.positions.every((v,i)=>Math.hypot(v[0]-attr.getX(i),v[1]-attr.getY(i),v[2]-attr.getZ(i))<2e-6))return;
        c=o.material.color.getHex();
      });return c;}}""")

    def color(display):
        return p.evaluate("d=>beta.curveColor(d)", display)

    def select_and_cancel(key, label):
        display = views()[key]
        select_none()
        before = ctx.wait("d=>{const c=beta.curveColor(d);return c!==null&&c!==0xffd43b&&c!==0x11bde8?{color:c}:false}",display)["color"]
        assert before is not None, (label, key)
        ctx.click("top", object_point(display))
        try:
            ctx.wait("([d,old])=>{const c=beta.curveColor(d);return c!==null&&c!==old}",[display,before])
        except PlaywrightTimeout:
            # Capture actual failure; continue independent tests, never mark it PASS.
            pass
        selected = color(display)
        ctx.screenshot(f"stage2-selected-{label}.png")
        p.keyboard.press("Escape")
        ctx.wait("()=>!beta.preview()")
        try:
            ctx.wait("([d,old])=>beta.curveColor(d)===old",[display,before])
        except PlaywrightTimeout:
            pass
        escaped = color(display)
        result = {"resting": before, "selected":selected,"escaped":escaped,"id":key}
        results[f"selection-{label}"] = result
        print("Stage2 selection",label,result,flush=True)
        if selected!=GOLD or escaped!=before:
            failures.append((label,result))

    def line_pair(prefix, y, x, perpendicular=True):
        if perpendicular:
            a = command_line((x,y,0),(x+4,y,0),prefix+"-a")
            b = command_line((x+4,y,0),(x+4,y+3,0),prefix+"-b")
            keep_a, keep_b = (x+1,y,0),(x+4,y+2,0)
        else:
            a = command_line((x,y,0),(x+4,y,0),prefix+"-a")
            b = command_line((x+2,y-2,0),(x+2,y+2,0),prefix+"-b")
            keep_a, keep_b = (x+1,y,0),(x+2,y+1.4,0)
        return a,b,keep_a,keep_b

    def native_preview(mark,label):
        receipt = ctx.wait("m=>beta.calls.slice(m).find(r=>r.request.op==='read'&&r.request.previewLease&&r.reply.ok)||false",mark)
        expected=[v["display"] for v in receipt["reply"]["result"]["views"] if v["display"]["kind"]=="curve"]
        assert expected and all(v["status"]=="ready" for v in expected),receipt
        # Native staged receipt must actually appear on screen, not merely
        # resolve while React still holds the previous point/pick frame.
        ctx.wait("""rows=>{const scene=beta.pane(beta.latest)?.scene;if(!scene)return false;
            return rows.every(d=>{let match=false;scene.traverseVisible(o=>{
                if(!o.isLine||o.geometry?.attributes.position?.count!==d.positions.length||
                   o.material?.color.getHex()!==0x8ff6ff)return;
                const q=o.getWorldPosition(o.position.clone()),f=d.placement.origin;
                if(Math.hypot(q.x-f.x,q.y-f.y,q.z-f.z)>1e-6)return;
                const a=o.geometry.attributes.position;
                if(d.positions.every((v,i)=>Math.hypot(v[0]-a.getX(i),v[1]-a.getY(i),v[2]-a.getZ(i))<2e-5))match=true;
            });return match;});}""",expected)
        assert not ctx.execs(mark), (label,ctx.execs(mark))
        ctx.screenshot("stage2-"+label+"-preview.png")
        return receipt["reply"]["revision"]

    # Stage1's real first grid line anchors the construction. Establish
    # extents through ordinary command input, not an imported test scene.
    ctx.set_layer("Grid")
    command_line((0,8,0),(12,8,0),"grid-north")
    command_line((14,10,0),(27,10,0),"campus-edit-datum")
    command_line((27,10,0),(27,20,0),"campus-north-datum")
    ctx.fit("Top")
    axis = pick_curve("Line",[(6,0,0),(6,8,0)],finish=False)
    perimeter = pick_curve("Polyline",[(0,1,0),(4,1,0),(4,3,0),(0,3,0)],close=True,finish=False)
    rect = pick_curve("Rectangle",[(8,5,0),(11,7,0)],finish=False)
    ring = pick_curve("Circle",[(3,6,0),(4.2,6,0)],finish=False)
    arc = pick_curve("Arc",[(18,3,0),(19.5,3,0),(18,4.5,0)],finish=False)
    curve = pick_curve("Curve",[(14,5,0),(16,7,0),(19,7,0),(21,5,0)])
    interp = pick_curve("InterpCrv",[(14,1,0),(16,0,0),(18,1,0),(20,0,0)])
    for key,label in [(axis,"line"),(perimeter,"polyline"),(curve,"nurbs"),(ring,"circle")]:
        select_and_cancel(key,label)

    # Actual Top pane in 4View, with physical cursor mapping from the
    # renderer's live viewport rectangles (not a single-viewport guess).
    ctx.fit("4View")
    fourline = pick_curve("Line",[(0,4,0),(12,4,0)],pane="top",finish=False,label="Line-4View")
    ids["grid_line_4view"]=fourline
    ctx.screenshot("stage2-4view-curves.png")
    ctx.fit("Top")

    # The auxiliary construction curves are laid out well apart, making
    # cutter/retained-side physical picks unambiguous even in a wide viewport.
    offset_source=command_line((14,12,0),(19,12,0),"offset-datum")
    fa,fb,pa,pb=line_pair("fillet",15,14)
    ca,cb,qa,qb=line_pair("chamfer",15,22)
    ta,tb,pt,ct=line_pair("trim",5,23,False)
    sa,sb,ps,cs=line_pair("split",12.5,22,False)
    ja=command_line((15,19,0),(18,19,0),"join-a")
    jb=command_line((18,19,0),(20,19,0),"join-b")
    ctx.fit("Top")

    select_none();ctx.click("top",(16,12,0))
    prior=views();mark=ctx.mark()
    ctx.issue("Offset BothSides=Yes Distance = 0.24")
    ctx.hover("top",(16,12.8,0));native_preview(mark,"offset")
    ctx.click("top",(16,12.8,0))
    new=created(mark,prior,"Offset",2)
    after=views()
    assert after[offset_source]==prior[offset_source]
    ys=sorted(after[k]["placement"]["origin"]["y"] for k in new)
    assert math.isclose(ys[0],11.76,abs_tol=1e-8) and math.isclose(ys[1],12.24,abs_tol=1e-8),ys
    results["Offset"]["yMetres"]=ys

    for name,command,a,b,q1,q2 in [
        ("Fillet","Fillet Radius=0.2m Trim=Yes Join=No",fa,fb,pa,pb),
        ("Chamfer","Chamfer Distances=0.2m,0.2m Trim=Yes Join=No",ca,cb,qa,qb),
    ]:
        select_none();prior=views();mark=ctx.mark();ctx.issue(command)
        ctx.click("top",q1);ctx.hover("top",q2)
        native_preview(mark,name.lower());ctx.click("top",q2)
        out=created(mark,prior,name)
        after=views()
        assert a in after and b in after and after[a]!=prior[a] and after[b]!=prior[b]
        assert after[out[0]]["representation"]==("conic_polyline" if name=="Fillet" else "line")

    select_none();prior=views();mark=ctx.mark();ctx.issue("Trim")
    ctx.click("top",ct);p.keyboard.press("Enter")
    ctx.hover("top",(26.2,5,0));native_preview(mark,"trim")
    ctx.click("top",(26.2,5,0));p.keyboard.press("Enter")
    row=ctx.wait_exec(mark,"curve_edit");after=views(row["reply"]["revision"])
    assert after[tb]==prior[tb]
    assert len(after)==len(prior) and any(after.get(k)!=prior[k] for k in [ta])
    results["Trim"]={"revision":row["reply"]["revision"]}

    select_none();prior=views();mark=ctx.mark();ctx.issue("Split")
    ctx.click("top",ps);p.keyboard.press("Enter");ctx.click("top",cs)
    native_preview(mark,"split");p.keyboard.press("Enter")
    out=created(mark,prior,"Split",2)
    after=views();assert sa not in after and after[sb]==prior[sb]

    select_none();prior=views();mark=ctx.mark();ctx.issue("JoinCurves")
    ctx.click("top",(16,19,0));ctx.click("top",(19,19,0))
    native_preview(mark,"join");p.keyboard.press("Enter")
    joined=created(mark,prior,"JoinCurves")[0]

    # Remove only the separate exercise bay through a real window marquee
    # and Delete. The building axis/outline remains in the same document.
    select_none();ctx.fit("Top")
    prior=views()
    def world_x(display):
        f=display["placement"]
        return [f["origin"]["x"]+sum(f[a]["x"]*v for a,v in zip(("x_axis","y_axis","normal"),pos)) for pos in display["positions"]]
    exercises={k for k,r in prior.items() if r["kind"]=="curve" and min(world_x(r))>13.}
    assert len(exercises)>=12,exercises
    start=ctx.screen("top",(13,21,0));end=ctx.screen("top",(28.3,-1,0))
    p.mouse.move(*start);p.mouse.down();p.mouse.move(*end,steps=8);p.mouse.up()
    mark=ctx.mark();p.keyboard.press("Delete")
    row=ctx.wait_exec(mark)
    after=views(row["reply"]["revision"])
    assert set(prior)-set(after)==exercises,(set(prior)-set(after),exercises)
    results["auxiliary-cleanup"]={"revision":row["reply"]["revision"],"removed":len(exercises)}

    # Physically authored building geometry, not test seed. Numeric
    # coordinates are deliberate Rhino input to preserve architectural sizes.
    ctx.set_layer("Walls");ctx.fit("Top")
    select_none();prior=views();mark=ctx.mark();ctx.space("Box")
    ctx.prompt("First corner");ctx.issue(coords((0,0,0)))
    ctx.prompt("Other corner");ctx.issue(coords((12,0.24,0)))
    ctx.issue("3m")
    wall=created(mark,prior,"Wall-Box",kind="body",layer="Walls")[0]
    ids["wall"]=wall
    ids["wall_point"]=[1.5,0.12,3]
    select_none();prior=views();mark=ctx.mark();ctx.space("Box")
    ctx.issue(coords((10.6,6.4,0)));ctx.issue(coords((11,6.8,0)));ctx.issue("3m")
    ids["pillar"]=created(mark,prior,"Pillar-Box",kind="body",layer="Walls")[0]

    # Symmetric wall extrusion from a truly closed native rectangle at a
    # middle elevation, so ±1.5 m produces exactly 0…3 m.
    select_none();prior=views();mark=ctx.mark()
    ctx.space("Rectangle")
    ctx.prompt("First corner");ctx.issue(coords((0,0.8,1.5)))
    ctx.prompt("Other corner");ctx.issue(coords((0.24,8,1.5)))
    profile=created(mark,prior,"Wall-profile",layer="Walls")[0]
    ctx.click("top",(0.12,0.8,1.5))
    prior=views();mark=ctx.mark();ctx.issue("ExtrudeCrv BothSides=Yes")
    ctx.issue("1.5m")
    side=created(mark,prior,"ExtrudeCrv-BothSides",kind="body",layer="Walls")[0]
    ids["side_wall"]=side
    scene=views()
    for key in (wall,side,ids["pillar"]):
        body=scene[key]
        frame=body["placement"];pts=body["positions"]
        z=[frame["origin"]["z"]+sum(frame[axis]["z"]*v for axis,v in zip(("x_axis","y_axis","normal"),pos)) for pos in pts]
        assert math.isclose(min(z),0.,abs_tol=1e-6) and math.isclose(max(z),3.,abs_tol=1e-6),(key,min(z),max(z))
    ctx.fit("Perspective")
    ctx.screenshot("stage2-architect-wall-grid.png")
    assert not failures,("selection highlight regressions",failures)
    return results
