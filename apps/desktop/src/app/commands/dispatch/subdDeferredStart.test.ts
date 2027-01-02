import {afterEach,expect,it,vi} from "vitest";
import {createExactAppSessionV2} from "../../exactAppSessionV2";
import {DocumentStore} from "../../documentStore";
import {captureExactLayerCreationV2} from "../../exactLayerCreationV2";
import {createExactLineStartGateV2} from "../../exactLineAppToolV2";
import {createExactSubdToolV2,openBlankSubdLeaseV2} from "../../exactSubdToolV2";
import {resolveCommandInput} from "../../../rhino/commands";
import {setViewportInteractionProfile,viewportInteractionGeneration,viewportInteractionProfile} from "../../../rhino/interactionPreference";
import type {CameraPreset,InteractiveSessionState} from "../../../types/blueprint";
import {WORLD_FRONT_CPLANE,WORLD_TOP_CPLANE} from "../../../viewport/cplane";
import type {M2ToolPorts} from "../../m2ToolPortsV2";
import {runParsedCommandV2,type RunParsedCommandV2Ports} from "./runParsedCommandV2";

const names=["SubDPlane","SubDBox","SubDSphere","SubDCylinder"] as const;
const originalProfile=viewportInteractionProfile();
afterEach(()=>setViewportInteractionProfile(originalProfile));
const tick=()=>new Promise<void>(resolve=>setTimeout(resolve,0));
function fixture(profile:"rhino"|"sketchup"="rhino"){
  setViewportInteractionProfile(profile);
  let store=new DocumentStore("mm"),pane:CameraPreset="top",release!:()=>void,revision=0;
  const opening=new Promise<void>(resolve=>{release=resolve;});
  const host={get session(){return store.session;},get revision(){return store.revision;},
    getKernelReadProjectionV2:()=>store.getKernelReadProjectionV2(),
    bindKernelReadProjectionV2:(id:string,adoption?:object)=>store.bindKernelReadProjectionV2(id,adoption)};
  const send=vi.fn(async(input:string)=>{
    const {op,documentId}=JSON.parse(input),base_revision=revision;
    if(op==="execute")revision++;
    const result=op==="read"?{op,views:[],undoDepth:revision,redoDepth:0}:
      op==="execute"?{op,reply:{base_revision,revision,output:{kind:"edited",change:{upserted:[],removed:[]}}}}:{op};
    return {kind:"reply" as const,output:JSON.stringify({protocolVersion:2,documentId,revision,ok:true,result})};
  });
  const exactV2=createExactAppSessionV2(host,false,()=>({warmup:()=>opening,send,dispose(){}}),()=>"subd-test");
  const interactiveSessionRef={current:null as InteractiveSessionState|null},mode=()=>interactiveSessionRef.current!;
  const setArraySession=(s:InteractiveSessionState|null)=>{interactiveSessionRef.current=s;};
  const peek=vi.fn<M2ToolPorts["peek"]>(async lease=>({lease,bodies:[],curves:[],points:[]}));
  const execute=vi.fn<M2ToolPorts["execute"]>(async()=>({kind:"published"}));
  const paint=vi.fn<M2ToolPorts["paint"]>();
  const tool=createExactSubdToolV2({
    current:exactV2.current,session:()=>interactiveSessionRef.current,setSession:setArraySession,
    openSubdPrimitive:current=>openBlankSubdLeaseV2(exactV2,current),
    paint,clear:vi.fn(),selected:()=>[],mint:()=>"one-body",peek,execute,report:vi.fn(),
  },host.getKernelReadProjectionV2);
  const start=vi.fn(tool.start),cplaneRef={current:WORLD_TOP_CPLANE,version:0},options={current:{units:"mm"}};
  const ports={
    documentStore:host,exactV2,interactiveSessionRef,exactEligible:()=>true,setArraySession,
    rhinoOptionsRef:options,cplaneRef,readPane:()=>pane,
    log:vi.fn(),primitiveGate:createExactLineStartGateV2(),lineStartGate:createExactLineStartGateV2(),
    featurePicker:{cancel:vi.fn()},solidTool:{cancel:vi.fn()},exactSurface:{cancel:vi.fn()},exactCurveEdit:{start,cancel:tool.cancel},
    captureLayerCreation:()=>captureExactLayerCreationV2(()=>({
      session:host.session,workspaceRevision:host.revision,layerName:"Default",layerVersion:0,selectionVersion:0,
      owner:exactV2.active(),lease:exactV2.current(),view:host.getKernelReadProjectionV2(),
      phase:exactV2.active()?.controller.state().phase,revision:exactV2.active()?.controller.state().revision,defaultWritable:true,
    })),
  } as unknown as RunParsedCommandV2Ports;
  return {tool,mode,peek,paint,execute,start,send,exactV2,release,cplaneRef,options,setArraySession,
    setPane:(value:CameraPreset)=>{pane=value;},newDocument:()=>{store=new DocumentStore("mm");},
    run:(command:string)=>runParsedCommandV2(ports,resolveCommandInput(command)!),
    pick(point:[number,number,number],s=mode()){s?.exactCurveConstruction?.point(point,{session:s,generation:viewportInteractionGeneration(),pane});}};
}

it.each(names)("uses the actual %s stages for two points before the native owner is ready",async name=>{
  const f=fixture();
  await f.run(name);
  expect(f.mode().exactCurveConstruction).toBeDefined();
  expect(f.send).not.toHaveBeenCalled();
  f.pick([2,3,4]);f.pick([5,7,4]);
  const staged=f.mode();
  expect(staged.pickedPoints).toEqual([[2,3,4],[5,7,4]]);
  if(name==="SubDBox"||name==="SubDCylinder"){
    expect(staged.pickConstraint).toMatchObject({kind:"surface-distance",axis:[0,0,1]});
    expect(staged.canFinishWithEnter).toBe(false);
    await f.tool.finish(); // a real height is still required
  }
  expect(f.peek).not.toHaveBeenCalled();
  f.release();await tick();
  expect(f.mode()).toBe(staged);
  expect(f.exactV2.current()?.revision).toBe(0);
  expect(f.execute).not.toHaveBeenCalled();
});

it.each(["Center","Origin"] as const)("uses a typed %s and subsequent sphere radius point during warmup",async key=>{
  const f=fixture();await f.run("SubDSphere");
  f.mode().exactCurveConstruction!.text(key+"=2m,3m,4m");
  f.pick([5,7,4]);
  const staged=f.mode();
  expect(staged.pickedPoints).toEqual([[2,3,4],[5,7,4]]);
  f.release();await tick();
  expect(f.mode()).toBe(staged);
  expect(f.peek.mock.lastCall?.[1]).toMatchObject({op:{op:"sphere",radius:5}});
  expect(f.execute).not.toHaveBeenCalled();
});

it("honors the first valid Enter while a typed Centre and Radius are awaiting the owner",async()=>{
  const f=fixture();await f.run("SubDSphere");
  f.mode().exactCurveConstruction!.text("Center=1m,2m,3m");
  f.mode().exactCurveConstruction!.text("Radius=1200mm");
  expect(f.mode().canFinishWithEnter).toBe(true);
  const confirm=f.tool.finish();
  await f.tool.finish();
  expect(f.peek).not.toHaveBeenCalled();expect(f.execute).not.toHaveBeenCalled();
  f.release();await confirm;
  expect(f.peek).toHaveBeenCalledOnce();expect(f.execute).toHaveBeenCalledOnce();
  expect(f.execute).toHaveBeenCalledWith(f.exactV2.current(),expect.objectContaining({op:expect.objectContaining({op:"sphere",radius:1.2})}));
  expect(f.mode()).toBeNull();
});

it.each(names)("replays the current %s hover as soon as the native lease is ready",async name=>{
  const f=fixture();await f.run(name);
  const base:[number,number,number]=[2,3,4],corner:[number,number,number]=[5,7,4];
  const needsHeight=name==="SubDBox"||name==="SubDCylinder";
  f.pick(base);if(needsHeight)f.pick(corner);
  f.mode().exactCurveConstruction!.hover!(needsHeight?[5,7,2.5]:corner);
  expect(f.mode().canFinishWithEnter).toBe(false);
  await f.tool.finish(); // hover alone must never schedule a confirmation
  f.mode().exactCurveConstruction!.text("Flat=Yes");
  const staged=f.mode();
  expect(staged.pickedPoints).toEqual(needsHeight?[base,corner]:[base]);
  expect(f.peek).not.toHaveBeenCalled();
  f.release();await tick();
  expect(f.mode()).toBe(staged);
  expect(f.peek).toHaveBeenCalledOnce();
  const fields=name==="SubDSphere"?{op:"sphere",radius:5}:name==="SubDCylinder"?{op:"cylinder",radius:5,height:1.5}:
    name==="SubDBox"?{op:"box",width:3,depth:4,height:1.5}:{op:"plane",width:3,depth:4};
  expect(f.peek.mock.lastCall).toEqual([f.exactV2.current(),expect.objectContaining({op:expect.objectContaining({...fields,flat:true})}),expect.any(Function)]);
  expect(f.paint.mock.lastCall?.[0]).toEqual({lease:f.exactV2.current(),bodies:[],curves:[],points:[]});
  expect(f.execute).not.toHaveBeenCalled();
});

it.each(["invalid ray","zero height"] as const)("does not revive a pre-ready %s, and previews the next legal input",async reason=>{
  const f=fixture();await f.run("SubDBox");
  f.pick([2,3,4]);f.pick([5,7,4]);
  f.mode().exactCurveConstruction!.hover!([5,7,6]);
  if(reason==="invalid ray")f.mode().exactCurveConstruction!.hoverInvalid!();
  else f.mode().exactCurveConstruction!.hover!([5,7,4]);
  await f.tool.finish();
  f.release();await tick();
  expect(f.peek).not.toHaveBeenCalled();
  expect(f.paint.mock.lastCall?.[0]).toBeUndefined();
  expect(f.execute).not.toHaveBeenCalled();
  if(reason==="invalid ray")f.mode().exactCurveConstruction!.hover!([5,7,7]);
  else f.mode().exactCurveConstruction!.text("Height=-1500mm");
  await tick();
  expect(f.peek).toHaveBeenCalledOnce();
  expect(f.peek.mock.lastCall?.[1]).toMatchObject({op:{op:"box",height:reason==="invalid ray"?3:1.5}});
  expect(f.execute).not.toHaveBeenCalled();
});

it("does not paint a first native hover result that lost its ray after lease attachment",async()=>{
  const f=fixture();await f.run("SubDSphere");f.pick([2,3,4]);
  let reply!:()=>void;
  f.peek.mockImplementationOnce(lease=>new Promise(resolve=>{reply=()=>resolve({lease,bodies:[],curves:[],points:[]});}));
  f.mode().exactCurveConstruction!.hover!([3,3,4]);
  f.release();await tick();expect(f.peek).toHaveBeenCalledOnce();
  f.mode().exactCurveConstruction!.hoverInvalid!();
  reply();await tick();
  expect(f.paint.mock.lastCall?.[0]).toBeUndefined();
  await f.tool.finish();
  expect(f.execute).not.toHaveBeenCalled();
  f.mode().exactCurveConstruction!.hover!([5,3,4]);await tick();
  expect(f.peek.mock.lastCall?.[1]).toMatchObject({op:{op:"sphere",radius:3}});
  expect(f.paint.mock.lastCall?.[0]).toBeDefined();
});

it("uses the actual first picked pane for the cold SubDBox height constraint",async()=>{
  const f=fixture();await f.run("SubDBox");
  f.setPane("front");
  f.pick([2,0,3]);f.pick([5,0,7]);
  expect(f.mode().pickConstraint).toMatchObject({kind:"surface-distance",axis:[0,-1,0]});
  expect(f.mode().canFinishWithEnter).toBe(false);
  f.pick([5,-1.5,7]);
  f.release();await tick();
  const {yAxis}=WORLD_FRONT_CPLANE;
  expect(f.peek.mock.lastCall?.[1]).toMatchObject({op:{op:"box",height:1.5,placement:{y_axis:{x:yAxis[0],y:yAxis[1],z:yAxis[2]}}}});
});

it.each(names)("retains the existing native-owner %s path without another open",async name=>{
  const f=fixture();f.release();
  const owner=await f.exactV2.ensure(()=>true);
  await owner!.controller.execute(f.exactV2.current()!,{type:"line",id:"existing"});
  await f.run(name);f.pick([4,5,6]);
  expect(f.start).toHaveBeenCalledOnce();
  expect(f.mode().pickedPoints).toEqual([[4,5,6]]);
  expect(f.send.mock.calls.filter(([input])=>JSON.parse(input).op==="open")).toHaveLength(1);
});

it.each(["Escape","new document","plane revision","units","replaced picker","viewport profile"] as const)(
  "does not replay a ready SubD Enter after %s",async change=>{
    const f=fixture();await f.run("SubDSphere Center=1m,2m,3m Radius=1m");
    expect(f.mode().canFinishWithEnter).toBe(true);
    const finish=f.tool.finish(),replacement={...f.mode(),commandName:"Line"};
    switch(change){
      case "Escape":f.mode().exactDocumentCancel!();break;
      case "new document":f.newDocument();break;
      case "plane revision":f.cplaneRef.version++;break;
      case "units":f.options.current.units="m";break;
      case "replaced picker":f.setArraySession(replacement);break;
      case "viewport profile":setViewportInteractionProfile("sketchup");break;
    }
    f.release();await finish;
    expect(f.peek).not.toHaveBeenCalled();expect(f.execute).not.toHaveBeenCalled();
    expect(f.mode()).toBe(change==="replaced picker"?replacement:null);
  });

it.each(names)("uses real native %s stage/preview/commit on blank SketchUp before owner readiness",async name=>{
  const f=fixture("sketchup");await f.run(name);
  expect(f.mode().exactCurveConstruction).toBeDefined();
  expect(f.send).not.toHaveBeenCalled();
  f.pick([2,3,4]);f.pick([5,7,4]);
  if(name==="SubDBox"||name==="SubDCylinder")f.mode().exactCurveConstruction!.text("Height=2m");
  expect(f.mode().canFinishWithEnter).toBe(true);
  const confirm=f.tool.finish();
  expect(f.execute).not.toHaveBeenCalled();
  f.release();await confirm;
  expect(f.peek).toHaveBeenCalledOnce();expect(f.execute).toHaveBeenCalledOnce();
  expect(f.execute.mock.lastCall?.[1]).toMatchObject({type:"extra_subd_op"});
  expect(f.mode()).toBeNull();
  expect(viewportInteractionProfile()).toBe("sketchup");
});
