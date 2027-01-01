import {expect,it,vi} from "vitest";
import type {MeasurementUnit} from "../core/measurement";
import {bindKernelViewportV2} from "./kernelViewportV2";
import {createExactArrayDraftV2} from "./exactArrayDraftV2";
import type {ExactOutputsPreviewV2} from "../viewport/exactOutputsPreviewSceneV2";
import type {ExactAuthoringLeaseV2,ExactPreviewOutputV2} from "./exactAuthoringV2";
import {applyExactArrayOutcomeV2,parseExactLinearArrayInlineV2,parseExactPolarArrayOptionsV2,startExactArrayV2,type ExactPolarArrayOptionsV2} from "./exactArrayToolV2";
import type {KernelCurveRenderCacheV2,KernelReadProjectionV2,KernelRenderCacheV2} from "./kernelReadProjectionV2";
import type {createExactAppSessionV2} from "./exactAppSessionV2";
import type {createExactInteractionSelectionV2} from "./exactInteractionSelectionV2";
import {applyInteractivePoint,applyInteractiveTextInput,computeInteractivePreview,finishInteractiveSession} from "../rhino/interactive";
import {cplaneFromPoints,WORLD_FRONT_CPLANE,WORLD_TOP_CPLANE} from "../viewport/cplane";
import type {InteractiveSessionState as State} from "../types/blueprint";

type Selection=ReturnType<ReturnType<typeof createExactInteractionSelectionV2>["get"]>;
const lease={documentId:"array",revision:7};
const cache:KernelRenderCacheV2={bodyId:"solid",placement:{
  origin:{x:10,y:20,z:30},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}},
  positions:[[0,0,0],[1,0,0],[0,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2],
  edges:[[0,0,0],[1,0,0]],triangleFaceIds:["top"],edgeSegmentIds:["edge"],
};
const surface:KernelRenderCacheV2={...cache,bodyId:"open-plane"};
const curve:KernelCurveRenderCacheV2={entityId:"line",representation:"line",placement:cache.placement,
  positions:[[2,3,1],[5,2,1]]};
const view:KernelReadProjectionV2={...lease,caches:[cache,surface],curveCaches:[curve],
  unavailable:[],undoDepth:0,redoDepth:0};
const click=(s:State,p:[number,number,number])=>applyInteractivePoint(s,p,"Default",[]).session!;
const textOutcome=(s:State,value:string)=>applyInteractiveTextInput(s,value,[0,0,0],"Default",[]);
const text=(s:State,value:string)=>textOutcome(s,value).session!;
const setup=(name:"Array"|"ArrayLinear"|"ArrayPolar",selected=true,plane=WORLD_TOP_CPLANE,useNativePreview=false,withPoint=false,inlineLinear?:{count:number;step?:[number,number,number]},inlinePolar?:ExactPolarArrayOptionsV2,customView?:KernelReadProjectionV2,instances?:string[])=>{
  const point={entityId:"point",point:{x:4,y:6,z:1}};
  const sourceView=customView??(withPoint?{...view,pointCaches:[point]}:view);
  const binding=bindKernelViewportV2(sourceView,()=>lease);
  const linePick={...lease,kind:"curve" as const,entityId:"line"};
  binding.mintCurveAuthority(linePick,()=>true);
  const pointPick={...lease,kind:"point" as const,entityId:point.entityId};
  if(withPoint)binding.mintPointAuthority(pointPick,()=>true);
  const original:Selection={view:sourceView,group:{bodies:sourceView.caches.map(c=>binding.resolveBody(c)!),
    curves:sourceView.curveCaches?.length?[linePick]:[],...(withPoint?{points:[pointPick]}:{})},
    ...(instances?.length?{drawingOccurrences:instances}:{})};
  let selection=selected?original:{};
  type Receipt = {kind:"published";revision:number} | {kind:"rejected";code:string;message:string};
  const execute=vi.fn(async (_lease:unknown,_packet:unknown):Promise<Receipt>=>({kind:"published",revision:8}));
  let overlay:ExactOutputsPreviewV2|undefined,selectionVersion=0,planeVersion=0,units:MeasurementUnit="m";
  const previewOutputs=vi.fn(async (p:ExactAuthoringLeaseV2,owner:string,outputs:readonly ExactPreviewOutputV2[],_command:unknown)=>
    ({kind:"preview" as const,lease:{...p,owner,generation:1,outputs},revision:p.revision,projection:view}));
  const commitPreviewOutputs=vi.fn(async()=>({kind:"published" as const,revision:8}));
  const cancelPreviewOutputs=vi.fn(async()=>({kind:"unchanged" as const,revision:7}));
  const markPreviewOutputsRendered=vi.fn(()=>true);
  const bridge={controller:{canSave:()=>true,execute,previewOutputs,commitPreviewOutputs,cancelPreviewOutputs,markPreviewOutputsRendered}};
  const owner={active:()=>bridge,current:()=>lease} as unknown as ReturnType<typeof createExactAppSessionV2>;
  const report=vi.fn();
  const draft=useNativePreview?createExactArrayDraftV2(v=>overlay=v,report):undefined;
  return {session:startExactArrayV2(name,binding,()=>selection,owner,()=>plane,report,{draft,inlineLinear,inlinePolar,Axis:inlinePolar?.Axis,
    readAuthority:()=>({selectionVersion,planeVersion}),readUnits:()=>units,mintOwner:()=>"command-owner"}).session!,
    select:(value=original)=>{selection=value;selectionVersion++;draft?.invalidate();},
    bumpPlane:()=>{planeVersion++;draft?.invalidate();},changeUnits:()=>{units="mm";},execute,report,previewOutputs,
    commitPreviewOutputs,cancelPreviewOutputs,overlay:()=>overlay};
};

const xyz=(x:number,y:number,z:number)=>({x,y,z});
const ghosts=(s:State,hover:[number,number,number])=>computeInteractivePreview(s,hover,[]);
function expectOneBatch(context:ReturnType<typeof setup>, copies:number, pattern:unknown) {
  expect(context.execute).toHaveBeenCalledTimes(1);
  expect(context.execute).toHaveBeenCalledWith(lease,{
    type:"array_batch", targets:[
      {kind:"entity",id:"solid"},{kind:"entity",id:"open-plane"},{kind:"entity",id:"line"},
    ],pattern,outputs:Array.from({length:copies*3},()=>({
      kind:"entity",entity_id:expect.any(String),object_id:null,
    })),
  });
  const packet=context.execute.mock.calls[0]![1] as {outputs:{entity_id:string}[]};
  expect(new Set(packet.outputs.map(o=>o.entity_id)).size).toBe(copies*3);
}

it("authenticates postselection, ghosts mixed linear copies and submits one native batch only after confirmation",()=>{
  const context=setup("ArrayLinear",false);
  let s=context.session;
  expect(finishInteractiveSession(s,"Default").session).toBe(s);
  context.select();
  s=finishInteractiveSession(s,"Default").session!;
  s=click(text(s,"3"),[1,2,5]);
  const preview=ghosts(s,[2,4,8]);
  expect(preview.meshes.map(m=>m.positions[0])).toEqual([[11,22,33],[11,22,33],[12,24,36],[12,24,36]]);
  expect(preview.curves.map(c=>c.points[0])).toEqual([xyz(13,25,34),xyz(14,27,37)]);
  s=click(s,[2,4,8]);
  expect(context.execute).not.toHaveBeenCalled();
  const ready=finishInteractiveSession(s,"Default");
  applyExactArrayOutcomeV2(s.exactArray!,ready);
  applyExactArrayOutcomeV2(s.exactArray!,ready);
  expectOneBatch(context,2,{kind:"linear",world_step:xyz(1,2,3),copies:2});
});

it("previews rectangular spacings and sends native inclusive counts and world step vectors",()=>{
  const context=setup("Array");
  let s=["2","2","2"].reduce(text,context.session);
  s=click(s,[3,5,0]);
  expect(ghosts(s,[-1,10,0]).dimensionLabel).toContain("X -4 m · Y 5 m");
  s=click(s,[-1,10,0]);
  expect(ghosts(s,[3,5,-2]).dimensionLabel).toContain("Z -2 m");
  s=text(s,"ZSpacing=-2m");
  const preview=ghosts(s,[100,100,0]);
  expect(preview.meshes).toHaveLength(14);
  expect(preview.curves.map(c=>c.points[0])).toContainEqual(xyz(8,28,29));
  expect(context.execute).not.toHaveBeenCalled();
  applyExactArrayOutcomeV2(s.exactArray!,finishInteractiveSession(s,"Default"));
  expectOneBatch(context,7,{kind:"rectangular",counts:[2,2,2],world_steps:[xyz(-4,0,0),xyz(0,5,0),xyz(0,0,-2)]});
});

it("refuses stale selection without leaving previews or sending a command",()=>{
  const context=setup("Array");
  let s=["2","2","1"].reduce(text,context.session);
  s=click(click(s,[0,0,0]),[4,5,0]);
  expect(ghosts(s,[100,100,0]).meshes).toHaveLength(6);
  context.select({});
  expect(ghosts(s,[0,0,0]).meshes).toEqual([]);
  const stale=finishInteractiveSession(s,"Default");
  expect(stale.status).toBe("cancel");
  expect(stale.logMessage).toMatch(/Selection, revision/);
  applyExactArrayOutcomeV2(s.exactArray!,stale);
  expect(context.execute).not.toHaveBeenCalled();
});

it("keeps the center, count, angle and confirmation steps separate and rotates mixed copies",()=>{
  const context=setup("ArrayPolar");
  const center=click(context.session,[10,20,30]);
  const count=text(center,"4");
  const preview=text(count,"360");
  expect(context.execute).not.toHaveBeenCalled();
  expect(ghosts(preview,[15,20,30]).curves).toHaveLength(3);
  const rotated=ghosts(preview,[15,20,30]).curves[0]!.points[0]!;
  expect(rotated.x).toBeCloseTo(7);
  expect(rotated.y).toBeCloseTo(22);
  expect(rotated.z).toBeCloseTo(31);
  applyExactArrayOutcomeV2(preview.exactArray!,finishInteractiveSession(preview,"Default"));
  expectOneBatch(context,3,{kind:"polar",world_pivot:xyz(10,20,30),world_axis:xyz(0,0,1),quarter_turn_step:1,copies:3});
});

it("allows a deliberate non-quarter native polar array with a display guide, never inaccurate authored ghosts",()=>{
  const context=setup("ArrayPolar");
  const count=text(click(context.session,[0,0,0]),"3");
  const ready=textOutcome(count,"360");
  expect(ready.status).toBe("continue");
  applyExactArrayOutcomeV2(count.exactArray!,ready);
  expect(context.report).toHaveBeenCalledWith("info",expect.stringMatching(/guide only, 6 planned native copies/));
  expect(context.execute).not.toHaveBeenCalled();
  const confirm=finishInteractiveSession(ready.session!,"Default");
  expect(confirm.status).toBe("commit");
  applyExactArrayOutcomeV2(count.exactArray!,confirm);
  expectOneBatch(context,2,{kind:"polar_angle",world_pivot:xyz(0,0,0),world_axis:xyz(0,0,1),radians_step:2*Math.PI/3,copies:2});
});

it("uses the active CPlane's signed normal for polar stations",()=>{
  const context=setup("ArrayPolar",true,WORLD_FRONT_CPLANE);
  const ready=text(text(click(context.session,[1,2,3]),"2"),"90");
  applyExactArrayOutcomeV2(ready.exactArray!,finishInteractiveSession(ready,"Default"));
  expectOneBatch(context,1,{kind:"polar",world_pivot:xyz(1,2,3),world_axis:xyz(0,-1,0),quarter_turn_step:1,copies:1});
});

it("surfaces the exact kernel refusal without retrying through the legacy path",async()=>{
  const context=setup("Array");
  context.execute.mockResolvedValueOnce({kind:"rejected",code:"geometryRejected",
    message:"batch array: active rectangular steps must be exactly orthogonal"});
  const s=click(click(["2","2","1"].reduce(text,context.session),[0,0,0]),[4,5,0]);
  applyExactArrayOutcomeV2(s.exactArray!,finishInteractiveSession(s,"Default"));
  await Promise.resolve();
  expect(context.report).toHaveBeenCalledWith("error",expect.stringMatching(/exactly orthogonal/));
  expect(context.execute).toHaveBeenCalledTimes(1);
});

const flush=async()=>{for(let i=0;i<10;i++)await Promise.resolve();};
it("routes final exact ArrayLinear mouse picks to a real draft before accepting Enter",async()=>{
  const p=setup("ArrayLinear",true,WORLD_TOP_CPLANE,true);
  const one=click(text(p.session,"3"),[1,2,5]);
  const second=applyInteractivePoint(one,[2,4,8],"Default",[]);
  applyExactArrayOutcomeV2(one.exactArray!,second);
  await flush();
  expect(p.previewOutputs).toHaveBeenCalledTimes(1);
  expect(p.previewOutputs.mock.calls[0][2].map(o=>o.kind)).toEqual(["body","body","curve","body","body","curve"]);
  expect(p.previewOutputs.mock.calls[0][3]).toMatchObject({type:"array_batch",
    pattern:{kind:"linear",world_step:{x:1,y:2,z:3},copies:2}});
  expect(ghosts(second.session!,[2,4,8]).meshes).toEqual([]);
  expect(p.execute).not.toHaveBeenCalled();
  applyExactArrayOutcomeV2(one.exactArray!,finishInteractiveSession(second.session!,"Default"));
  await flush();expect(p.commitPreviewOutputs).not.toHaveBeenCalled();
  const native=p.overlay()!;
  native.rendered(native.lease.outputs.map(o=>o.id),native.projection);
  await flush();
  expect(p.commitPreviewOutputs).not.toHaveBeenCalled();
  applyExactArrayOutcomeV2(one.exactArray!,finishInteractiveSession(second.session!,"Default"));
  await flush();
  expect(p.commitPreviewOutputs).toHaveBeenCalledTimes(1);
  expect(p.previewOutputs).toHaveBeenCalledTimes(1);
  expect(p.execute).not.toHaveBeenCalled();
});

it("requests actual point output rows and respects the native 256-output cap",async()=>{
  const p=setup("ArrayLinear",true,WORLD_TOP_CPLANE,true,true);
  expect(p.session.exactArray?.maxItems).toBe(1025); // actual native output capacity
  expect(p.session.exactArray?.previewMaxItems).toBe(65); // native 256-output preview only
  const one=click(text(p.session,"3"),[1,2,5]);
  applyExactArrayOutcomeV2(one.exactArray!,applyInteractivePoint(one,[2,4,8],"Default",[]));
  await flush();
  expect(p.previewOutputs.mock.calls[0][2].map(o=>o.kind)).toEqual(
    ["body","body","curve","point","body","body","curve","point"]);
  expect(p.execute).not.toHaveBeenCalled();
});

it("cancels the staged ArrayLinear on a workplane version advance even if its object reference is unchanged",async()=>{
  const p=setup("ArrayLinear",true,WORLD_TOP_CPLANE,true);
  const one=click(text(p.session,"3"),[1,2,5]);
  const second=applyInteractivePoint(one,[2,4,8],"Default",[]);
  applyExactArrayOutcomeV2(one.exactArray!,second);
  await flush();expect(p.overlay()).toBeDefined();
  p.bumpPlane();
  await flush();
  expect(p.cancelPreviewOutputs).toHaveBeenCalledTimes(1);
  applyExactArrayOutcomeV2(one.exactArray!,finishInteractiveSession(second.session!,"Default"));
  expect(p.commitPreviewOutputs).not.toHaveBeenCalled();
  expect(p.execute).not.toHaveBeenCalled();
});

it("stages the exact rectangular pattern after the last Z spacing input and before Enter",async()=>{
  const p=setup("Array",true,WORLD_TOP_CPLANE,true);
  const counts=["2","2","2"].reduce(text,p.session);
  const base=click(click(counts,[0,0,0]),[4,5,0]);
  const ready=textOutcome(base,"ZSpacing=3m");
  applyExactArrayOutcomeV2(base.exactArray!,ready);
  await flush();
  expect(p.previewOutputs.mock.calls[0][3]).toMatchObject({pattern:{kind:"rectangular",counts:[2,2,2],
    world_steps:[xyz(4,0,0),xyz(0,5,0),xyz(0,0,3)]}});
  expect(p.previewOutputs.mock.calls[0][2]).toHaveLength(21);
  expect(p.commitPreviewOutputs).not.toHaveBeenCalled();
});

it("stages the exact polar pattern after fill angle input and cancels on Escape",async()=>{
  const p=setup("ArrayPolar",true,WORLD_TOP_CPLANE,true);
  const count=text(click(p.session,[1,2,3]),"4");
  const ready=textOutcome(count,"360");
  applyExactArrayOutcomeV2(count.exactArray!,ready);
  await flush();
  expect(p.previewOutputs.mock.calls[0][3]).toMatchObject({pattern:{kind:"polar",world_pivot:xyz(1,2,3),
    world_axis:xyz(0,0,1),quarter_turn_step:1,copies:3}});
  ready.session?.exactDocumentCancel?.();
  await flush();
  expect(p.cancelPreviewOutputs).toHaveBeenCalledTimes(1);
  expect(p.commitPreviewOutputs).not.toHaveBeenCalled();
});


it("stages an explicit world step once, never commits before confirmation plus complete native paint",async()=>{
  const p=setup("ArrayLinear",true,WORLD_TOP_CPLANE,true,false,{count:3,step:[0,8,0]});
  await flush();expect(p.previewOutputs).toHaveBeenCalledTimes(1);
  expect(p.previewOutputs.mock.calls[0][3]).toMatchObject({type:"array_batch",pattern:{kind:"linear",world_step:xyz(0,8,0),copies:2}});
  expect(p.session.canFinishWithEnter).toBe(true);
  expect(p.execute).not.toHaveBeenCalled();expect(p.commitPreviewOutputs).not.toHaveBeenCalled();
  const early=finishInteractiveSession(p.session,"Default");
  expect(early.status).toBe("continue");expect(early.session).toBe(p.session);
  applyExactArrayOutcomeV2(p.session.exactArray!,early);await flush();
  expect(p.commitPreviewOutputs).not.toHaveBeenCalled();
  const overlay=p.overlay()!;
  overlay.rendered(overlay.lease.outputs.map(o=>o.id),overlay.projection);await flush();
  expect(p.commitPreviewOutputs).not.toHaveBeenCalled();
  applyExactArrayOutcomeV2(p.session.exactArray!,finishInteractiveSession(p.session,"Default"));await flush();
  expect(p.commitPreviewOutputs).toHaveBeenCalledTimes(1);expect(p.previewOutputs).toHaveBeenCalledTimes(1);
  expect(p.execute).not.toHaveBeenCalled();
});
it("preserves actual two picks for an explicit count without a vector",async()=>{
  const p=setup("ArrayLinear",true,WORLD_TOP_CPLANE,true,false,{count:3});
  await flush();expect(p.previewOutputs).not.toHaveBeenCalled();expect(p.session.pickedPoints).toEqual([]);
  expect(p.session.prompt).toContain("First reference point");
  const a=click(p.session,[1,2,3]);const next=applyInteractivePoint(a,[1,10,3],"Default",[]);
  applyExactArrayOutcomeV2(a.exactArray!,next);await flush();
  expect(p.previewOutputs.mock.calls[0][3]).toMatchObject({pattern:{kind:"linear",world_step:xyz(0,8,0),copies:2}});
  expect(p.commitPreviewOutputs).not.toHaveBeenCalled();
});
it("allows valid inline guide arrays without a native preview; rejects only real output capacity",async()=>{
  for(const [count,native] of [[3,false],[1000,true]] as const){
    const p=setup("ArrayLinear",true,WORLD_TOP_CPLANE,native,false,{count,step:[0,8,0]});
    expect(p.session.prompt).toMatch(/guide only/);
    await flush();expect(p.previewOutputs).not.toHaveBeenCalled();expect(p.execute).not.toHaveBeenCalled();
    applyExactArrayOutcomeV2(p.session.exactArray!,finishInteractiveSession(p.session,"Default"));
    await flush();
    expectOneBatch(p,count-1,{kind:"linear",world_step:xyz(0,8,0),copies:count-1});
  }
  const oversized=setup("ArrayLinear",true,WORLD_TOP_CPLANE,true,false,{count:1367,step:[0,8,0]});
  expect(oversized.session).toBeNull();expect(oversized.execute).not.toHaveBeenCalled();
});

it("validates the existing ArrayLinear Count/Number and unit-bearing Step options",()=>{
  expect(parseExactLinearArrayInlineV2("","m")).toBeUndefined();
  expect(parseExactLinearArrayInlineV2("Number=3 Step=1000,2m,-250mm","mm")).toEqual({count:3,step:[1,2,-.25]});
  expect(parseExactLinearArrayInlineV2("Count=2","m")).toEqual({count:2});
  expect(parseExactLinearArrayInlineV2("Count=4097","m")).toEqual({count:4097});
  for(const v of ["Count=0","Count=4098","Count=2 Count=3","Count=2 Number=2","Step=1,0,0","Count=2 Step=0,0,0","Count=3 Step=1e308,0,0","Count=2 Step=1bad,0,0","Count=2 Step=1,0","Count=2 Unknown=5"])
    expect(typeof parseExactLinearArrayInlineV2(v,"m")).toBe("string");
});

it("never queues early inline confirmation and closes a refused or stale inline preview",async()=>{
  const refused=setup("ArrayLinear",true,WORLD_TOP_CPLANE,true,false,{count:3,step:[0,8,0]});
  refused.previewOutputs.mockRejectedValueOnce(Error("test native refusal"));
  await flush();
  const end=finishInteractiveSession(refused.session,"Default");expect(end.status).toBe("cancel");
  applyExactArrayOutcomeV2(refused.session.exactArray!,end);await flush();
  expect(refused.commitPreviewOutputs).not.toHaveBeenCalled();expect(refused.execute).not.toHaveBeenCalled();
  const stale=setup("ArrayLinear",true,WORLD_TOP_CPLANE,true,false,{count:3,step:[0,8,0]});
  await flush();expect(stale.overlay()).toBeDefined();stale.bumpPlane();
  const late=finishInteractiveSession(stale.session,"Default");expect(late.status).toBe("cancel");
  applyExactArrayOutcomeV2(stale.session.exactArray!,late);await flush();
  expect(stale.commitPreviewOutputs).not.toHaveBeenCalled();expect(stale.execute).not.toHaveBeenCalled();
});

it("rejects an inline vector after document units change before final confirmation",async()=>{
  const p=setup("ArrayLinear",true,WORLD_TOP_CPLANE,true,false,{count:3,step:[1,0,0]});
  await flush();const overlay=p.overlay()!;overlay.rendered(overlay.lease.outputs.map(o=>o.id),overlay.projection);await flush();
  p.changeUnits();
  const expired=finishInteractiveSession(p.session,"Default");expect(expired.status).toBe("cancel");
  applyExactArrayOutcomeV2(p.session.exactArray!,expired);await flush();
  expect(p.commitPreviewOutputs).not.toHaveBeenCalled();expect(p.cancelPreviewOutputs).toHaveBeenCalledTimes(1);
});

it("keeps a pre-entered Count/Step through actual postselection, staging only after selection confirmation",async()=>{
  const p=setup("ArrayLinear",false,WORLD_TOP_CPLANE,true,false,{count:3,step:[0,8,0]});
  await flush();expect(p.previewOutputs).not.toHaveBeenCalled();expect(p.session.prompt).toContain("supplied world step");
  p.select();
  const ready=finishInteractiveSession(p.session,"Default");
  expect(ready.status).toBe("continue");await flush();
  expect(p.previewOutputs.mock.calls[0][3]).toMatchObject({type:"array_batch",pattern:{kind:"linear",world_step:xyz(0,8,0),copies:2}});
  expect(p.commitPreviewOutputs).not.toHaveBeenCalled();expect(p.execute).not.toHaveBeenCalled();
});

it("parses named Polar options without rounding or unsupported branches",()=>{
  expect(parseExactPolarArrayOptionsV2("Items=24 Angle=360 Axis=WorldZ Rotate=Yes ZOffset=0mm","mm")).toEqual({Axis:"WorldZ",count:24,angle:360});
  for(const raw of ["Angle=0x5a","Count=0","Count=4098","Count=2 Items=3","Rotate=No","ZOffset=2mm","Angle=361","Axis=Fake","Count=2 Count=3"])
    expect(parseExactPolarArrayOptionsV2(raw,"mm")).toMatch(/No geometry changed/);
});
it("stages actual selected CPlane or WorldZ angle stations and requires fresh explicit confirmation even after full paint",async()=>{
  for(const Axis of ["CPlane","WorldZ"] as const){
    const p=setup("ArrayPolar",true,WORLD_FRONT_CPLANE,true,false,undefined,{count:12,angle:360,Axis});
    expect(p.previewOutputs).not.toHaveBeenCalled();
    const center=click(p.session,[1,2,3]);
    const angle=finishInteractiveSession(center,"Default");
    expect(angle.session?.stepIndex).toBe(2);
    const ready=finishInteractiveSession(angle.session!,"Default");
    const s=ready.session!,g=s.exactArray!;
    applyExactArrayOutcomeV2(g,ready);
    const early=finishInteractiveSession(s,"Default");expect(early.status).toBe("continue");
    applyExactArrayOutcomeV2(g,early);await flush();
    expect(p.previewOutputs.mock.calls[0][3]).toMatchObject({pattern:{kind:"polar_angle",world_pivot:xyz(1,2,3),
      world_axis:Axis==="CPlane"?xyz(0,-1,0):xyz(0,0,1),radians_step:Math.PI/6,copies:11}});
    const native=p.overlay()!;native.rendered(native.lease.outputs.map(o=>o.id),native.projection);await flush();
    expect(p.commitPreviewOutputs).not.toHaveBeenCalled();
    const confirm=applyInteractivePoint(s,[1,1,1],"Default",[]);
    expect(confirm.status).toBe("commit");applyExactArrayOutcomeV2(g,confirm);await flush();
    expect(p.commitPreviewOutputs).toHaveBeenCalledTimes(1);expect(p.execute).not.toHaveBeenCalled();
  }
});
it("retains Polar session after early click and Escape cancels a late paint",async()=>{
  const p=setup("ArrayPolar",true,WORLD_TOP_CPLANE,true);
  const ready=textOutcome(text(click(p.session,[1,2,3]),"12"),"360");
  const s=ready.session!,g=s.exactArray!;applyExactArrayOutcomeV2(g,ready);await flush();
  const early=applyInteractivePoint(s,[1,1,1],"Default",[]);expect(early.status).toBe("continue");
  applyExactArrayOutcomeV2(g,early);
  const native=p.overlay()!;s.exactDocumentCancel?.();await flush();
  native.rendered(native.lease.outputs.map(o=>o.id),native.projection);await flush();
  expect(p.cancelPreviewOutputs).toHaveBeenCalledTimes(1);expect(p.commitPreviewOutputs).not.toHaveBeenCalled();expect(p.execute).not.toHaveBeenCalled();
});
it("retires old Polar preview when count changes",async()=>{
  const p=setup("ArrayPolar",true,WORLD_TOP_CPLANE,true);
  const ready=textOutcome(text(click(p.session,[1,2,3]),"12"),"360");
  const s=ready.session!,g=s.exactArray!;applyExactArrayOutcomeV2(g,ready);await flush();const old=p.overlay()!;
  const changed=textOutcome(s,"Items=24");expect(changed.session?.stepIndex).toBe(2);
  applyExactArrayOutcomeV2(g,changed);await flush();expect(p.overlay()).toBeUndefined();
  old.rendered(old.lease.outputs.map(o=>o.id),old.projection);await flush();
  expect(p.cancelPreviewOutputs).toHaveBeenCalledTimes(1);expect(p.commitPreviewOutputs).not.toHaveBeenCalled();
  applyExactArrayOutcomeV2(g,textOutcome(changed.session!,"360"));await flush();
  expect(p.previewOutputs.mock.calls[1][3]).toMatchObject({pattern:{kind:"polar_angle",copies:23}});
  expect(p.commitPreviewOutputs).not.toHaveBeenCalled();
});
it("requires explicit rectangular confirmation after actual native preview acknowledgement",async()=>{
  const p=setup("Array",true,WORLD_TOP_CPLANE,true);
  const s=click(click(["2","2","2"].reduce(text,p.session),[0,0,0]),[4,5,0]);
  const ready=textOutcome(s,"ZSpacing=3m"),session=ready.session!,g=session.exactArray!;
  applyExactArrayOutcomeV2(g,ready);
  const early=textOutcome(session,"");expect(early.status).toBe("continue");
  applyExactArrayOutcomeV2(g,early);await flush();
  const native=p.overlay()!;native.rendered(native.lease.outputs.map(o=>o.id),native.projection);await flush();
  expect(p.commitPreviewOutputs).not.toHaveBeenCalled();
  const confirmed=textOutcome(session,"");expect(confirmed.status).toBe("commit");
  applyExactArrayOutcomeV2(g,confirmed);await flush();
  expect(p.commitPreviewOutputs).toHaveBeenCalledTimes(1);expect(p.execute).not.toHaveBeenCalled();
});

it("stages signed oblique CPlane stations in native X-fastest order for mixed objects",async()=>{
  const plane=cplaneFromPoints([2,3,4],[0,4,4],[-1,-3,9])!;
  const expected=[];
  for(let z=0;z<2;z++)for(let y=0;y<3;y++)for(let x=0;x<2;x++){
    if(!x&&!y&&!z)continue;
    const a=-.6*x/Math.sqrt(5),b=.45*y/Math.sqrt(70),c=-.3*z/Math.sqrt(14);
    expected.push(xyz(-2*a-3*b+c,a-6*b+2*c,5*b+3*c));
  }
  for(const cancel of [false,true]){
    const p=setup("Array",false,plane,true,true);
    p.select();
    const selected=finishInteractiveSession(p.session,"Default").session!;
    const base=["2","3","2","XSpacing=-600mm","YSpacing=450mm"].reduce(text,selected);
    const ready=textOutcome(base,"ZSpacing=-300mm"),s=ready.session!,g=s.exactArray!;
    applyExactArrayOutcomeV2(g,ready);
    const early=finishInteractiveSession(s,"Default");
    expect(early.status).toBe("continue");
    applyExactArrayOutcomeV2(g,early);
    await flush();
    expect(p.previewOutputs).toHaveBeenCalledTimes(1);
    const [, ,rows,request]=p.previewOutputs.mock.calls[0]!;
    expect(rows.map(row=>row.kind)).toEqual(Array.from({length:11},()=>["body","body","curve","point"]).flat());
    const packet=request as {pattern:{kind:string;world_displacements?:ReturnType<typeof xyz>[]}};
    expect(packet.pattern.kind).toBe("translations");
    const stations=packet.pattern.world_displacements!;
    expect(stations).toHaveLength(11);
    for(const [i,{x,y,z}] of stations.entries()){
      expect(x).toBeCloseTo(expected[i]!.x,14);
      expect(y).toBeCloseTo(expected[i]!.y,14);
      expect(z).toBeCloseTo(expected[i]!.z,14);
    }
    const native=p.overlay()!;
    if(cancel)s.exactDocumentCancel?.();
    native.rendered(native.lease.outputs.map(o=>o.id),native.projection);
    await flush();
    expect(p.commitPreviewOutputs).not.toHaveBeenCalled();
    if(!cancel)applyExactArrayOutcomeV2(g,finishInteractiveSession(s,"Default"));
    await flush();
    expect(p.commitPreviewOutputs).toHaveBeenCalledTimes(cancel?0:1);
    expect(p.cancelPreviewOutputs).toHaveBeenCalledTimes(cancel?1:0);
    expect(p.execute).not.toHaveBeenCalled();
  }
});

const largeView=(n:number):KernelReadProjectionV2=>({...view,caches:Array.from({length:n},(_,i)=>({...cache,bodyId:"source-"+i})),curveCaches:[]});
it("1024 picked native roots use a finite guide but one complete 1024-output ArrayLinear command",async()=>{
  const p=setup("ArrayLinear",true,WORLD_TOP_CPLANE,true,false,{count:2,step:[3,0,0]},undefined,largeView(1024));
  const s=p.session!;
  expect(s.exactArray?.maxItems).toBe(5);
  expect(s.exactArray?.previewMaxItems).toBe(1);
  expect(s.prompt).toMatch(/1024 planned native copies/);
  expect(ghosts(s,[2,0,0]).meshes).toHaveLength(0);
  expect(p.previewOutputs).not.toHaveBeenCalled();expect(p.execute).not.toHaveBeenCalled();
  applyExactArrayOutcomeV2(s.exactArray!,finishInteractiveSession(s,"Default"));await flush();
  expect(p.execute).toHaveBeenCalledTimes(1);
  const cmd=p.execute.mock.calls[0]![1] as {targets:{id:string}[];outputs:{entity_id:string}[];pattern:unknown};
  expect(cmd.targets.map(t=>t.id)).toEqual(Array.from({length:1024},(_,i)=>"source-"+i));
  expect(cmd.outputs).toHaveLength(1024);expect(new Set(cmd.outputs.map(o=>o.entity_id)).size).toBe(1024);
  expect(cmd.pattern).toEqual({kind:"linear",world_step:xyz(3,0,0),copies:1});
  expect(p.commitPreviewOutputs).not.toHaveBeenCalled();
});
it("1024-root rectangular cell uses the native product capacity instead of the legacy ghost budget",async()=>{
  const p=setup("Array",true,WORLD_TOP_CPLANE,true,false,undefined,undefined,largeView(1024));
  let s=["2","1","1"].reduce(text,p.session);
  s=click(click(s,[0,0,0]),[3,0,0]);
  expect(s.unitCell?.limit).toBe(5);
  expect(ghosts(s,[3,0,0]).dimensionLabel).toMatch(/1024 planned copies/);
  expect(ghosts(s,[3,0,0]).meshes).toHaveLength(0);
  applyExactArrayOutcomeV2(s.exactArray!,finishInteractiveSession(s,"Default"));await flush();
  expect(p.execute).toHaveBeenCalledTimes(1);
  expect(p.execute.mock.calls[0][1]).toMatchObject({pattern:{kind:"rectangular",counts:[2,1,1],world_steps:[xyz(3,0,0),xyz(0,0,0),xyz(0,0,0)]},
    targets:Array.from({length:1024},(_,i)=>({kind:"entity",id:"source-"+i})),outputs:Array.from({length:1024},()=>({kind:"entity",entity_id:expect.any(String),object_id:null}))});
});
it("retains one complete associated object and occurrence destination, without changing the source definition",async()=>{
  const docView:KernelReadProjectionV2={...view,caches:[cache],curveCaches:[],documentGraph:{
    status:"ready",unitSystem:4,metresPerUnit:1,sourceOmissions:[],groups:[],materials:[],definitions:[{id:"def",name:"Definition",members:["member"],description:"",url:"",url_tag:"",units:4,metres_per_unit:1,custom_unit_name:""}],
    layers:[{id:"layer",name:"Layer",parent:null,visible:true,locked:false,expanded:true,material:null,color:[0,0,0,255],plot_color:[0,0,0,255],plot_weight_mm:0}],
    objects:[{id:"obj",name:"Object",owner:{kind:"model"},mode:"normal",layer:"layer",material:null,material_source:"layer",entityId:cache.bodyId},{id:"member",name:"Member",owner:{kind:"definition",id:"def"},mode:"definition_member",layer:"layer",material:null,material_source:"layer",entityId:"member-body"}],
    instances:[{id:"occ",name:"Occurrence",definition:"def",owner:{kind:"model"},mode:"normal",layer:"layer",material:null,material_source:"layer",
      native_transform:[[1,0,0,4],[0,1,0,0],[0,0,1,0],[0,0,0,1]],metre_transform:[[1,0,0,4],[0,1,0,0],[0,0,1,0],[0,0,0,1]]}],definitionViews:[{objectId:"member",cache:{...cache,bodyId:"member-body"}}]
  }};
  const p=setup("ArrayLinear",true,WORLD_TOP_CPLANE,true,false,{count:2,step:[5,0,0]},undefined,docView,["occ"]);
  expect(p.session.prompt).toMatch(/2 planned native copies/);expect(p.previewOutputs).not.toHaveBeenCalled();
  applyExactArrayOutcomeV2(p.session.exactArray!,finishInteractiveSession(p.session,"Default"));await flush();
  expect(p.execute).toHaveBeenCalledTimes(1);
  expect(p.execute.mock.calls[0][1]).toMatchObject({type:"array_batch",targets:[{kind:"entity",id:"solid"},{kind:"instance",id:"occ"}],
    pattern:{kind:"linear",world_step:xyz(5,0,0),copies:1},outputs:[{kind:"entity",entity_id:expect.any(String),object_id:expect.any(String)},{kind:"instance",instance_id:expect.any(String)}]});
  expect(p.previewOutputs).not.toHaveBeenCalled();
});
it("waiting for a retired native lease is mandatory when changing from a small preview to a larger guide",async()=>{
  const p=setup("ArrayPolar",true,WORLD_TOP_CPLANE,true);
  const ready=textOutcome(text(click(p.session,[1,2,3]),"12"),"360");
  const s=ready.session!,g=s.exactArray!;applyExactArrayOutcomeV2(g,ready);await flush();
  expect(p.overlay()).toBeDefined();
  let done:(r:{kind:"unchanged";revision:7})=>void=()=>{};
  p.cancelPreviewOutputs.mockImplementationOnce(()=>new Promise(resolve=>{done=resolve;}));
  const count=textOutcome(s,"Items=100");applyExactArrayOutcomeV2(g,count);
  const guide=textOutcome(count.session!,"360");applyExactArrayOutcomeV2(g,guide);
  await flush();
  expect(p.cancelPreviewOutputs).toHaveBeenCalledTimes(1);
  applyExactArrayOutcomeV2(g,finishInteractiveSession(guide.session!,"Default"));
  await flush();expect(p.execute).not.toHaveBeenCalled();
  done({kind:"unchanged",revision:7});await flush();await flush();
  expect(p.execute).toHaveBeenCalledTimes(1);
  expect(p.execute.mock.calls[0][1]).toMatchObject({pattern:{kind:"polar_angle",copies:99}});
  expect(p.commitPreviewOutputs).not.toHaveBeenCalled();
});
