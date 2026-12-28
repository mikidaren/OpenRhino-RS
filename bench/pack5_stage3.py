"""Stage 3 real workbench: three-storey walls/slabs, native booleans, spatial roof.
Every edit enters through the real command bar or physical viewport events.
The shared harness observes actual native requests, receipts and rendered drafts.
"""
from playwright.sync_api import expect


def xyz(point):
    return "w"+",".join(f"{x}m" for x in point)


def change(row):
    return row["reply"]["result"]["reply"]["output"]["change"]


def outputs(row):
    return change(row)["upserted"]


def stamp(row):
    return {"revision":row["reply"]["revision"],"command":row["request"]["command"],
            "change":change(row)}


def native_draft(ctx,mark,row):
    cmd=row["request"]["command"]
    if cmd.get("type")!="commit_preview":
        return cmd
    return ctx.wait("""([m,l])=>{const e=beta.calls.slice(m).find(r=>r.request.command?.type==='preview'&&
       r.reply.ok&&r.reply.result?.reply?.output?.lease?.generation===l.generation&&
       r.reply.result?.reply?.output?.lease?.owner===l.owner);return e?e.request.command.edit:false}""",[mark,cmd["lease"]])

def geometry(command):
    if command.get("type")=="document_edit" and command.get("edit",{}).get("kind")=="create_on_layer":
        return command["edit"]["edit"]["geometry"]
    return command


def only_output(row):
    ids=outputs(row)
    assert len(ids)==1, row
    return ids[0]


def undo_redo(ctx):
    result=[]
    for key,kind in (("Control+z","undo"),("Control+y","redo")):
        mark=ctx.mark()
        ctx.page.keyboard.press(key)
        result.append(stamp(ctx.wait_exec(mark,kind)))
    return result


def model_box(ctx,name,a,b,height):
    ctx.fit("Top")
    ctx.issue("SelNone")
    mark=ctx.mark()
    ctx.issue("Box")
    ctx.issue(xyz(a))
    ctx.issue(xyz(b))
    ctx.issue(f"{height}m")
    row=ctx.wait_exec(mark,("box","box_mm","box_bounds_mm"))
    ctx.entities[name]=only_output(row)
    print("stage3",name,row["reply"]["revision"],flush=True)
    return stamp(row)


def model_line(ctx,name,a,b):
    ctx.issue("SelNone")
    mark=ctx.mark()
    ctx.issue("Line")
    ctx.issue(xyz(a))
    ctx.issue(xyz(b))
    row=ctx.wait_exec(mark,"line")
    ctx.entities[name]=only_output(row)
    print("stage3",name,row["reply"]["revision"],flush=True)
    return stamp(row)


def preview_without_commit(ctx,mark):
    witness=ctx.preview(mark)
    assert not ctx.execs(mark), "A preview wrote committed geometry"
    return witness


def boolean(ctx,name,targets,tools=None,pane="Top"):
    ctx.fit(pane)
    ctx.issue("SelNone")
    mark=ctx.mark()
    ctx.issue(name)
    for i,p in enumerate(targets):
        ctx.click(pane,p,modifier="Shift" if i else None)
    if tools:
        ctx.enter()
        for i,p in enumerate(tools):
            ctx.click(pane,p,modifier="Shift" if i else None)
    # Actual selected resident material proves second-set/prefinal
    # highlight, not only the downstream list of operand IDs.
    highlights=ctx.wait("""n=>{const a=beta.samples().filter(s=>s.color===0xffd43b);return a.length>=n?a:false}""",len(tools or targets))
    selection_screenshot=ctx.screenshot("stage3-"+name+"-selection.png")
    ctx.enter()
    # Replacement preview has its own material/residents rather than the
    # additive preview group. Its draw-ack log is only emitted after the
    # actual native visible-sample proof has accepted all masked inputs.
    expect(ctx.page.locator(".command-bar__log-text").filter(has_text="Press Enter to commit").last).to_be_visible(timeout=45000)
    preview=ctx.wait("""m=>{const rows=beta.calls.slice(m).filter(r=>r.request.op==='read'&&r.request.previewLease&&r.reply.ok);return rows.length?rows.map(r=>({revision:r.reply.revision,ids:r.reply.result.views?.map(v=>v.entityId)})):false}""",mark)
    assert not ctx.execs(mark),ctx.execs(mark)
    screenshot=ctx.screenshot("stage3-"+name+"-preview.png")
    ctx.enter()
    row=ctx.wait_exec(mark,"commit_preview")
    ids=outputs(row)
    assert len(ids)==1,row
    print("stage3",name,row["reply"]["revision"],flush=True)
    return ids[0],{"highlightedResidents":highlights,"selectionScreenshot":selection_screenshot,"preview":preview,"previewScreenshot":screenshot,"nativeDraft":native_draft(ctx,mark,row),**stamp(row),"history":undo_redo(ctx)}


def hot_push_pull(ctx,point):
    ctx.issue("SelNone")
    ctx.fit("4View")
    # A real model-pane click focuses the canvas; selecting a top face
    # before pressing P is deliberately avoided.
    blank=ctx.wait("""()=>{const f=beta.pane('perspective');if(!f)return false;const {canvas,v}=f,r=canvas.getBoundingClientRect();return [r.left+(v.x+0.08*v.w)*r.width/canvas.width,r.bottom-(v.y+0.08*v.h)*r.height/canvas.height]}""")
    ctx.page.mouse.click(*blank)
    mark=ctx.mark()
    ctx.page.keyboard.press("p")
    ctx.hover("Perspective",point)
    ctx.click("Perspective",point)
    ctx.page.keyboard.type("50mm",delay=65)
    preview=ctx.wait("""m=>{const rows=beta.calls.slice(m),e=rows.findLast(r=>r.request.command?.type==='preview'&&Math.abs(r.request.command.edit?.signed_distance-0.05)<1e-12&&r.reply.ok);
      const lease=e?.reply.result?.reply?.output?.lease;
      if(!lease)return false;
      const read=rows.findLast(r=>r.request.op==='read'&&r.request.previewLease?.generation===lease.generation&&r.reply.ok);
      const g=beta.pane('perspective')?.scene.getObjectByName('RhinoPushPullPreview');let n=0;
      if(g?.visible)g.traverseVisible(o=>{if(o.geometry)n++});
      const painted=document.body.innerText.includes('0.05 m · Click or Enter to confirm');
      return read&&(n||painted)?{revision:read.reply.revision,lease,drawn:n,painted}:false}""",mark)
    assert not ctx.execs(mark),ctx.execs(mark)
    screenshot=ctx.screenshot("stage3-P-4view-preview.png")
    ctx.page.keyboard.press("Enter")
    row=ctx.wait_exec(mark,("commit_preview","push_pull","offset_face"))
    draft=native_draft(ctx,mark,row)
    assert abs(draft["signed_distance"]-0.05)<1e-12 and draft["target"]["face"],draft
    return {"preview":preview,"previewScreenshot":screenshot,"nativeDraft":draft,**stamp(row),"history":undo_redo(ctx)}


def gumball_subobject(ctx,point,body_id):
    ctx.fit("Perspective")
    ctx.issue("SelNone")
    # If previous stages disabled the operation axes, restore them.
    # The native Gumball command is a toggle; actual overlay is tested only
    # after selection, so start from the visible status button if present.
    gumball=ctx.page.get_by_role("button",name="Gumball",exact=True)
    if gumball.count() and gumball.first.get_attribute("aria-pressed")=="false":
        gumball.first.click()
    ctx.click("Perspective",point,modifier="Control+Shift")
    find_handle="""()=>{const r=b4.frame?.scene.getObjectByName('RhinoGumball');
       if(!r?.visible)return false;
       const rows=[];r.traverse(o=>{const h=o.userData?.rhinoHandle;if(h?.kind!=='move'||h.axisIndex!==2)return;
         let a=o;while(a&&a.visible){a=a.parent}if(a)return;
         const p=o.getWorldPosition(o.position.clone());rows.push(p.toArray())});
       return rows[0]||false}"""
    try:
        pos=ctx.w.wait(find_handle)
    except Exception:
        ctx.issue("Gumball")
        pos=ctx.w.wait(find_handle)
    start=ctx.screen("Perspective",pos)
    end=ctx.screen("Perspective",[pos[0],pos[1],pos[2]+0.2])
    mark=ctx.mark()
    ctx.page.mouse.move(*start)
    ctx.page.mouse.down()
    ctx.page.mouse.move(*end,steps=8)
    # Real mouse motion must not publish before release. Some existing
    # operation-axis previews are display-local, so report the actual
    # native lease only when a native read was witnessed.
    assert not ctx.execs(mark)
    ctx.page.mouse.up()
    row=ctx.wait_exec(mark,("transform_subobject","push_pull","offset_face","commit_preview"))
    assert body_id in outputs(row),row
    retained=ctx.w.wait(find_handle)
    assert retained!=pos,(pos,retained)
    draft=native_draft(ctx,mark,row)
    assert draft["target"]["body"]==body_id and draft["target"]["face"],draft
    screenshot=ctx.screenshot("stage3-Gumball-retained.png")
    return {"physicalHandle":pos,"dragScreen":[start,end],"retainedHandle":retained,
            "retainedScreenshot":screenshot,"nativeDraft":draft,**stamp(row),"history":undo_redo(ctx)}


def roofs(ctx):
    result={}
    ctx.set_layer("Roof")
    ctx.fit("Top")
    ctx.issue("SelNone")
    corners=[[0.5,0.5,9.35],[4.,0.5,9.65],[4.,4.,10.15],[0.5,4.,9.55]]
    # Authored spatial construction points provide real OSnap geometry in
    # different orthographic panes, not projected XY cursor facsimiles.
    mark=ctx.mark()
    ctx.issue("Points")
    for p in corners:ctx.issue(xyz(p))
    assert not ctx.execs(mark),ctx.execs(mark)
    ctx.enter()
    points=ctx.wait_exec(mark,("point_batch","point"))
    assert len(outputs(points))==4,points
    ctx.fit("4View")
    ctx.issue("SelNone")
    for name in ["Planar","Osnap"]:
        toggle=ctx.page.get_by_role("button",name=name,exact=True)
        want="true" if name=="Osnap" else "false"
        if toggle.count() and toggle.first.get_attribute("aria-pressed") not in (None,want):toggle.first.click()
    for name,want in [("Point",True),("Project",False)]:
        checkbox=ctx.page.get_by_role("checkbox",name=name,exact=True)
        if checkbox.count() and checkbox.first.is_visible() and checkbox.first.is_checked()!=want:checkbox.first.click()
    mark=ctx.mark()
    ctx.issue("SrfPt")
    ctx.prompt("First corner")
    panes=["Top","Front","Right","Perspective"]
    for pane,p in zip(panes[:3],corners[:3]):
        ctx.hover(pane,p);ctx.click(pane,p)
    assert not ctx.execs(mark),ctx.execs(mark)
    ctx.hover(panes[3],corners[3])
    witness=ctx.wait("""m=>{const r=beta.calls.slice(m).findLast(r=>r.request.op==='read'&&r.request.previewLease&&r.reply.ok);
      const f=beta.pane('perspective'),g=f?.scene.getObjectByName('exact-native-batch-preview');let n=0;
      if(g?.visible)g.traverseVisible(o=>{if(o.geometry)n++});
      return r&&n?{revision:r.reply.revision,ids:r.reply.result.views?.map(v=>v.entityId),drawn:n}:false}""",mark)
    assert not ctx.execs(mark),ctx.execs(mark)
    snapshot=ctx.screenshot("stage3-SrfPt-4view-preview.png")
    ctx.click(panes[3],corners[3])
    row=ctx.wait_exec(mark,("loft_sections","loft_sections_payload","import_brep","commit_preview"))
    ctx.entities["roofSrf"]=only_output(row)
    print("stage3 SrfPt",row["reply"]["revision"],flush=True)
    command=geometry(native_draft(ctx,mark,row))
    controls=[[p[:3] for p in section["controls"]] for section in command["sections"]]
    expected=[[corners[0],corners[1]],[corners[3],corners[2]]]
    assert all(abs(a-b)<1e-9 for r,s in zip(controls,expected) for p,q in zip(r,s) for a,b in zip(p,q)),controls
    result["SrfPt"]={"corners":corners,"physicalPanes":panes,"pointWitnesses":outputs(points),"preview":witness,
        "previewScreenshot":snapshot,"nativeSpatialControls":controls,**stamp(row)}
    ctx.fit("Top")
    sections=[([4.6,0.5,9.35],[8.5,0.5,9.85]),([4.6,4.,9.75],[8.5,4.,10.05])]
    for i,(a,b) in enumerate(sections):
        model_line(ctx,f"roofLoftSection{i+1}",a,b)
    ctx.fit("Top")
    ctx.issue("SelNone")
    mark=ctx.mark()
    ctx.issue("Loft")
    for i,(a,b) in enumerate(sections):
        ctx.click("Top",[(x+y)*0.5 for x,y in zip(a,b)],modifier="Shift" if i else None)
    ctx.enter()
    directions=ctx.page.locator(".command-option-pill").filter(has_text="Directions=")
    expect(directions).to_be_visible(timeout=45000)
    review=ctx.screenshot("stage3-Loft-directions.png")
    directions.click()
    normal=ctx.page.locator(".command-option-pill").filter(has_text="Normal=")
    expect(normal).to_be_visible(timeout=45000)
    assert not ctx.execs(mark),ctx.execs(mark)
    normal.click()
    row=ctx.wait_exec(mark,("loft_sections","import_brep","commit_preview"))
    ctx.entities["roofLoft"]=only_output(row)
    print("stage3 Loft",row["reply"]["revision"],flush=True)
    result["Loft"]={"sections":sections,"directionReviewScreenshot":review,**stamp(row),"history":undo_redo(ctx)}
    rail=([9.,0.5,9.35],[9.,4.,10.05])
    section=([9.,0.5,9.35],[11.8,0.5,9.65])
    model_line(ctx,"roofSweepRail",*rail)
    model_line(ctx,"roofSweepSection",*section)
    ctx.fit("Top");ctx.issue("SelNone");mark=ctx.mark();ctx.issue("Sweep1")
    ctx.click("Top",[9.,2.2,9.69])
    ctx.click("Top",[10.4,0.5,9.5],modifier="Shift")
    ctx.enter()
    # Sweep owns detached output presentation (not the additive ghost
    # group); identify its actual translucent blue native body resident.
    witness=ctx.wait("""m=>{const read=beta.calls.slice(m).findLast(r=>r.request.op==='read'&&r.request.previewLease&&r.reply.ok);
      const n=beta.samples().filter(s=>s.color===0x1e90ff&&Math.abs(s.opacity-0.68)<1e-9).length;
      return read&&n?{revision:read.reply.revision,ids:read.reply.result.views?.map(v=>v.entityId),drawn:n}:false}""",mark)
    assert not ctx.execs(mark),ctx.execs(mark)
    screenshot=ctx.screenshot("stage3-Sweep1-preview.png")
    confirm=ctx.page.locator(".command-option-pill").filter(has_text="Confirm=")
    expect(confirm).to_be_visible(timeout=45000)
    confirm.click()
    outcome=ctx.wait("""m=>{if(beta.calls.slice(m).some(beta.committed))return 'committed';
      return [...document.querySelectorAll('.command-bar__log-text')].some(e=>e.textContent.includes('Confirm again after it is visible'))?'pending':false}""",mark)
    if outcome=="pending":
        expect(confirm).to_be_visible(timeout=45000)
        confirm.click()
    row=ctx.wait_exec(mark,("sweep1","commit_preview"))
    ctx.entities["roofSweep"]=only_output(row)
    print("stage3 Sweep1",row["reply"]["revision"],flush=True)
    result["Sweep1"]={"rail":rail,"section":section,"preview":witness,"previewScreenshot":screenshot,"nativeDraft":native_draft(ctx,mark,row),**stamp(row),"history":undo_redo(ctx)}
    return result


def stage3(ctx):
    report={}
    ctx.set_layer("Walls")
    assert "wall" in ctx.entities
    # Two exact tools protrude through both faces of the Stage2 wall.
    report["windowTools"]=[
        model_box(ctx,"windowCutter1",[2.,-0.2,1.],[3.5,0.44,1.],1.25),
        model_box(ctx,"windowCutter2",[6.,-0.2,1.],[7.5,0.44,1.],1.25)
    ]
    old_wall=ctx.entities["wall"]
    wall,report["BooleanDifference"]=boolean(ctx,"BooleanDifference",
       [[0.8,0.,1.5]],[[2.75,-0.2,1.6],[6.75,-0.2,1.6]],"Front")
    d=report["BooleanDifference"]["nativeDraft"]
    assert d["targets"]==[old_wall] and set(d["tools"])=={ctx.entities["windowCutter1"],ctx.entities["windowCutter2"]},d
    ctx.entities["wall"]=wall
    report["wallExpectedVolumeM3"]=12*0.24*3-2*1.5*1.25*0.24
    ctx.set_layer("Slabs")
    report["slabPanels"]=[
      model_box(ctx,f"slabPanel{i+1}",[a,0.,3.],[b,8.,3.],0.25)
      for i,(a,b) in enumerate([(0.,4.1),(4.,8.1),(8.,12.)])]
    slab,report["BooleanUnion"]=boolean(ctx,"BooleanUnion",
      [[2.,4.,3.25],[6.,4.,3.25],[10.,4.,3.25]],pane="Top")
    d=report["BooleanUnion"]["nativeDraft"]
    assert set(d["operands"])=={ctx.entities[f"slabPanel{i}"] for i in (1,2,3)},d
    ctx.entities["slab"]=slab
    report["slabExpectedVolumeM3"]=24.
    report["PushPullP"]=hot_push_pull(ctx,[6.,4.,3.25])
    report["slabPushPullExpectedVolumeM3"]=28.8
    report["SubobjectGumball"]=gumball_subobject(ctx,[6.,4.,3.3],slab)
    # Restore the controlled 300mm slab thickness after proving the edit
    # and its one-step Undo/Redo, so subsequent floor heights stay known.
    mark=ctx.mark();ctx.page.keyboard.press("Control+z");ctx.wait_exec(mark,"undo")
    ctx.set_layer("Slabs")
    report["upperSlabs"]=[
        model_box(ctx,"slabSecond",[0.,0.,6.],[12.,8.,6.],0.25),
        model_box(ctx,"slabRoof",[0.,0.,9.],[12.,8.,9.],0.25)]
    ctx.set_layer("Walls")
    report["upperWalls"]=[
        model_box(ctx,"upperWall2",[0.,0.,3.3],[12.,0.24,3.3],2.7),
        model_box(ctx,"upperWall3",[0.,0.,6.25],[12.,0.24,6.25],2.75)]
    report["roof"]=roofs(ctx)
    report["checkpoint"]=ctx.checkpoint("stage3.tomo3d.json")
    return report
