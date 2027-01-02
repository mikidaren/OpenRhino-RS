import {afterEach,describe,expect,it,vi} from "vitest";
import {setViewportInteractionProfile} from "../../../rhino/interactionPreference";
import {resolveRawCatalogCommand,type ResolveRawCatalogCommandPorts} from "./resolveRawCatalogCommand";
import {runParsedCommandV2,type RunParsedCommandV2Ports} from "./runParsedCommandV2";
import {resolveSketchCommandInput} from "../../../rhino/sketchSuperLine";
const view={documentId:"d",revision:0,caches:[],pointCaches:[],curveCaches:[],unavailable:[],undoDepth:0,redoDepth:0};
const setup=(eligibleBlank:boolean,owner:boolean)=>{
  const log=vi.fn(),prompt=vi.fn(),issue=vi.fn(async()=>{}),reset=vi.fn(),body=vi.fn(async()=>{});
  const exactV2={locked:()=>false,active:()=>owner?{}:undefined};
  const opts={customAliases:{},appearance:{language:"en"}};
  const raw={rhinoOptionsRef:{current:opts},setActivePrompt:prompt,setLastCommand:vi.fn(),lastExecutedRef:{current:null},log,exactV2,exactEligible:()=>eligibleBlank,currentExactProjection:()=>owner?view:undefined} as unknown as ResolveRawCatalogCommandPorts;
  const parsed={log,exactV2,exactEligible:()=>eligibleBlank,documentStore:{getKernelReadProjectionV2:()=>owner?view:undefined},primitiveGate:{reset},executeParsedBody:body} as unknown as RunParsedCommandV2Ports;
  return {log,prompt,issue,reset,body,raw,parsed};
};
afterEach(()=>setViewportInteractionProfile("rhino"));
describe("no unsafe empty native command fallback",()=>{
  it.each(["edge","face"])("deletes only the selected SketchUp %s without removing its owner",async kind=>{
    setViewportInteractionProfile("sketchup");
    const f=setup(false,true),execute=vi.fn(async()=>({kind:"published"})),clear=vi.fn();
    const pick={bodyId:"panel",kind,id:"local",documentId:"d",revision:0};
    const current={...view,caches:[{}]},snapshot={view:current,body:{pick,intent:"subObject"}};
    Object.assign(f.parsed.exactV2,{locked:()=>true,active:()=>({controller:{execute}}),current:()=>({documentId:"d",revision:0})});
    Object.assign(f.parsed,{featurePicker:{cancel:vi.fn()},exactCurveEdit:{cancel:vi.fn()},exactSurface:{cancel:vi.fn()},solidTool:{cancel:vi.fn()},
      documentStore:{getKernelReadProjectionV2:()=>current},viewV2:{view:current,owns:(p:unknown)=>p===pick},
      clearExactSelectionV2:clear,exactPicks:{get:()=>snapshot}});
    await runParsedCommandV2(f.parsed,resolveSketchCommandInput("Delete",true,false,{})!);
    expect(execute).toHaveBeenCalledWith({documentId:"d",revision:0},{type:kind==="face"?"erase_insert":"heal_edge",target:{body:"panel",[kind]:"local"}});
    expect(clear).toHaveBeenCalledOnce();
    expect(f.body).not.toHaveBeenCalled();
  });
  it("routes Rhino multi-face Delete atomically without selecting the parent",async()=>{
    setViewportInteractionProfile("rhino");
    const f=setup(false,true),execute=vi.fn(async()=>({kind:"published"})),clear=vi.fn();
    const current={...view,caches:[{}]};
    const a={bodyId:"panel",kind:"face",id:"face1",documentId:"d",revision:0};
    const b={...a,id:"face2"};
    const snapshot={view:current,body:{pick:b,previous:a,intent:"subObject"}};
    Object.assign(f.parsed.exactV2,{locked:()=>true,active:()=>({controller:{execute}}),current:()=>({documentId:"d",revision:0})});
    Object.assign(f.parsed,{featurePicker:{cancel:vi.fn()},exactCurveEdit:{cancel:vi.fn()},exactSurface:{cancel:vi.fn()},solidTool:{cancel:vi.fn()},
      documentStore:{getKernelReadProjectionV2:()=>current},viewV2:{view:current,owns:(p:unknown)=>p===a||p===b},
      clearExactSelectionV2:clear,exactPicks:{get:()=>snapshot}});
    await runParsedCommandV2(f.parsed,resolveSketchCommandInput("Delete",false,false,{})!);
    expect(execute).toHaveBeenCalledOnce();
    expect(execute).toHaveBeenCalledWith({documentId:"d",revision:0},{type:"remove_faces",targets:[{body:"panel",face:"face1"},{body:"panel",face:"face2"}]});
    expect(clear).toHaveBeenCalledOnce();
    expect(f.body).not.toHaveBeenCalled();
  });
  it.each([["sketchup","SuperLine"],["sketchup","Line"],["sketchup","L"],["rhino","SuperLine"]] as const)("routes %s %s only to the exact pencil",async (profile,command)=>{
    setViewportInteractionProfile(profile);
    const f=setup(false,true),start=vi.fn(),owner={};
    Object.assign(f.parsed.exactV2,{active:()=>owner});
    Object.assign(f.parsed,{featurePicker:{cancel:vi.fn()},exactCurveEdit:{},lineLayerReady:()=>true,
      lineStartGate:{request:()=>()=>true},exactLine:{start}});
    const parsed=resolveSketchCommandInput(command,profile==="sketchup",false,{},{authority:"exactV2"});
    expect(parsed?.spec.name).toBe(profile==="rhino"?"SuperLine":"Line");
    await runParsedCommandV2(f.parsed,parsed!);
    expect(start).toHaveBeenCalledWith(undefined,true);
    expect(f.body).not.toHaveBeenCalled();
  });
  it.each(["MultiPipe","QuadRemesh","Pipe Radius=2","Move","ArrayLinear","JoinCurves"])("refuses %s before generic prompt or legacy dispatch",async command=>{
    setViewportInteractionProfile("rhino");
    const f=setup(true,false);await resolveRawCatalogCommand(f.raw,command,false,f.issue);
    expect(f.prompt).not.toHaveBeenCalled();expect(f.issue).not.toHaveBeenCalled();expect(f.log).toHaveBeenLastCalledWith("info",expect.stringContaining("No geometry changed"));
  });
  it("routes a claimed Blueprint preview Move before the empty native scene guard",async()=>{
    setViewportInteractionProfile("rhino");const f=setup(true,false);
    const claimed=vi.fn(()=>true);Object.assign(f.raw,{canRouteBlueprintMove:claimed});
    await resolveRawCatalogCommand(f.raw,"Move",false,f.issue);
    expect(claimed).toHaveBeenCalledOnce();expect(f.issue).toHaveBeenCalledOnce();
    expect(f.issue).toHaveBeenCalledWith(expect.objectContaining({spec:expect.objectContaining({name:"Move"})}));expect(f.prompt).not.toHaveBeenCalled();
  });
  it("direct parsed/menu route protects a ready native r0 before resetting other tools",async()=>{
    setViewportInteractionProfile("rhino");const f=setup(false,true);
    const p=resolveSketchCommandInput("Move",false,false,{});expect(p).toBeTruthy();
    await runParsedCommandV2(f.parsed,p!);
    expect(f.reset).not.toHaveBeenCalled();expect(f.body).not.toHaveBeenCalled();expect(f.log).toHaveBeenLastCalledWith("info",expect.stringContaining("draw or open exact geometry first"));
  });
  it("retains explicitly ordinary modeling and native creation routes",async()=>{
    setViewportInteractionProfile("rhino");const ordinary=setup(false,false);
    await resolveRawCatalogCommand(ordinary.raw,"Torus MajorRadius=10 MinorRadius=3",false,ordinary.issue);expect(ordinary.issue).toHaveBeenCalledOnce();
    const exact=setup(true,false);await resolveRawCatalogCommand(exact.raw,"Line",false,exact.issue);expect(exact.issue).toHaveBeenCalledOnce();
  });
  it.each(["PushPull","PushPull Distance=-250mm Mode=Extend","PushPull Mode=Extrude"])("routes %s to the native face picker, never legacy execution",async command=>{
    setViewportInteractionProfile("rhino");const f=setup(false,true);
    const dispatch=f.parsed, start=vi.fn(()=>true);
    dispatch.documentStore.getKernelReadProjectionV2=()=>({...view,caches:[{} as never]});
    Object.assign(dispatch,{featurePicker:{cancel:vi.fn()},exactCurveEdit:{retireOrdered:vi.fn(),cancel:vi.fn()},exactSurface:{cancel:vi.fn()},solidTool:{cancel:vi.fn()},startExactPushPull:start});
    const p=resolveSketchCommandInput(command,false,false,{});
    expect(p?.spec.name).toBe("PushPull");
    await runParsedCommandV2(dispatch,p!);
    expect(start).toHaveBeenCalledOnce();expect(start).toHaveBeenCalledWith(p?.rawArgs);
    expect(f.body).not.toHaveBeenCalled();
  });

});

import {createExactLineStartGateV2} from "../../exactLineAppToolV2";
import {WORLD_TOP_CPLANE} from "../../../viewport/cplane";
it.each(["BooleanUnion","BooleanDifference","BooleanIntersection","BooleanSplit"])("routes a Shift-preselected pair of exact bodies to the replacement driver for %s",async name=>{
  setViewportInteractionProfile("rhino");const f=setup(false,true),dispatch=f.parsed,start=vi.fn((_name:string)=>true);
  dispatch.documentStore.getKernelReadProjectionV2=()=>({...view,caches:[{} as never]});
  Object.assign(dispatch,{exactV2:{locked:()=>true,active:()=>({})},
    exactPicks:{get:()=>({body:{intent:"body",pick:{bodyId:"b"},previous:{bodyId:"a"}}})},
    rhinoOptionsRef:{current:{units:"m"}},cplaneRef:{current:WORLD_TOP_CPLANE},
    interactiveSessionRef:{current:null},primitiveGate:createExactLineStartGateV2(),
    featurePicker:{cancel:vi.fn()},exactCurveEdit:{retireOrdered:vi.fn(),cancel:vi.fn(),start},exactSurface:{cancel:vi.fn()},solidTool:{cancel:vi.fn()}});
  const parsed=resolveSketchCommandInput(name,false,false,{});
  expect(parsed?.spec.name).toBe(name);
  await runParsedCommandV2(dispatch,parsed!);
  expect(start).toHaveBeenCalledOnce();expect(start.mock.calls[0][0]).toBe(name);
  expect(f.body).not.toHaveBeenCalled();
});

it.each(["FilletEdge","ChamferEdge","FilletEdge 200mm","ChamferEdge Distance=0.2","Shell","Shell 200mm","Shell Thickness=0.2","OffsetSolid","OffsetSolid -200mm","Cap","CapHoles"])("starts the exact solid replacement command rather than generic argument prompt/direct execution for %s",async command=>{
  setViewportInteractionProfile("rhino");const f=setup(false,true),dispatch=f.parsed,start=vi.fn((_name:string,_raw:string)=>true);
  dispatch.documentStore.getKernelReadProjectionV2=()=>({...view,caches:[{} as never]});
  const exactV2={locked:()=>true,active:()=>({})};
  Object.assign(f.raw,{exactV2,currentExactProjection:dispatch.documentStore.getKernelReadProjectionV2});
  await resolveRawCatalogCommand(f.raw,command,false,f.issue);
  expect(f.prompt).not.toHaveBeenCalled();expect(f.issue).toHaveBeenCalledOnce();
  Object.assign(dispatch,{exactV2,exactMove:{accepts:()=>false},exactPicks:{get:()=>({})},
    rhinoOptionsRef:{current:{units:"m"}},cplaneRef:{current:WORLD_TOP_CPLANE},
    interactiveSessionRef:{current:null},primitiveGate:createExactLineStartGateV2(),
    featurePicker:{cancel:vi.fn()},exactCurveEdit:{retireOrdered:vi.fn(),cancel:vi.fn(),start},exactSurface:{cancel:vi.fn()},solidTool:{cancel:vi.fn(),start:vi.fn()}});
  const parsed=resolveSketchCommandInput(command,false,false,{},{authority:"exactV2"});
  expect(parsed).toBeTruthy();await runParsedCommandV2(dispatch,parsed!);
  expect(start.mock.calls[0]).toEqual([parsed!.spec.name,parsed!.rawArgs,expect.anything(),expect.anything(),expect.any(Function)]);
  expect(dispatch.solidTool.start).not.toHaveBeenCalled();expect(f.body).not.toHaveBeenCalled();
});

it.each(["CrvSeam","MatchSrf Continuity=G2","MergeSrf","Rebuild _Surface","ChangeDegree UDegree=4","MoveFace _ToBoundary"])(
  "prioritizes genuine Wave 5 native interaction over generic option panels for %s",async command=>{
    setViewportInteractionProfile("rhino");
    const f=setup(false,true),dispatch=f.parsed,start=vi.fn(()=>true),viewWithGeometry={...view,caches:[{} as never]};
    const exactV2={locked:()=>true,active:()=>({})};
    dispatch.documentStore.getKernelReadProjectionV2=()=>viewWithGeometry;
    Object.assign(f.raw,{exactV2,currentExactProjection:dispatch.documentStore.getKernelReadProjectionV2});
    await resolveRawCatalogCommand(f.raw,command,false,f.issue);
    expect(f.prompt).not.toHaveBeenCalled();expect(f.issue).toHaveBeenCalledOnce();
    Object.assign(dispatch,{exactV2,rhinoOptionsRef:{current:{units:"mm"}},cplaneRef:{current:WORLD_TOP_CPLANE},
      interactiveSessionRef:{current:null},primitiveGate:createExactLineStartGateV2(),
      featurePicker:{cancel:vi.fn()},exactCurveEdit:{retireOrdered:vi.fn(),cancel:vi.fn(),start},
      exactSurface:{cancel:vi.fn()},solidTool:{cancel:vi.fn()}});
    const parsed=resolveSketchCommandInput(command,false,false,{},{authority:"exactV2"});
    expect(parsed).toBeTruthy();await runParsedCommandV2(dispatch,parsed!);
    expect(start).toHaveBeenCalledWith(parsed!.spec.name,parsed!.rawArgs,"mm",expect.anything(),expect.any(Function),undefined);
    expect(f.body).not.toHaveBeenCalled();
  });

it.each([false,true])("ProjectToCPlane uses the visible Front or explicitly translated chart (custom=%s)",async custom=>{
  setViewportInteractionProfile("rhino");
  const f=setup(false,true),dispatch=f.parsed,start=vi.fn(()=>true);
  dispatch.documentStore.getKernelReadProjectionV2=()=>({...view,curveCaches:[{} as never]});
  const activeLayer={kind:"ready",authored:true,current:()=>true};
  const plane=custom?{...WORLD_TOP_CPLANE,origin:[0,0,2]}:WORLD_TOP_CPLANE;
  Object.assign(dispatch,{
    exactV2:{locked:()=>true,active:()=>({})},captureLayerCreation:()=>activeLayer,
    rhinoOptionsRef:{current:{units:"m"}},cplaneRef:{current:plane},readPane:()=>"front",
    interactiveSessionRef:{current:null},primitiveGate:createExactLineStartGateV2(),
    featurePicker:{cancel:vi.fn()},exactCurveEdit:{retireOrdered:vi.fn(),cancel:vi.fn(),start},
    exactSurface:{cancel:vi.fn()},solidTool:{cancel:vi.fn()},
  });
  const parsed=resolveSketchCommandInput("ProjectToCPlane",false,false,{},{authority:"exactV2"});
  expect(parsed).toBeTruthy();await runParsedCommandV2(dispatch,parsed!);
  expect(start).toHaveBeenCalledOnce();
  expect(start).toHaveBeenCalledWith("ProjectToCPlane","","m",{
    origin:{x:0,y:0,z:custom?2:0},x_axis:{x:1,y:0,z:0},
    y_axis:{x:0,y:custom?1:0,z:custom?0:1},normal:{x:0,y:custom?0:-1,z:custom?1:0},
  },expect.any(Function),activeLayer);
  expect(f.body).not.toHaveBeenCalled();
});

it("opens the first Heightfield in an eligible blank document and binds the active work plane and layer",async()=>{
  setViewportInteractionProfile("rhino");
  const f=setup(true,false),dispatch=f.parsed,start=vi.fn(()=>true);
  const creation={kind:"ready",authored:false,current:()=>true};
  const ensure=vi.fn(async(allowed:()=>boolean)=>allowed());
  const exactV2={locked:()=>false,active:()=>undefined,ensure};
  Object.assign(dispatch,{exactV2,captureLayerCreation:()=>creation,
    rhinoOptionsRef:{current:{units:"mm"}},cplaneRef:{current:WORLD_TOP_CPLANE},readPane:()=>"front",
    interactiveSessionRef:{current:null},primitiveGate:createExactLineStartGateV2(),
    featurePicker:{cancel:vi.fn()},exactCurveEdit:{retireOrdered:vi.fn(),cancel:vi.fn(),start},
    exactSurface:{cancel:vi.fn()},solidTool:{cancel:vi.fn()}});
  const parsed=resolveSketchCommandInput("Heightfield Height=1600mm",false,false,{});
  expect(parsed).toBeTruthy();await runParsedCommandV2(dispatch,parsed!);
  expect(ensure).toHaveBeenCalledOnce();
  expect(start).toHaveBeenCalledWith("Heightfield","Height=1600mm","mm",expect.objectContaining({
    normal:expect.objectContaining({z:0}),
  }),expect.any(Function),creation);
  expect(f.body).not.toHaveBeenCalled();
});

it.each(["PointsOn","PointsOff","EditPtOn","InsertControlPoint Parameter=0.35","RemoveControlPoint Direction=V Index=2","CageEdit Counts=3,2,2"])(
  "routes %s through the current native control controller without a legacy prompt",async command=>{
    setViewportInteractionProfile("rhino");
    const f=setup(false,true),dispatch=f.parsed,start=vi.fn((_name:string,_raw:string,_units:string,
      _normal:unknown,_readFrame:()=>unknown,_readPoints:(view:unknown)=>unknown)=>true),viewWithGeometry={...view,caches:[{} as never]};
    const exactV2={locked:()=>true,active:()=>({})};
    dispatch.documentStore.getKernelReadProjectionV2=()=>viewWithGeometry;
    Object.assign(f.raw,{exactV2,currentExactProjection:dispatch.documentStore.getKernelReadProjectionV2});
    await resolveRawCatalogCommand(f.raw,command,false,f.issue);
    expect(f.prompt).not.toHaveBeenCalled();expect(f.issue).toHaveBeenCalledOnce();
    let pane:"top"|"front"="top";
    const picked={kind:"point",entityId:"datum",documentId:view.documentId,revision:view.revision};
    Object.assign(dispatch,{exactV2,rhinoOptionsRef:{current:{units:"mm"}},cplaneRef:{current:WORLD_TOP_CPLANE},readPane:()=>pane,
      exactPicks:{get:()=>({view:viewWithGeometry,group:{bodies:[],curves:[],points:[picked]}})},
      featurePicker:{cancel:vi.fn()},exactCurveEdit:{cancel:vi.fn(),control:{active:()=>false,start}},
      exactSurface:{cancel:vi.fn()},solidTool:{cancel:vi.fn()}});
    const parsed=resolveSketchCommandInput(command,false,false,{},{authority:"exactV2"});
    expect(parsed).toBeTruthy();await runParsedCommandV2(dispatch,parsed!);
    expect(start).toHaveBeenCalledWith(parsed!.spec.name,parsed!.rawArgs,"mm",expect.objectContaining({z:1}),expect.any(Function),expect.any(Function));
    pane="front";
    expect(start.mock.calls[0][4]()).toMatchObject({normal:{x:0,y:-1,z:0}});
    expect(start.mock.calls[0][5](viewWithGeometry)).toEqual([picked]);
    expect(start.mock.calls[0][5]({...viewWithGeometry})).toEqual([]);
    expect(f.body).not.toHaveBeenCalled();
});

it("uses the active Front chart for whole-object SetPt rather than the global Top plane",async()=>{
  setViewportInteractionProfile("rhino");
  const f=setup(false,true),dispatch=f.parsed,start=vi.fn();
  const viewWithGeometry={...view,caches:[{} as never]};
  dispatch.documentStore.getKernelReadProjectionV2=()=>viewWithGeometry;
  Object.assign(dispatch,{
    exactV2:{locked:()=>true,active:()=>({})},rhinoOptionsRef:{current:{units:"mm"}},
    cplaneRef:{current:WORLD_TOP_CPLANE},readPane:()=>"front",interactiveSessionRef:{current:null},
    primitiveGate:createExactLineStartGateV2(),featurePicker:{cancel:vi.fn()},
    exactCurveEdit:{retireOrdered:vi.fn(),cancel:vi.fn(),start},exactSurface:{cancel:vi.fn()},solidTool:{cancel:vi.fn()},
  });
  const parsed=resolveSketchCommandInput("SetPt AlignToCPlane",false,false,{},{authority:"exactV2"});
  expect(parsed).toBeTruthy();await runParsedCommandV2(dispatch,parsed!);
  expect(start).toHaveBeenCalledWith("SetPt","AlignToCPlane","mm",expect.objectContaining({
    normal:{x:0,y:-1,z:0},
  }),expect.any(Function),undefined);
});
