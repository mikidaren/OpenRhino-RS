import {prepareExactAiActionV2} from "../ai/exactAiActionV2";
import { describe, expect, it, vi } from "vitest";
import { DocumentStore } from "../app/documentStore";
import { armExactSketchPullV2, exactSaveBlockedByOwnerV2, createExactAppSessionV2, executeExactAppCommandV2, prepareExactAppEditV2, runExactAppPrimitiveV2 } from "../app/exactAppSessionV2";
import { bindExactSubobjectEditV2 } from "../app/exactSubobjectEditV2";
import { bindKernelViewportV2 } from "../app/kernelViewportV2";
import { rhinoCommandCatalog } from "../rhino/commands";
import { WORLD_TOP_CPLANE } from "../viewport/cplane";
// @ts-expect-error -- Vite ?raw import
import source from "../App.tsx?raw";
// @ts-expect-error -- Vite ?raw import
import commandBarSource from "../components/CommandBar.tsx?raw";
// @ts-expect-error -- Vite ?raw import
import viewportSource from "../components/Viewport3D.tsx?raw";
// @ts-expect-error -- Vite ?raw import
import viewportPickSource from "../viewport/viewportPickController.ts?raw";
// @ts-expect-error -- Vite ?raw import
import workspaceMenuSource from "../app/WorkspaceMenu.tsx?raw";

const placement={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
function harness(beforePreview?:()=>Promise<void>,beforeMeasure?:()=>Promise<void>){
  const store=new DocumentStore<null>("m"), calls:{op:string;command?:unknown;expectedRevision?:number}[]=[];
  let revision=0,disposed=false,generation=0;
  const session=createExactAppSessionV2(store,false,()=>({async send(input){
    const q=JSON.parse(input); calls.push(q);
    const start=revision;
    if(q.op==="loft_sections"||q.op==="execute"&&!["export_step","preview","cancel_preview","mass_properties"].includes(q.command?.type))revision++;
    if(q.command?.type==="preview")await beforePreview?.();
    if(q.command?.type==="mass_properties")await beforeMeasure?.();
    const views=revision ? [{entityId:"body-a",display:{kind:"body",status:"ready",placement,
      positions:[[0,0,0],[1,0,0],[0,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2],
      edges:[[0,0,0],[1,0,0]],triangleFaceIds:["face-a"],edgeSegmentIds:["edge-a"]}}] : [];
    const result=q.op==="read"?{op:q.op,undoDepth:revision,redoDepth:0,views}:(q.op==="execute"||q.op==="loft_sections")
      ?{op:q.op,reply:{base_revision:start,revision,output:q.command?.type==="export_step"
        ?{kind:"step",text:"ISO-10303-21;\nEND-ISO-10303-21;"}
        :q.command?.type==="preview"?{kind:"preview",lease:{session:"test-wire",owner:q.command.owner,base_revision:revision,generation:++generation},change:{upserted:["body-a"],removed:[]}}
        :q.command?.type==="cancel_preview"?{kind:"preview_cancelled"}
        :q.command?.type==="mass_properties"?{kind:"mass_properties",value:{area:52,volume:24,centroid:{x:1,y:1,z:1},bounds_min:{x:0,y:0,z:0},bounds_max:{x:2,y:3,z:4}}}
        :{kind:"edited"}}}:{op:q.op};
    return {kind:"reply",output:JSON.stringify({protocolVersion:2,ok:true,documentId:q.documentId,revision,result})};
  },dispose(){disposed=true;}}),()=>"app-doc");
  return {session,store,calls,disposed:()=>disposed};
}

describe("single-owner App v2 routing",()=>{
  it("routes toolbar/command/picker to one exact entry, not the retired v1 authoring route",()=>{
    expect(source).toContain('const runPrimaryBox=useCallback(()=>{void runCommand("Box")');
    expect(source).toContain("if(isExactPrimitiveV2(name))return runExactPrimitiveV2(");
    expect(source).not.toContain("runSessionBox");
    expect(source.indexOf("if (outcome.exactPrimitiveV2)")).toBeLessThan(source.indexOf("if (outcome.acceptCellSelection"));
    expect(source).toContain("kernelViewportV2={viewV2}");
    expect(source.split(/\r?\n/).length).toBeLessThanOrEqual(12750);
  });
  it("invalidates staged solid operands on a blocked exact hit",()=>{
    const blocked=source.split("blocked:()=>{")[1]!.split("},picked:")[0]!;
    expect(blocked).toContain("selectionV2.current=undefined;");
    expect(blocked).toContain("solidCancelRef.current?.();");
    expect(blocked).toContain("exactSurface.cancel(false);exactCurveEdit.cancel(false);");
    expect(viewportSource).toContain("pickKernelAt({");
    expect(viewportPickSource).toContain("else exact?.blocked?.();");
    expect(viewportPickSource).toContain("if(hit)exact?.blocked?.();");
  });
  it("clears exact and old transient selections reciprocally",()=>{
    const viewport=source.split("const viewV2=useMemo(")[1]!.split("useEffect(")[0]!;
    const clear=viewport.split("clear=()=>{")[1]!.split("};")[0]!;
    expect(clear).toContain("handleClearSubObject();selectedMeshIdsRef.current=[];selectedCurveIdsRef.current=[];");
    expect(clear).toContain("setSelectedMeshIds([]);setSelectedCurveIds([]);");
    expect(viewport.split('picked:(pick:ExactCurvePickV2)')[1]!.split("log(")[0]).toContain("clear();setCurvePickV2(pick);");
    const exactPick=viewport.split('picked:(pick:KernelDisplayPickV2,')[1]!.split("log(")[0]!;
    expect(exactPick).toContain("const prior=selectionV2.current;");
    expect(exactPick).toContain("exactSurface.cancel(false);exactCurveEdit.cancel(false);clear();selectionV2.current={pick,intent,");
    expect(exactPick).toContain("previous:extend&&prior?.intent===intent?prior.pick:undefined");
    expect(source.split("const releaseComponentPick")[1]!.split("const handleSelectMeshes")[0]).toContain("selectionV2.current ||");
    expect(source).toContain('if(locked&&name==="SelNone"){handleClearSubObject();');
  });
  it("does not bootstrap an ordinary document candidate",async()=>{
    const {session,calls}=harness();
    expect(await session.ensure(()=>false)).toBeUndefined();
    expect(calls).toEqual([]);
  });
  it("writes an explicit Box once using metres and Rust revision ownership",async()=>{
    const {session,calls,store}=harness(),reported:string[]=[];
    await runExactAppPrimitiveV2({name:"Box",raw:"Width=1000mm Depth=2m Height=3m",units:"m",
      plane:WORLD_TOP_CPLANE,argsOnly:true,pickAllowed:true,canStart:()=>true,valid:()=>true,eligible:()=>true,
      operation:session,id:()=>"body-a",arm(){throw Error("unexpected picker");},report:r=>reported.push(r)});
    expect(calls.map(q=>q.op)).toEqual(["open","read","execute","read"]);
    expect(calls[2]).toMatchObject({expectedRevision:0, command:{type:"box",id:"body-a",width:1,depth:2,height:3}});
    expect(store.getKernelReadProjectionV2()?.caches.map(body=>body.bodyId)).toEqual(["body-a"]);
    expect(store.getSnapshot().sceneMeshes).toHaveLength(0);
    expect(session.locked()).toBe(true);
    expect(reported).toEqual(["published"]);
  });
  it("publishes only one AI Box in millimetre UI, using a live revision and SI dimensions",async()=>{
    const {session,store,calls}=harness(), revision=store.revision, document=store.session;
    const action=prepareExactAiActionV2({unit:"m",width:4,depth:3,height:2},(raw,valid)=>
      runExactAppPrimitiveV2({name:"Box",raw,units:"mm",plane:WORLD_TOP_CPLANE,argsOnly:true,pickAllowed:true,
        canStart:()=>true,valid,eligible:()=>true,operation:session,id:()=>"body-a",
        arm(){throw Error("unexpected AI picker");},report(){}}),()=>store.revision===revision,()=>store.session===document)!;
    expect(calls).toEqual([]);
    expect(await action.confirm()).toBe("published");
    expect(await action.confirm()).toBe("expired");
    expect(calls.filter(q=>q.op==="execute")).toEqual([expect.objectContaining({expectedRevision:0,
      command:expect.objectContaining({type:"box",width:4,depth:3,height:2})})]);
    expect(store.getSnapshot().sceneMeshes).toHaveLength(0);
    expect(store.getKernelReadProjectionV2()?.undoDepth).toBe(1);
  });
  it("accepts body or face only from a current minted receipt and honors explicit Rotate axis",async()=>{
    const {session,store}=harness(),owner=await session.ensure(()=>true),lease=session.current()!;
    await owner!.controller.execute(lease,{type:"box"});
    const view=store.getKernelReadProjectionV2()!,binding=bindKernelViewportV2(view,session.current);
    const pick=binding.resolve(view.caches[0],"face",0)!;
    expect(prepareExactAppEditV2("Rotate","Angle=90 Axis=1,0,0","m",binding,{pick,intent:"body"}))
      .toMatchObject({expectedRevision:1,command:{type:"rotate",body:"body-a",world_axis:{x:1,y:0,z:0},radians:Math.PI/2}});
    expect(prepareExactAppEditV2("Move","1,2,3","m",binding,{pick:{...pick},intent:"body"})).toBeUndefined();
    expect(prepareExactAppEditV2("PushPull","250mm","m",binding,{pick,intent:"subObject"}))
      .toMatchObject({expectedRevision:1,command:{type:"push_pull",target:{body:"body-a",face:"face-a"},signed_distance:.25}});
    await owner!.controller.execute(session.current()!,{type:"move"});
    expect(prepareExactAppEditV2("PushPull","1m","m",binding,{pick,intent:"subObject"})).toBeUndefined();
  });
  it("executes supported Rhino transforms via the live lease and refuses unrepresentable edits without dispatch",async()=>{
    const {session,store,calls}=harness(),owner=await session.ensure(()=>true);
    await owner!.controller.execute(session.current()!,{type:"box"});
    const dispatch=async(name:string,raw:string)=>{
      const view=store.getKernelReadProjectionV2()!,binding=bindKernelViewportV2(view,session.current);
      const pick=binding.resolve(view.caches[0],"face",0)!;
      return executeExactAppCommandV2(session,()=>true,name,raw,"mm",binding,{pick,intent:"body"},"fixture",()=>{},undefined,()=>"copy-b");
    };
    for (const [name, raw, type] of [
      ["Rotate3D","Angle=35 Center=0,0,0 Axis=1,2,3","rotate"],
      ["Scale","Factor=2 Center=0,0,0","scale_3d"],
      ["Scale1D","Factor=2 Center=0,0,0 Axis=0,1,0","scale_1d"],
      ["Scale2D","Factor=2 Center=0,0,0","scale_2d"],
      ["ScaleNU","Factors=1,2,3 Center=0,0,0","scale_3d"],
      ["Scale3D","Factors=1,2,3 Center=0,0,0","scale_3d"],
      ["Mirror","Point=0,0,0 Normal=0,1,0","mirror"],
      ["Copy","Delta=0,0,0","copy"],
    ]) {
      const revision=session.current()!.revision, before=calls.length;
      expect(await dispatch(name,raw)).toBe(true);
      expect(calls[before]).toMatchObject({op:"execute",expectedRevision:revision,command:{type,body:"body-a"}});
      expect(session.current()!.revision).toBe(revision+1);
    }
    const before=calls.length,revision=session.current()!.revision;
    expect(await dispatch("Copy","Delta=10mm,0,0")).toBe(true);
    expect(await dispatch("Mirror","Point=0,0,0 Normal=1,1,0")).toBe(true);
    expect(await dispatch("Scale1D","")).toBe(true);
    expect(calls).toHaveLength(before);
    expect(session.current()!.revision).toBe(revision);
    expect(store.getSnapshot().sceneMeshes).toHaveLength(0);
    expect(source).toContain('isExactToolbarArgumentCommandV2(parsed.spec.name)');
    expect(source).toContain('Scale3D(?=\\s|$)/i,"$1ScaleNU"');
  });
  it("queries STEP at the exact lease without committing or publishing new geometry",async()=>{
    const {session,store,calls}=harness(),owner=await session.ensure(()=>true);
    await owner!.controller.execute(session.current()!,{type:"box"});
    const before=store.getKernelReadProjectionV2();
    const step=await owner!.controller.queryStep(session.current()!,"body-a","ap242");
    expect(step).toMatchObject({kind:"step",revision:1,text:expect.stringMatching(/^ISO-10303-21;/)});
    expect(calls.map(q=>q.op)).toEqual(["open","read","execute","read","execute"]);
    expect(store.getKernelReadProjectionV2()).toBe(before);
  });
});


describe("App Save ownership",()=>{
  it("a live v2 document can save without a legacy v1 session",async()=>{
    const {session}=harness();
    const owner=await session.ensure(()=>true);
    expect(owner).toBeDefined();
    const lease=session.current()!;
    expect((await owner!.controller.execute(lease,{type:"box"})).kind).toBe("published");
    expect(session.locked()).toBe(true);
    expect(exactSaveBlockedByOwnerV2(session,true,false,false)).toBe(false);
    expect(exactSaveBlockedByOwnerV2(session,true,false,true)).toBe(true);
    expect(source).toContain("if(exactSaveBlockedByOwnerV2(exactV2,rustProjectLocked(),");
  });
  it("preserves the legacy v1 archive readiness and gesture guard",()=>{
    const {session}=harness();
    expect(exactSaveBlockedByOwnerV2(session,true,false,false)).toBe(true);
    expect(exactSaveBlockedByOwnerV2(session,true,true,true)).toBe(true);
    expect(exactSaveBlockedByOwnerV2(session,true,true,false)).toBe(false);
    expect(exactSaveBlockedByOwnerV2(session,false,false,false)).toBe(false);
  });
});


async function sketchPullHarness(beforePreview?:()=>Promise<void>){
  const h=harness(beforePreview),owned=await h.session.ensure(()=>true);
  await owned!.controller.execute(h.session.current()!,{type:"box"});
  const original=h.store.getKernelReadProjectionV2()!,view=bindKernelViewportV2(original,h.session.current);
  const pick=view.resolve(original.caches[0],"face",0)!, messages:string[]=[];
  let current=true;
  const arm=()=>armExactSketchPullV2(h.session,view,pick,()=>current,"p-gesture",(_kind,message)=>messages.push(message))!;
  return {...h,original,view,pick,messages,arm,stale:()=>{current=false;}};
}
describe("SketchUp P exact app lease",()=>{
  it("wires the true viewport and publishes only after the last painted receipt is confirmed",async()=>{
    const h=await sketchPullHarness(),gesture=h.arm(),receipt=(await gesture.preview(.25))!;
    expect(h.store.getKernelReadProjectionV2()).toBe(h.original);
    expect(h.session.active()?.controller.canSave()).toBe(false);
    expect(await gesture.confirm(receipt)).toBe(false);
    expect(gesture.markRendered({...receipt})).toBe(false);
    expect(gesture.markRendered(receipt)).toBe(true);
    expect(await gesture.confirm(receipt)).toBe(true);
    expect(gesture.closed).toBe(true);
    expect(await gesture.confirm(receipt)).toBe(false);
    expect(h.session.current()?.revision).toBe(2);
    expect(h.store.getSnapshot().sceneMeshes).toHaveLength(0);
    expect(h.messages).toEqual(["Exact Push/Pull complete."]);
    expect(h.calls.filter(record=>record.command).slice(1)).toMatchObject([
      {expectedRevision:1,command:{type:"preview",edit:{type:"push_pull",target:{body:"body-a",face:"face-a"},signed_distance:.25}}},
      {expectedRevision:1,command:{type:"commit_preview"}},
    ]);
    expect(source).toContain('registryScope:()=>exactV2.locked()?"exclusive":exactRegistry.current?.scope');
    expect(source).toContain("exactV2Target:(pick,current)=>armExactSketchPullV2");
    expect(source).toContain("if(exactSaveBlockedByOwnerV2(");
  });
  it("coalesces pending pointer samples and cleans up the newest draft on numeric invalidation",async()=>{
    let release!:()=>void,launched!:()=>void;
    const gate=new Promise<void>(resolve=>{release=resolve;}), entered=new Promise<void>(resolve=>{launched=resolve;});
    const h=await sketchPullHarness(()=>{launched();return gate;}),gesture=h.arm();
    const first=gesture.preview(.25);await entered;
    const stale=gesture.preview(.5),latest=gesture.preview(.75);release();
    expect(await first).toBeUndefined();expect(await stale).toBeUndefined();
    expect((await latest)?.distance).toBe(.75);
    const authored=h.calls.map(q=>q.command).filter(Boolean) as {type:string;edit?:{signed_distance:number}}[];
    expect(authored.filter(q=>q.type==="preview").map(q=>q.edit!.signed_distance)).toEqual([.25,.75]);
    await gesture.preview(null);
    expect(h.calls.slice(-1)[0]?.command).toMatchObject({type:"cancel_preview"});
    expect(h.store.getKernelReadProjectionV2()).toBe(h.original);
    expect(h.session.active()?.controller.canSave()).toBe(true);
  });
  it("quits and retires an unpainted preview; no forged or stale face can arm",async()=>{
    vi.useFakeTimers();
    try {
      const h=await sketchPullHarness();
      expect(armExactSketchPullV2(h.session,h.view,{...h.pick},()=>true,"forged",()=>{})).toBeUndefined();
      const gesture=h.arm(),receipt=(await gesture.preview(.25))!;
      h.stale();
      expect(gesture.markRendered(receipt)).toBe(false);
      await vi.advanceTimersByTimeAsync(3001);
      expect(gesture.closed).toBe(true);
      expect(h.calls.slice(-1)[0]?.command).toMatchObject({type:"cancel_preview"});
      expect(h.store.getKernelReadProjectionV2()).toBe(h.original);
    } finally {vi.useRealTimers();}
  });
});


describe("analytic Loft and exact STEP entrypoints",()=>{
  it("keeps explicit analytic Loft on the Rust lease, preserves multiline payload, and refuses bare exact Loft",async()=>{
    const {session,calls,store}=harness(),messages:string[]=[];
    const control=(z:number)=>({degree:1,knots:[0,0,1,1],controlPoints:[
      {position:[0,0,z],weight:1},{position:[2,0,z],weight:1},
    ]});
    const request={bodyId:"loft-1",sections:[control(0),control(4)]};
    const run=(raw:string)=>executeExactAppCommandV2(session,()=>true,"Loft",raw,"mm",undefined,undefined,"fixture",(_level,text)=>messages.push(text));
    expect(await run(JSON.stringify(request,null,2))).toBe(true);
    expect(calls[2]).toMatchObject({op:"loft_sections",expectedRevision:0,loft:request});
    expect(session.current()?.revision).toBe(1);
    expect(store.getSnapshot().sceneMeshes).toHaveLength(0);
    const before=calls.length;
    expect(await run("")).toBe(true);
    expect(await run("{broken")).toBe(true);
    expect(calls).toHaveLength(before);
    expect(messages).toContain("Exact Loft: published.");
    expect(source).toContain("isExactJsonCommandDraft(raw)?");
    expect(source).toContain(":parseRhinoMacro(raw);");
    const ordinary=harness();
    expect(await executeExactAppCommandV2(ordinary.session,()=>true,"Loft","","m",undefined,undefined,"fixture",()=>{})).toBe(false);
    expect(ordinary.calls).toEqual([]);
  });
  it("routes exact STEP toolbar to the command and leaves ordinary AP214 export in place",()=>{
    expect(source).toMatch(/stepExport=\{\{exact: exactV2\.locked\(\), run: \(\) => exactV2\.locked\(\)\s*\? runCommand\("ExportSTEP"\) : void doExport\("step"\)/);
    expect(workspaceMenuSource).toContain("onClick={stepExport.run}");
    expect(workspaceMenuSource).toContain("Export selected exact body as STEP AP242");
    expect(workspaceMenuSource).toContain("Export current geometry as STEP AP214");
    expect(source).not.toContain('STEP/IGES needs the desktop app');
  });
});


describe("minted exact subobject commands in App",()=>{
  it("dispatches only the selected exact face or edge under the live CAS; valid commands never touch meshes",async()=>{
    const {session,store,calls}=harness(),owner=await session.ensure(()=>true);
    await owner!.controller.execute(session.current()!,{type:"box"});
    const live=()=>{
      const view=store.getKernelReadProjectionV2()!,viewport=bindKernelViewportV2(view,session.current);
      return {...viewport,...bindExactSubobjectEditV2(viewport,session.current)};
    };
    const run=(name:string,raw:string,view:ReturnType<typeof live>,kind:"face"|"edge",minted=true,intent:"body"|"subObject"="subObject")=>{
      const pick=view.resolve(view.view.caches[0],kind,0)!;
      return executeExactAppCommandV2(session,()=>true,name,raw,"mm",view,{intent,pick:minted?pick:{...pick}},"fixture",()=>{});
    };
    const base=calls.length,first=live();
    expect(await run("MoveEdge","Delta=0,0,250mm",first,"face")).toBe(true);
    expect(await run("OffsetFace","Distance=250mm",first,"edge")).toBe(true);
    expect(await run("MoveEdge","Delta=0,0,250mm",first,"edge",false)).toBe(true);
    expect(await run("MoveEdge","Delta=0,0,250mm",first,"edge",true,"body")).toBe(true);
    expect(await run("MoveEdge","",first,"edge")).toBe(true);
    expect(calls).toHaveLength(base);
    expect(await run("OffsetFace","Distance=-250mm",first,"face")).toBe(true);
    expect(calls[base]).toMatchObject({expectedRevision:1,command:{type:"offset_face",target:{body:"body-a",face:"face-a"},signed_distance:-.25}});
    const fresh=live();
    expect(await run("MoveEdge","Delta=0,0,250mm",fresh,"edge")).toBe(true);
    expect(calls[base+2]).toMatchObject({expectedRevision:2,command:{type:"move_edge",target:{body:"body-a",edge:"edge-a"},local_displacement:{x:0,y:0,z:.25}}});
    expect(store.getSnapshot().sceneMeshes).toHaveLength(0);
    expect(await executeExactAppCommandV2(harness().session,()=>true,"MoveEdge","","m",undefined,undefined,"ordinary",()=>{})).toBe(false);
  });
  it("mints picks at the bound display resolver and forwards the owner-specific catalog to the command bar",()=>{
    expect(source).toContain("...binding,...bindExactSubobjectEditV2(binding,exactV2.current)");
    expect(source.match(/exactAuthority=\{exactV2\.locked\(\)\|\|interactionProfile===\"rhino\"&&exactEligible\(\)\}/g)).toHaveLength(2);
    expect(source).toContain('isExactCurveV2(name)&&(locked||viewportInteractionProfile()==="rhino"&&exactEligible())');
    expect(source).toContain('exactV2.locked()||!sketchup&&exactEligible()');
    expect(source).toContain('customAliases,catalog);');
    expect(commandBarSource).toContain("customAliases, catalog)");
  });
});


describe("read-only exact App body measurements",()=>{
  it("queries Rust for a selected whole body, keeps revision/history and refuses face or forged picks",async()=>{
    const {session,calls,store}=harness(),owner=await session.ensure(()=>true);
    await owner!.controller.execute(session.current()!,{type:"box"});
    const projection=store.getKernelReadProjectionV2()!,view=bindKernelViewportV2(projection,session.current);
    const pick=view.resolve(projection.caches[0],"face",0)!,body={pick,intent:"body" as const};
    const notes:string[]=[], before=calls.length;
    const dispatch=(name:string,selection:typeof body|{pick:typeof pick;intent:"subObject"})=>
      executeExactAppCommandV2(session,()=>true,name,"","m",view,selection,"fixture",(_level,text)=>notes.push(text),undefined,undefined,()=>selection);
    expect(await dispatch("Area",body)).toBe(true);
    expect(await dispatch("Volume",body)).toBe(true);
    expect(await dispatch("MassProperties",body)).toBe(true);
    expect(await dispatch("Area",{pick,intent:"subObject"})).toBe(true);
    expect(await dispatch("Volume",{pick:{...pick},intent:"body"})).toBe(true);
    expect(await dispatch("MassProperties",{pick,intent:"subObject"})).toBe(true);
    expect(await dispatch("MassProperties",{pick:{...pick},intent:"body"})).toBe(true);
    expect(notes).toContain("Exact Area: 52 m².");
    expect(notes).toContain("Exact Volume: 24 m³.");
    expect(notes).toContain("Exact MassProperties: area 52 m²; volume 24 m³; centroid (1 m, 1 m, 1 m); bounds (0 m, 0 m, 0 m) to (2 m, 3 m, 4 m).");
    expect(rhinoCommandCatalog({authority:"exactV2"}).map(x=>x.name)).toContain("MassProperties");
    expect(rhinoCommandCatalog().map(x=>x.name)).not.toContain("MassProperties");
    expect(calls.slice(before)).toMatchObject([
      {op:"execute",expectedRevision:1,command:{type:"mass_properties",entity:"body-a"}},
      {op:"execute",expectedRevision:1,command:{type:"mass_properties",entity:"body-a"}},
      {op:"execute",expectedRevision:1,command:{type:"mass_properties",entity:"body-a"}},
    ]);
    expect(calls).toHaveLength(before+3);
    expect(store.getKernelReadProjectionV2()).toBe(projection);
    expect(session.current()?.revision).toBe(1);
    expect(store.getSnapshot().sceneMeshes).toHaveLength(0);
    expect(source).toContain("()=>selectionV2.current,()=>curvePickRef.current))return;");
  });
  it("discards a delayed read if the user changes selection at the very same revision",async()=>{
    let release!:()=>void,launched!:()=>void;
    const entered=new Promise<void>(resolve=>{launched=resolve;}), gate=new Promise<void>(resolve=>{release=resolve;});
    const {session,store}=harness(undefined,()=>{launched();return gate;}),owner=await session.ensure(()=>true);
    await owner!.controller.execute(session.current()!,{type:"box"});
    const projection=store.getKernelReadProjectionV2()!,view=bindKernelViewportV2(projection,session.current);
    const pick=view.resolve(projection.caches[0],"face",0)!;
    const body={pick,intent:"body" as const}, notes:string[]=[];
    let live:typeof body|undefined=body;
    const reading=executeExactAppCommandV2(session,()=>true,"MassProperties","","m",view,body,"fixture",(_level,text)=>notes.push(text),undefined,undefined,()=>live);
    await entered;live=undefined;release();
    expect(await reading).toBe(true);
    expect(notes).toEqual(["MassProperties: selection or document changed; measure again."]);
    expect(store.getKernelReadProjectionV2()).toBe(projection);
    expect(session.current()?.revision).toBe(1);
  });
});

describe("exact Line and Split commands",()=>{
  it("does not send unavailable exact Bool commands to either Rust or legacy dispatch",async()=>{
    const {session,calls}=harness(),owner=await session.ensure(()=>true),messages:string[]=[];
    await owner!.controller.execute(session.current()!,{type:"box"});
    const n=calls.length;
    for(const name of ["BooleanUnion","BooleanDifference","BooleanIntersection","BooleanSplit"]){
      expect(await executeExactAppCommandV2(session,()=>true,name,"","m",undefined,undefined,"fixture",(_level,message)=>messages.push(message))).toBe(true);
    }
    expect(calls).toHaveLength(n);
    expect(messages).toHaveLength(4);
    expect(messages.every(m=>m.includes("No geometry changed."))).toBe(true);
    expect(source).toContain("isExplicitExactLineV2(name,raw)&&exactEligible()");
  });
  it("initializes a compatible empty document only for a valid explicit world Line",async()=>{
    const {session,calls}=harness();
    const run=(raw:string,eligible=()=>true)=>executeExactAppCommandV2(session,eligible,"Line",raw,"mm",undefined,undefined,"fixture",()=>{},undefined,()=>"line-a");
    expect(await run("From=0,0,0 To=0,0,0")).toBe(true);
    expect(await run("From=0,0,0 To=1000,0,0",()=>false)).toBe(true);
    expect(calls).toEqual([]);
    expect(await run("From=0,0,0 To=1000,0,0")).toBe(true);
    expect(calls.map(q=>q.op)).toEqual(["open","read","execute","read"]);
    expect(calls[2]).toMatchObject({expectedRevision:0,command:{type:"line",id:"line-a",start:{x:0,y:0,z:0},end:{x:1,y:0,z:0}}});
    expect(session.current()?.revision).toBe(1);
  });
  it("sends one SplitPlane only for a current minted whole body selection",async()=>{
    const {session,store,calls}=harness(),owner=await session.ensure(()=>true);
    await owner!.controller.execute(session.current()!,{type:"box"});
    const view=store.getKernelReadProjectionV2()!,binding=bindKernelViewportV2(view,session.current);
    const pick=binding.resolve(view.caches[0],"face",0)!,selection={pick,intent:"body" as const};
    let next=0;
    const run=(target:Parameters<typeof executeExactAppCommandV2>[6],read:()=>Parameters<typeof executeExactAppCommandV2>[6],raw="Point=2,0,0 Normal=1,0,0")=>
      executeExactAppCommandV2(session,()=>true,"Split",raw,"m",binding,target,"fixture",()=>{},undefined,()=>`fresh-${++next}`,read);
    const n=calls.length;
    expect(await run({pick,intent:"subObject"},()=>selection)).toBe(true);
    expect(await run(selection,()=>undefined)).toBe(true);
    expect(await run(selection,()=>selection,"Point=2,0,0 Normal=0,0,0")).toBe(true);
    expect(calls).toHaveLength(n);
    expect(await run(selection,()=>selection)).toBe(true);
    expect(calls.slice(n).map(q=>q.op)).toEqual(["execute","read"]);
    expect(calls[n]).toMatchObject({expectedRevision:1,command:{type:"split_plane",body:"body-a",local_plane:{origin:{x:2,y:0,z:0},normal:{x:1,y:0,z:0}}}});
    expect(await run(selection,()=>selection)).toBe(true);
    expect(calls).toHaveLength(n+2);
  });
});
