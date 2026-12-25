import {parseWorkbenchMacroV2} from "../app/parseWorkbenchMacroV2";
import {workbenchStepExportV2} from "../app/workbenchExportOptionsV2";
import {WorkspaceMenu} from "../app/WorkspaceMenu";
import {Children, isValidElement} from "react";
import {prepareExactAiActionV2} from "../ai/exactAiActionV2";
import { describe, expect, it, vi } from "vitest";
import { DocumentStore } from "../app/documentStore";
import { exactFrameFromCPlaneV2, isExactToolbarArgumentCommandV2, armExactSketchPullV2, exactSaveBlockedByOwnerV2, createExactAppSessionV2, executeExactAppCommandV2, prepareExactAppEditV2, runExactAppPrimitiveV2 } from "../app/exactAppSessionV2";
import { bindExactSubobjectEditV2 } from "../app/exactSubobjectEditV2";
import { bindKernelViewportV2 } from "../app/kernelViewportV2";
import { findCommandSpec, rhinoCommandCatalog, suggestCommands } from "../rhino/commands";
import { WORLD_FRONT_CPLANE, WORLD_TOP_CPLANE } from "../viewport/cplane";
import {createExactInteractionSelectionV2} from "../app/exactInteractionSelectionV2";
import {captureExactPreviewAuthorityV2,createExactInteractionRefV2} from "../app/exactPreviewAuthorityV2";

const placement={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
function harness(beforePreview?:()=>Promise<void>,beforeMeasure?:()=>Promise<void>,frame=placement){
  const store=new DocumentStore<null>("m"), calls:{op:string;command?:unknown;expectedRevision?:number}[]=[];
  let revision=0,disposed=false,generation=0;
  const session=createExactAppSessionV2(store,false,()=>({async send(input){
    const q=JSON.parse(input); calls.push(q);
    const start=revision;
    if(q.op==="loft_sections"||q.op==="execute"&&!["export_step","preview","cancel_preview","mass_properties"].includes(q.command?.type))revision++;
    if(q.command?.type==="preview")await beforePreview?.();
    if(q.command?.type==="mass_properties"||q.op==="inspect_mass_properties")await beforeMeasure?.();
    const views=revision ? [{entityId:"body-a",display:{kind:"body",status:"ready",placement:frame,
      positions:[[0,0,0],[1,0,0],[0,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2],
      edges:[[0,0,0],[1,0,0]],triangleFaceIds:["face-a"],edgeSegmentIds:["edge-a"]}}] : [];
    const result=q.op==="read"?{op:q.op,undoDepth:revision,redoDepth:0,views}:q.op==="inspect_mass_properties"?
      {op:q.op,entityId:q.entityId,volumeM3:24,areaM2:{method:"analytic_numeric",value:52},boundsM:{method:"analytic_numeric",minLo:[0,0,0],minHi:[0,0,0],maxLo:[2,3,4],maxHi:[2,3,4]}}:(q.op==="execute"||q.op==="loft_sections")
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
  it("arms bare Box synchronously and commits its final viewport placement only once",async()=>{
    const {session,calls,store}=harness();
    const arm=vi.fn<Parameters<typeof runExactAppPrimitiveV2>[0]["arm"]>();
    const pending=runExactAppPrimitiveV2({name:"Box",raw:"",units:"m",plane:WORLD_TOP_CPLANE,
      argsOnly:false,pickAllowed:true,canStart:()=>true,valid:()=>true,eligible:()=>true,
      operation:session,id:()=>"body-a",arm,report:vi.fn()});
    expect(arm).toHaveBeenCalledOnce();
    expect(calls).toHaveLength(0);
    const [submit,valid]=arm.mock.calls[0];
    const frame=exactFrameFromCPlaneV2({...WORLD_TOP_CPLANE,origin:[15,20,5]});
    const placement={intent:{kind:"Box" as const,anchor:"bottomCenter" as const,width:1,depth:2,height:4},frame};
    await pending; await submit(placement);
    expect(valid()).toBe(false);
    await submit(placement);
    expect(calls.map(q=>q.op)).toEqual(["open","read","execute","read"]);
    // The picked anchor is the bottom center; Rust receives the minimum local corner.
    expect(calls[2].command).toMatchObject({type:"box",placement:{origin:{x:14.5,y:19,z:5}}});
    expect(store.getSnapshot().sceneMeshes).toEqual([]);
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
  it("keeps a revision-zero native owner and rejects its active picker",async()=>{
    const {session}=harness(),owner=await session.ensure(()=>true);
    expect(owner).toBeTruthy();expect(session.current()?.revision).toBe(0);
    expect(session.locked()).toBe(false);
    expect(owner?.controller.canSave()).toBe(true);
    expect(exactSaveBlockedByOwnerV2(session,true,false,false)).toBe(false);
    expect(exactSaveBlockedByOwnerV2(session,false,false,true)).toBe(true);
  });
  it("a live v2 document can save without a legacy v1 session",async()=>{
    const {session}=harness();
    const owner=await session.ensure(()=>true);
    expect(owner).toBeDefined();
    const lease=session.current()!;
    expect((await owner!.controller.execute(lease,{type:"box"})).kind).toBe("published");
    expect(session.locked()).toBe(true);
    expect(exactSaveBlockedByOwnerV2(session,true,false,false)).toBe(false);
    expect(exactSaveBlockedByOwnerV2(session,true,false,true)).toBe(true);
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
  const selection=createExactInteractionSelectionV2(), plane=createExactInteractionRefV2(WORLD_TOP_CPLANE);
  const arm=()=>{
    const authority=captureExactPreviewAuthorityV2(()=>({selectionVersion:selection.version,planeVersion:plane.version}));
    return armExactSketchPullV2(h.session,view,pick,()=>current&&authority(),"p-gesture",(_kind,message)=>messages.push(message))!;
  };
  const changeAndRestore={
    selection(){const before=selection.get();selection.body(original,{intent:"subObject",pick});selection.clear();expect(selection.get()).toBe(before);},
    plane(){const before=plane.current;plane.current=WORLD_FRONT_CPLANE;plane.current=before;expect(plane.current).toBe(before);},
  };
  return {...h,original,view,pick,messages,arm,changeAndRestore,stale:()=>{current=false;}};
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
  });
  it.each(["selection","plane"] as const)("retires a painted draft even if %s changed and was restored at the same revision (N5)",async change=>{
    const h=await sketchPullHarness(), gesture=h.arm(), receipt=(await gesture.preview(.25))!;
    expect(gesture.markRendered(receipt)).toBe(true);
    h.changeAndRestore[change]();
    expect(h.session.current()?.revision).toBe(1);
    expect(await gesture.confirm(receipt)).toBe(false);
    await vi.waitFor(()=>expect(h.session.active()?.controller.canSave()).toBe(true));
    expect(h.calls.slice(-1)[0]?.command).toMatchObject({type:"cancel_preview"});
    expect(h.calls.some(row=>(row.command as {type?:string}|undefined)?.type==="commit_preview")).toBe(false);
    expect(h.store.getKernelReadProjectionV2()).toBe(h.original);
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
  it("reports the actual native preview refusal and allows the user to correct its distance",async()=>{
    const h=await sketchPullHarness(),controller=h.session.active()!.controller;
    const preview=vi.spyOn(controller,"previewEdit");
    preview.mockResolvedValueOnce({kind:"rejected",code:"geometryRejected",message:"The requested offset collapses the body."});
    const gesture=h.arm();
    expect(await gesture.preview(-100)).toBeUndefined();expect(gesture.closed).toBe(false);
    expect(gesture.failure).toBe("The requested offset collapses the body.");
    expect(h.messages[0]).toContain("The requested offset collapses the body.");
    expect(h.store.getKernelReadProjectionV2()).toBe(h.original);
    const result=(await gesture.preview(.25))!;
    expect(result).toBeDefined();expect(gesture.failure).toBeUndefined();
    expect(gesture.markRendered(result)).toBe(true);expect(await gesture.confirm(result)).toBe(true);
  });
  it("keeps a valid native edit pending across arbitrarily delayed actual rendering",async()=>{
    vi.useFakeTimers();
    try{
      const h=await sketchPullHarness(),gesture=h.arm(),receipt=(await gesture.preview(.6))!;
      expect(await gesture.confirm(receipt)).toBe(false);
      await vi.advanceTimersByTimeAsync(15000);
      expect(gesture.closed).toBe(false);
      expect(h.store.getKernelReadProjectionV2()).toBe(h.original);
      expect(gesture.markRendered(receipt)).toBe(true);
      expect(await gesture.confirm(receipt)).toBe(true);
      expect(h.session.current()?.revision).toBe(2);
      expect(h.calls.filter(r=>(r.command as {type?:string}|undefined)?.type==="commit_preview")).toHaveLength(1);
    }finally{vi.useRealTimers();}
  });
  it("parses a signed Distance option and explicit Extend mode without assuming partition Extrude for all faces",async()=>{
    const h=await sketchPullHarness(),selection={pick:h.pick,intent:"subObject" as const};
    expect(prepareExactAppEditV2("PushPull","Distance=600mm","m",h.view,selection))
      .toMatchObject({command:{type:"push_pull",target:{body:"body-a",face:"face-a"},signed_distance:.6}});
    expect(prepareExactAppEditV2("PushPull","Mode=Extend Distance=-250mm","m",h.view,selection))
      .toMatchObject({command:{type:"push_pull_with_mode",target:{body:"body-a",face:"face-a"},mode:"extend",signed_distance:-.25}});
    expect(prepareExactAppEditV2("PushPull","Distance=600mm Mode=Extrude","m",h.view,selection))
      .toMatchObject({command:{type:"push_pull_with_mode",target:{body:"body-a",face:"face-a"},mode:"extrude",signed_distance:.6}});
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
    const [draft]=parseWorkbenchMacroV2("Loft "+JSON.stringify(request,null,2));
    expect(await run(draft.slice("Loft ".length))).toBe(true);
    expect(calls[2]).toMatchObject({op:"loft_sections",expectedRevision:0,loft:request});
    expect(session.current()?.revision).toBe(1);
    expect(store.getSnapshot().sceneMeshes).toHaveLength(0);
    const before=calls.length;
    expect(await run("")).toBe(true);
    expect(await run("{broken")).toBe(true);
    expect(calls).toHaveLength(before);
    expect(messages).toContain("Exact Loft: published.");
    const ordinary=harness();
    expect(await executeExactAppCommandV2(ordinary.session,()=>true,"Loft","","m",undefined,undefined,"fixture",()=>{})).toBe(false);
    expect(ordinary.calls).toEqual([]);
  });
  it("the STEP control displays its render-time format, but uses the active owner if the document changes before click",()=>{
    let locked=true;
    const exact=vi.fn(), ordinary=vi.fn();
    function button(){
      const menu=WorkspaceMenu({language:"en",layoutMode:"viewport",runtime:{isTauri:false,status:"ready"},
        onRunCommand:vi.fn(),chooseWorkspaceLayout:vi.fn(),stepExport:workbenchStepExportV2(()=>locked,exact,ordinary)});
      const children=Children.toArray(menu.props.rightSlot.props.children);
      const result=children.find(item=>isValidElement(item) && item.type==="button");
      if(!isValidElement<{title:string;onClick:()=>void}>(result))throw Error("STEP action is missing");
      return result.props;
    }
    const exactButton=button();
    expect(exactButton.title).toContain("AP242");
    locked=false; exactButton.onClick();
    const ordinaryButton=button();
    expect(ordinaryButton.title).toContain("AP214");
    locked=true; ordinaryButton.onClick();
    expect(exact).toHaveBeenCalledOnce();expect(ordinary).toHaveBeenCalledOnce();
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
  it("resolves exact-only aliases and suggestions only with the current exact catalog",()=>{
    const exact={authority:"exactV2"} as const, aliases={measurebody:"MassProperties"};
    expect(findCommandSpec("measurebody",aliases)).toBeNull();
    expect(findCommandSpec("measurebody",aliases,exact)?.name).toBe("MassProperties");
    expect(suggestCommands("MassProp",8,aliases,exact).map(spec=>spec.name)).toContain("MassProperties");
    expect(suggestCommands("MassProp",8,aliases).map(spec=>spec.name)).not.toContain("MassProperties");
    expect(isExactToolbarArgumentCommandV2("ScaleNU")).toBe(true);
    expect(isExactToolbarArgumentCommandV2("Scale3D")).toBe(true);
    expect(isExactToolbarArgumentCommandV2("Split")).toBe(false);
    expect(isExactToolbarArgumentCommandV2("MassProperties")).toBe(false);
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
      {op:"inspect_mass_properties",expectedRevision:1,entityId:"body-a"},
      {op:"inspect_mass_properties",expectedRevision:1,entityId:"body-a"},
      {op:"inspect_mass_properties",expectedRevision:1,entityId:"body-a"},
      {op:"execute",expectedRevision:1,command:{type:"mass_properties",entity:"body-a"}},
    ]);
    expect(calls).toHaveLength(before+4);
    expect(store.getKernelReadProjectionV2()).toBe(projection);
    expect(session.current()?.revision).toBe(1);
    expect(store.getSnapshot().sceneMeshes).toHaveLength(0);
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

describe("exact sub-grip app authoring",()=>{
  it.each(["edge","offset","pull"] as const)("previews %s under a bound topology ID; rotated placement and revision survive until rendered commit",async(mode)=>{
    const h=harness(undefined,undefined,{origin:{x:10,y:20,z:30},x_axis:{x:0,y:1,z:0},y_axis:{x:-1,y:0,z:0},normal:{x:0,y:0,z:1}});
    const owner=await h.session.ensure(()=>true);await owner!.controller.execute(h.session.current()!,{type:"box"});
    const original=h.store.getKernelReadProjectionV2()!,base=bindKernelViewportV2(original,h.session.current);
    const view={...base,...bindExactSubobjectEditV2(base,h.session.current)},kind=mode==="edge"?"edge":"face";
    const pick=view.resolve(original.caches[0],kind,0)!;
    const arm=(p=pick)=>armExactSketchPullV2(h.session,view,p,()=>true,"grip",()=>{},{mode,axis:mode==="edge"?[1,0,0]:[0,0,1]});
    expect(arm({...pick})).toBeUndefined();
    const drag=arm()!,shown=(await drag.preview(.625))!;
    expect(h.store.getKernelReadProjectionV2()).toBe(original);
    expect(await drag.confirm(shown)).toBe(false);expect(drag.markRendered(shown)).toBe(true);
    expect(await drag.confirm(shown)).toBe(true);expect(await drag.confirm(shown)).toBe(false);
    expect(h.calls.find(c=>(c.command as {type?:string})?.type==="preview")?.command).toMatchObject({edit:mode==="edge"?
      {type:"move_edge",target:{body:"body-a",edge:"edge-a"},local_displacement:{x:0,y:-.625,z:0}}:
      {type:mode==="offset"?"offset_face":"push_pull",target:{body:"body-a",face:"face-a"},signed_distance:.625}});
    expect(h.session.current()?.revision).toBe(2);expect(h.store.getSnapshot().sceneMeshes).toEqual([]);
  });
  it("previews sub_move on an edge as a generic world transform_subobject and commits after painted receipt",async()=>{
    const h=harness(undefined,undefined,{origin:{x:10,y:20,z:30},x_axis:{x:0,y:1,z:0},y_axis:{x:-1,y:0,z:0},normal:{x:0,y:0,z:1}});
    const owner=await h.session.ensure(()=>true);await owner!.controller.execute(h.session.current()!,{type:"box"});
    const original=h.store.getKernelReadProjectionV2()!,base=bindKernelViewportV2(original,h.session.current);
    const view={...base,...bindExactSubobjectEditV2(base,h.session.current)};
    const pick=view.resolve(original.caches[0],"edge",0)!;
    const axis=[1,0,0] as const;
    const drag=armExactSketchPullV2(h.session,view,pick,()=>true,"grip",()=>{},{mode:"sub_move",axis})!;
    expect(drag).toBeDefined();
    const shown=(await drag.preview(.625))!;
    expect(shown).toBeDefined();
    expect(h.calls.find(c=>(c.command as {type?:string})?.type==="preview")?.command).toMatchObject({
      type:"preview",
      edit:{type:"transform_subobject",target:{kind:"edge",body:"body-a",edge:"edge-a"},
        transform:{kind:"move",world_displacement:{x:.625,y:0,z:0}}},
    });
    expect(h.store.getKernelReadProjectionV2()).toBe(original);
    expect(await drag.confirm(shown)).toBe(false);
    expect(drag.markRendered(shown)).toBe(true);
    expect(await drag.confirm(shown)).toBe(true);
    expect(await drag.confirm(shown)).toBe(false);
    expect(h.session.current()?.revision).toBe(2);
    expect(h.store.getSnapshot().sceneMeshes).toEqual([]);
  });
});
