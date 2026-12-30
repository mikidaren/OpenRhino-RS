import {describe,expect,it,vi} from "vitest";
import {captureExactLayerCreationV2,captureIndependentLayerCreationGuardV2,layerCreationIdentitiesV2,matchesLayerCreationChangeV2,matchesLayerCreationProjectionV2} from "./exactLayerCreationV2";
import {projectKernelReadReplyV2,type KernelReadProjectionV2} from "./kernelReadProjectionV2";
import nativePushPullRead from "./m2PushPullPublicRead.fixture.json";
import type {InteractiveSessionState} from "../types/blueprint";
import {WORLD_TOP_CPLANE} from "../viewport/cplane";
import {exactPointDraftPreviewCurrentV2,startExactPointCommandV2} from "./exactPointCommandV2";
import {standalonePointV2} from "./standalonePointV2";
import {executeExactAppCommandV2,runExactAppPrimitiveV2} from "./exactAppSessionV2";
import {createExactLineAppToolV2} from "./exactLineAppToolV2";
const uuid=(n:number)=>"00000000-0000-0000-0000-"+n.toString(16).padStart(12,"0");
const root=uuid(10),layer=uuid(11),objectId=uuid(20);
const lease={documentId:"native",revision:2};
const row=(id:string,name:string,parent:string|null=null)=>({id,name,parent,material:null,color:[1,2,3,0] as const,plot_color:[0,0,0,0] as const,plot_weight_mm:0,visible:true,locked:false,expanded:true});
type Graph=Extract<KernelReadProjectionV2["documentGraph"],{status:"ready"}>;
const graph=():Graph=>({status:"ready",unitSystem:4,metresPerUnit:1,sourceOmissions:[],layers:[row(root,"Default"),row(layer,"Walls",root)],objects:[],instances:[],groups:[],materials:[],definitions:[],definitionViews:[]});
function fixture(g:Graph|undefined=graph(),name="Walls"){
  const execute=vi.fn(async(_lease:typeof lease,_command:unknown)=>({kind:"published" as const,revision:3}));
  const owner={controller:{execute,canSave:()=>true}},session={};
  let state={session,workspaceRevision:10,layerName:name,layerVersion:0,selectionVersion:1,
    view:{...lease,documentGraph:g,caches:[],curveCaches:[],pointCaches:[],unavailable:[],undoDepth:2,redoDepth:0} as KernelReadProjectionV2|undefined,
    owner:owner as object|undefined,lease:lease as typeof lease|undefined,defaultWritable:name==="Default",grouped:false};
  let serial=20;const mint=vi.fn(()=>uuid(serial++)),capture=()=>captureExactLayerCreationV2(()=>state,mint);
  const operation={active:()=>state.owner,current:()=>state.lease,locked:()=>true,ensure:vi.fn()};
  return {owner,execute,mint,capture,operation,read:()=>state,change:(patch:Partial<typeof state>)=>{state={...state,...patch}}};
}
function requireReady(c:ReturnType<typeof captureExactLayerCreationV2>){
  if(c.kind!=="ready")throw Error(c.reason);return c;
}
const line={type:"line",id:"curve-x",start:{x:0,y:0,z:0},end:{x:2,y:0,z:0}};
const wrapped=(geometry:unknown,layerId=layer)=>({type:"document_edit",edit:{kind:"create_on_layer",edit:{layer:layerId,object_id:objectId,geometry}}});
describe("native authored layer capture",()=>{
  it("binds each pencil stroke to its document layer without wrapping a multi-entity edit as a primitive",()=>{
    const f=fixture(),stroke={...line,type:"super_line"};
    expect(requireReady(f.capture()).wrap(stroke,lease)).toEqual({kind:"ready",command:{...stroke,layer,object_id:objectId}});
    expect(requireReady(f.capture()).wrap(stroke,lease)).toEqual({kind:"ready",command:{...stroke,layer,object_id:uuid(21)}});
  });
  it("binds the actual layer UUID, preserves geometry ID, one minted independent object ID",()=>{
    const f=fixture(graph()," walls "),capture=requireReady(f.capture());
    expect(capture.wrap(line,lease)).toEqual({kind:"ready",command:wrapped(line)});
    expect(capture.wrap(line,lease)).toEqual({kind:"ready",command:wrapped(line)});
    expect(f.mint).toHaveBeenCalledTimes(1);
    expect(f.execute).not.toHaveBeenCalled();
    const d=fixture(graph(),"Default");expect(requireReady(d.capture()).wrap(line,lease)).toEqual({kind:"ready",command:wrapped(line,root)});
  });
  it.each(["ambiguous","missing","hidden","locked","ancestorHidden","ancestorLocked","orphan","loop","duplicateId"] as const)("refuses %s",flag=>{
    const g=graph(),[parent,child]=g.layers;
    const layers=flag==="ambiguous"?[parent,child,row(uuid(12),"Walls")]:flag==="missing"?[parent]:
      flag==="hidden"?[parent,{...child,visible:false}]:flag==="locked"?[parent,{...child,locked:true}]:
      flag==="ancestorHidden"?[{...parent,visible:false},child]:flag==="ancestorLocked"?[{...parent,locked:true},child]:
      flag==="orphan"?[{...child,parent:uuid(99)}]:flag==="loop"?[{...parent,parent:layer},child]:[parent,child,row(layer,"Other")];
    const f=fixture({...g,layers});expect(f.capture().kind).toBe("rejected");expect(f.mint).not.toHaveBeenCalled();
  });
  it("does not revive A→B→A or a changed owner, document, revision or group context",()=>{
    const mutations=[(f:ReturnType<typeof fixture>)=>{f.change({layerName:"Default",layerVersion:1});f.change({layerName:"Walls",layerVersion:2});},
      (f:ReturnType<typeof fixture>)=>f.change({owner:{}}),(f:ReturnType<typeof fixture>)=>f.change({workspaceRevision:11}),
      (f:ReturnType<typeof fixture>)=>f.change({lease:{...lease,revision:3}}),
      (f:ReturnType<typeof fixture>)=>f.change({session:{}}),(f:ReturnType<typeof fixture>)=>f.change({grouped:true})];
    for(const mutate of mutations){const f=fixture(),c=requireReady(f.capture());mutate(f);expect(c.current()).toBe(false);expect(c.wrap(line,lease).kind).toBe("rejected");}
  });
  it("permits only legacy writable Default without a graph; refuses empty point batch",()=>{
    const absent=fixture(undefined,"Default"); absent.change({view:{...absent.read().view!,documentGraph:undefined}});
    expect(requireReady(absent.capture()).wrap(line,lease)).toEqual({kind:"ready",command:line});expect(absent.mint).not.toHaveBeenCalled();
    const noNative=fixture();noNative.change({view:{...noNative.read().view!,documentGraph:undefined}});expect(noNative.capture().kind).toBe("rejected");
    const f=fixture();expect(requireReady(f.capture()).wrap({type:"point_batch",points:[]},lease).kind).toBe("rejected");
    const unavailable=fixture(graph(),"Default");unavailable.change({view:{...unavailable.read().view!,documentGraph:{status:"unavailable",code:"failed"}}});expect(unavailable.capture().kind).toBe("rejected");
  });
  it("runs actual Point state machine and one atomic wrapped RPC; unconnected selection changes do not cancel creation",async()=>{
    for(const flag of ["one","stale","two"]){
      const f=fixture(),creation=requireReady(f.capture());let session:InteractiveSessionState|null=null;
      startExactPointCommandV2(standalonePointV2,{name:"Point",raw:"",context:{id:"point-x",plane:WORLD_TOP_CPLANE,units:"m"},
        operation:f.operation as never,eligible:()=>true,current:creation.current,creation,session:()=>session,setSession:s=>{session=s;},log:vi.fn()});
      const mode=()=>session as unknown as InteractiveSessionState;
      mode().exactCurveConstruction!.point([1,2,3]);
      if(flag==="stale")f.change({selectionVersion:2});
      if(flag==="two")mode().exactCurveConstruction!.point([4,5,6]);
      mode().exactCurveConstruction!.finish?.();await Promise.resolve();
      if(flag!=="two")expect(f.execute.mock.calls).toEqual([[lease,wrapped({type:"point",id:"point-x",point:{x:1,y:2,z:3}})]]);
      else expect(f.execute.mock.calls).toEqual([[lease,{type:"document_edit",edit:{kind:"create_on_layer_batch",edit:{layer,objects:[
        {object_id:objectId,geometry:{type:"point",id:"point-x",point:{x:1,y:2,z:3}}},
        {object_id:uuid(21),geometry:{type:"point",id:expect.any(String),point:{x:4,y:5,z:6}}}
      ]}}}]]);
      expect(f.operation.ensure).not.toHaveBeenCalled();
    }
  });
  it("routes both native explicit Line and actual two-click Line using the same pinned target",async()=>{
    const f=fixture(),c=requireReady(f.capture());
    await executeExactAppCommandV2(f.operation as never,()=>false,"Line","From=0,0,0 To=2,0,0","m",undefined,undefined,"fixture",vi.fn(),c.current,()=>"curve-x",undefined,undefined,c);
    expect(f.execute.mock.calls).toEqual([[lease,wrapped(line)]]);
    const b=fixture(),capture=requireReady(b.capture());let session:InteractiveSessionState|null=null;
    const tool=createExactLineAppToolV2(()=>({
      read:()=>({frame:{...lease,owner:b.owner,cplane:WORLD_TOP_CPLANE,viewportGeneration:7},units:"m"}),
      readSession:()=>session,setSession:s=>{session=s;},observe:()=>()=>{},id:()=>"curve-x",report:vi.fn(),
      execute(l,command,creation){const result=creation?.wrap(command,l);if(result?.kind==="ready")return b.execute(l,result.command);return Promise.resolve({kind:"rejected",code:"staleLayer"});}
    }));
    const hit=()=>({session:session!,frame:session!.viewportPointFrame!,generation:7});
    tool.start(capture);await tool.point([0,0,0],hit());await tool.point([2,0,0],hit());
    expect(b.execute.mock.calls).toEqual([[lease,wrapped(line)]]);
  });
});

import {runParsedCommandV2,type RunParsedCommandV2Ports} from "./commands/dispatch/runParsedCommandV2";
import {resolveSketchCommandInput} from "../rhino/sketchSuperLine";
import {setViewportInteractionProfile} from "../rhino/interactionPreference";
import {createExactLineStartGateV2} from "./exactLineAppToolV2";
function dispatchFixture(){
  const f=fixture(),log=vi.fn(),start=vi.fn(),executeParsedBody=vi.fn(),primitive=vi.fn(async()=>undefined),contour=vi.fn(),m2=vi.fn();
  const interactiveSessionRef:{current:InteractiveSessionState|null}={current:null};
  const cancel=vi.fn(),ports={
    exactV2:f.operation,documentStore:{get session(){return f.read().session;},get revision(){return f.read().workspaceRevision;},
      getKernelReadProjectionV2:()=>f.read().view},
    rhinoOptionsRef:{current:{units:"m"}},cplaneRef:{current:WORLD_TOP_CPLANE},projectNameRef:{current:"fixture"},log,
    primitiveGate:createExactLineStartGateV2(),lineStartGate:createExactLineStartGateV2(),
    exactPicks:{get:()=>({}),version:1},featurePicker:{cancel},solidTool:{cancel},exactSurface:{cancel},exactCurveEdit:{cancel,retireOrdered:cancel,start:m2},exactContour:{start:contour},runExactPrimitiveV2:primitive,
    exactEligible:()=>false,interactiveSessionRef,setArraySession:(s:InteractiveSessionState|null)=>{interactiveSessionRef.current=s;},
    lineLayerReady:()=>false,captureLayerCreation:f.capture,exactMove:{accepts:()=>false},exactLine:{start},
    executeParsedBody,
  } as unknown as RunParsedCommandV2Ports;
  const run=async(command:string)=>{const parsed=resolveSketchCommandInput(command,false,false,{});if(!parsed)throw Error("parse failed");await runParsedCommandV2(ports,parsed);};
  return {...f,run,start,interactiveSessionRef,executeParsedBody,log,ports,primitive,contour,m2};
}
it("parsed Rhino entry actually routes bare/typed Line and Point through the native capture, not the old Default gate",async()=>{
  setViewportInteractionProfile("rhino");
  const bare=dispatchFixture();await bare.run("Line");
  expect(bare.start).toHaveBeenCalledOnce();expect(bare.start.mock.calls[0][0]).toMatchObject({authored:true});
  expect(bare.execute).not.toHaveBeenCalled();expect(bare.executeParsedBody).not.toHaveBeenCalled();
  const explicit=dispatchFixture();await explicit.run("Line From=0,0,0 To=2,0,0");
  expect(explicit.execute).toHaveBeenCalledTimes(1);expect(explicit.execute.mock.calls[0][1]).toMatchObject({type:"document_edit",edit:{kind:"create_on_layer",edit:{layer,object_id:objectId,geometry:{type:"line",start:line.start,end:line.end}}}});
  const point=dispatchFixture();await point.run("Point 1,2,3");
  expect(point.interactiveSessionRef.current?.commandName).toBe("Point");
  point.interactiveSessionRef.current?.exactCurveConstruction?.finish?.();await Promise.resolve();
  expect(point.execute).toHaveBeenCalledTimes(1);expect(point.execute.mock.calls[0][1]).toMatchObject({type:"document_edit",edit:{kind:"create_on_layer",edit:{layer,object_id:objectId,geometry:{type:"point",point:{x:1,y:2,z:3}}}}});
  const unsupported=dispatchFixture();await unsupported.run("Curve");
  expect(unsupported.execute).not.toHaveBeenCalled();expect(unsupported.executeParsedBody).not.toHaveBeenCalled();expect(unsupported.interactiveSessionRef.current?.commandName).toBe("Curve");
});

it.each(["Curve","InterpCrv","Points","Plane","Circle","Arc","Rectangle","Polygon"] as const)
 ("arms %s on explicit native Default before any RPC",async command=>{
  const f=dispatchFixture();f.change({layerName:"Default",defaultWritable:true});
  await f.run(command);
  expect(f.interactiveSessionRef.current?.exactCurveConstruction).toBeDefined();
  expect(f.execute).not.toHaveBeenCalled();expect(f.executeParsedBody).not.toHaveBeenCalled();
 });
it.each(["Box Width=2m Depth=3m Height=4m","Cylinder Radius=1m Height=3m","Cone Radius=1m Height=3m","Sphere Radius=2m","ExtrudeContour"] as const)
 ("routes %s on native Walls without the old Default gate",async command=>{
  const f=dispatchFixture();await f.run(command);
  expect(command==="ExtrudeContour"?f.contour:f.primitive).toHaveBeenCalledTimes(1);
  expect(f.execute).not.toHaveBeenCalled();expect(f.executeParsedBody).not.toHaveBeenCalled();
 });
it.each(["unavailable","unreadable"] as const)("refuses native independent creation on Default with %s graph",async condition=>{
 const f=dispatchFixture();f.change({layerName:"Default",defaultWritable:true});f.ports.lineLayerReady=()=>true;
 if(condition==="unavailable")f.change({view:{...f.read().view!,documentGraph:{status:"unavailable",code:"badRead"}}});
 else f.change({view:undefined});
 await f.run("Box");
 expect(f.log).toHaveBeenCalledWith("info",expect.stringContaining("current native layer graph is unavailable"));
 expect(f.primitive).not.toHaveBeenCalled();expect(f.execute).not.toHaveBeenCalled();
});
it("keeps old no-graph Default primitive route but still authors graph-ready Default Point",async()=>{
 const old=dispatchFixture();old.change({layerName:"Default",defaultWritable:true,view:{...old.read().view!,documentGraph:undefined}});
 old.ports.lineLayerReady=()=>true;await old.run("Box");
 expect(old.primitive).toHaveBeenCalledTimes(1);expect(old.execute).not.toHaveBeenCalled();
 const authored=dispatchFixture();authored.change({layerName:"Default",defaultWritable:true});authored.ports.lineLayerReady=()=>true;
 await authored.run("Point 1,2,3");authored.interactiveSessionRef.current?.exactCurveConstruction?.finish?.();await Promise.resolve();
 expect(authored.execute).toHaveBeenCalledTimes(1);expect(authored.execute.mock.calls[0][1]).toMatchObject({type:"document_edit",edit:{kind:"create_on_layer",edit:{layer:root,object_id:objectId}}});
});
it("retires authored Point capture after uncertain native commit rather than letting it retry",async()=>{
 const f=fixture(),creation=requireReady(f.capture());let session:InteractiveSessionState|null=null;
 const execute=vi.fn(async()=>({kind:"quarantined",write:"unknown",revision:2}));
 const operation={active:()=>({controller:{execute}}),current:()=>lease};
 const owner={controller:{execute}};operation.active=()=>owner;
 const log=vi.fn();
 startExactPointCommandV2(standalonePointV2,{name:"Point",raw:"1,2,3",context:{id:"point-x",plane:WORLD_TOP_CPLANE,units:"m"},
 operation:operation as never,eligible:()=>true,current:creation.current,creation,session:()=>session,setSession:s=>{session=s;},log});
 const mode=session as unknown as InteractiveSessionState;mode.exactCurveConstruction!.finish?.();await Promise.resolve();
 expect(session).toBeNull();expect(log).toHaveBeenCalledWith("error",expect.stringContaining("could not verify"));
 mode.exactCurveConstruction!.finish?.();await Promise.resolve();expect(execute).toHaveBeenCalledTimes(1);
});

it("allows only the captured fresh empty primitive bootstrap, not an unreadable existing owner",()=>{
 const f=fixture(graph(),"Default");let live:{owner?:object;view?:KernelReadProjectionV2;lease?:typeof lease;phase?:string;revision?:number}={};
 const current=captureIndependentLayerCreationGuardV2(()=>live);expect(current()).toBe(true);
 live={owner:f.owner,phase:"pending",revision:0};expect(current()).toBe(true);
 const unreadable=captureIndependentLayerCreationGuardV2(()=>live);expect(unreadable()).toBe(false);
 const r0={documentId:"native",revision:0};
 live={owner:f.owner,phase:"ready",revision:0,lease:r0,view:{...f.read().view!,...r0,documentGraph:undefined}};expect(current()).toBe(true);
 live={owner:f.owner,phase:"ready",revision:2,lease,view:f.read().view};expect(current()).toBe(false);
 live={owner:{},phase:"pending",revision:0};expect(current()).toBe(false);
});

it.each([
  ["Polyline",[[0,0,0],[2,0,0],[2,3,0]],"finish",false,3],
  ["Polyline _Mode=Line",[[0,0,0],[2,0,0],[2,3,0]],"close",true,3],
  ["Rectangle",[[0,0,0],[2,3,0]],undefined,true,4],
  ["Rectangle _Center",[[0,0,0],[2,3,0]],undefined,true,4],
  ["Rectangle _3Point",[[0,0,0],[2,0,0],[2,3,0]],undefined,true,4],
  ["Polygon NumSides=4",[[0,0,0],[2,0,0]],undefined,true,4],
] as const)("authors interactive %s through one captured native object/curve transaction",async(command,points,finish,closed,count)=>{
  const f=dispatchFixture();await f.run(command);
  const mode=()=>f.interactiveSessionRef.current!;
  expect(mode()?.exactCurveConstruction).toBeDefined();
  expect(f.mint).toHaveBeenCalledTimes(1);
  const retired=mode().exactCurveConstruction!;
  for(let i=0;i<points.length;i++){
    const tool=mode().exactCurveConstruction!;
    if(i>0)expect(tool.preview([...points[i]])).not.toBeNull();
    expect(f.execute).not.toHaveBeenCalled();
    tool.point([...points[i]]);
  }
  if(finish==="finish")mode().exactCurveConstruction!.finish?.();
  if(finish==="close")mode().exactCurveConstruction!.text("C");
  retired.finish?.();await Promise.resolve();
  expect(f.execute).toHaveBeenCalledTimes(1);
  expect(f.execute.mock.calls[0][0]).toEqual(lease);
  expect(f.execute.mock.calls[0][1]).toMatchObject(wrapped({type:"polyline",id:expect.stringMatching(/^curve_/),closed,points:expect.any(Array)}));
  const native=f.execute.mock.calls[0][1] as {edit:{edit:{geometry:{points:unknown[]}}}};
  expect(native.edit.edit.geometry.points).toHaveLength(count);
  expect(f.interactiveSessionRef.current).toBeNull();
  expect(f.executeParsedBody).not.toHaveBeenCalled();
});
it.each(["aba","revision","document","locked","hidden","cancel"] as const)("layered Polyline %s retires pointer draft and cannot submit",async flag=>{
  const f=dispatchFixture();await f.run("Polyline");const first=f.interactiveSessionRef.current!.exactCurveConstruction!;
  first.point([0,0,0]);const second=f.interactiveSessionRef.current!.exactCurveConstruction!;
  second.point([2,0,0]);const done=f.interactiveSessionRef.current!.exactCurveConstruction!;
  const frozenSession=f.interactiveSessionRef.current!,cached=done.preview([2,3,0]);
  expect(cached).not.toBeNull();expect(exactPointDraftPreviewCurrentV2(frozenSession)).toBe(true);
  if(flag==="aba"){f.change({layerVersion:1,layerName:"Default"});f.change({layerVersion:2,layerName:"Walls"});}
  if(flag==="revision")f.change({lease:{...lease,revision:3}});
  if(flag==="document")f.change({session:{}});
  if(flag==="locked"||flag==="hidden"){const g=graph(),layers=g.layers.map((l,i)=>i===0?{...l,locked:flag==="locked",visible:flag!=="hidden"}:l);
    f.change({view:{...f.read().view!,documentGraph:{...g,layers}}});}
  if(flag==="cancel")f.interactiveSessionRef.current=null;
  // App uses the boolean external-store snapshot outside its cached preview.
  // The same mode + previously computed preview is invalidated, no cursor call.
  expect(exactPointDraftPreviewCurrentV2(frozenSession)?cached:null).toBeNull();
  expect(done.preview([2,3,0])).toBeNull();done.finish?.();await Promise.resolve();
  expect(f.execute).not.toHaveBeenCalled();expect(f.executeParsedBody).not.toHaveBeenCalled();
});
it.each(["Polyline _Mode=Arc"] as const)("does not promote %s to authored geometry",async cmd=>{
  const f=dispatchFixture();await f.run(cmd);expect(f.interactiveSessionRef.current).toBeNull();expect(f.execute).not.toHaveBeenCalled();expect(f.executeParsedBody).not.toHaveBeenCalled();
});
it.each(["Rectangle _Rounded","Polygon Star"] as const)("starts authored interactive session for %s",async cmd=>{
  const f=dispatchFixture();await f.run(cmd);expect(f.interactiveSessionRef.current).not.toBeNull();expect(f.execute).not.toHaveBeenCalled();expect(f.executeParsedBody).not.toHaveBeenCalled();
});
it("refuses unbound authored path and retains the old no-graph ordinary path",async()=>{
  const missing=dispatchFixture();missing.ports.captureLayerCreation=undefined;await missing.run("Polyline");
  expect(missing.interactiveSessionRef.current).toBeNull();expect(missing.execute).not.toHaveBeenCalled();
  const old=dispatchFixture();old.change({layerName:"Default",defaultWritable:true,view:{...old.read().view!,documentGraph:undefined}});old.ports.lineLayerReady=()=>true;
  await old.run("Polyline");expect(exactPointDraftPreviewCurrentV2(old.interactiveSessionRef.current)).toBe(true);
  expect(old.interactiveSessionRef.current!.exactCurveConstruction!.layerAuthorityCurrent).toBeUndefined();
  old.interactiveSessionRef.current!.exactCurveConstruction!.point([0,0,0]);
  old.interactiveSessionRef.current!.exactCurveConstruction!.point([2,0,0]);old.interactiveSessionRef.current!.exactCurveConstruction!.finish?.();await Promise.resolve();
  expect(old.execute.mock.calls).toEqual([[lease,{type:"polyline",id:expect.stringMatching(/^curve_/),closed:false,points:[{x:0,y:0,z:0},{x:2,y:0,z:0}]}]]);expect(old.mint).not.toHaveBeenCalled();
});

it("honors numeric length, in-command Undo and Close before a single authored native write",async()=>{
  const f=dispatchFixture();await f.run("Polyline");
  const input=()=>f.interactiveSessionRef.current!.exactCurveConstruction!;
  input().text("0,0,0");input().text("2m",[4,0,0]);input().point([5,9,0]);input().text("U");
  input().text("2m",[2,4,0]);expect(f.execute).not.toHaveBeenCalled();
  input().text("C");await Promise.resolve();
  expect(f.execute.mock.calls).toEqual([[lease,wrapped({type:"polyline",id:expect.stringMatching(/^curve_/),closed:true,points:[
    {x:0,y:0,z:0},{x:2,y:0,z:0},{x:2,y:2,z:0},
  ]})]]);
});
it.each(["missing","ambiguous","hidden","locked","unreadable","unavailable","macro","owned"] as const)("rejects %s before starting an authored Rectangle",async flag=>{
  const f=dispatchFixture(),g=graph();
  if(flag==="missing")f.change({layerName:"not a native layer"});
  if(flag==="ambiguous")f.change({view:{...f.read().view!,documentGraph:{...g,layers:[...g.layers,row(uuid(13),"Walls")]}}});
  if(flag==="hidden"||flag==="locked")f.change({view:{...f.read().view!,documentGraph:{...g,layers:g.layers.map((l,i)=>i===0?{...l,visible:flag!=="hidden",locked:flag==="locked"}:l)}}});
  if(flag==="unreadable")f.change({view:undefined});
  if(flag==="unavailable")f.change({view:{...f.read().view!,documentGraph:{status:"unavailable",code:"badRead"}}});
  const parsed=resolveSketchCommandInput("Rectangle",false,false,{})!;
  await runParsedCommandV2(f.ports,flag==="macro"?{...parsed,inMacro:true}:parsed,flag==="owned"?()=>true:undefined);
  expect(f.interactiveSessionRef.current).toBeNull();expect(f.execute).not.toHaveBeenCalled();expect(f.executeParsedBody).not.toHaveBeenCalled();
});

it("uses exact name or native UUID rather than guessing casefold collisions",()=>{
  const g=graph(),layers=[...g.layers,row(uuid(13),"WALLS")];
  const exact=fixture({...g,layers},"Walls"),upper=fixture({...g,layers},"WALLS"),ambiguous=fixture({...g,layers},"wAlLs"),byId=fixture({...g,layers},uuid(13));
  expect(requireReady(exact.capture()).wrap(line,lease)).toEqual({kind:"ready",command:wrapped(line,layer)});
  expect(requireReady(upper.capture()).wrap(line,lease)).toEqual({kind:"ready",command:wrapped(line,uuid(13))});
  expect(ambiguous.capture().kind).toBe("rejected");
  expect(requireReady(byId.capture()).wrap(line,lease)).toEqual({kind:"ready",command:wrapped(line,uuid(13))});
});
it.each(["rectangle","circle","arc","nurbs_curve","cylinder","sphere","cone","planar_srf","extrude_profile","loft_sections","box_mm"] as const)("wraps canonical native %s without modifying fields",kind=>{
  const capture=requireReady(fixture().capture()),geometry={type:kind,id:"native"};
  expect(capture.wrap(geometry,lease)).toEqual({kind:"ready",command:wrapped(geometry)});
});

it("bare Rhino PushPull claims a live native face-picker rather than reporting an absent legacy selection",async()=>{
  setViewportInteractionProfile("rhino");
  const f=dispatchFixture(),startExactPushPull=vi.fn(()=>true);
  // A real public synthetic Box + Point native read (M2 official WASM SHA
  // 44b00095e47ba83e03ce5d778a02825c1cd83c4cb14b826e5b4f2cbb61e24ca9).
  // The existing empty document refusal is correct; use an actual editable face.
  const view=projectKernelReadReplyV2(nativePushPullRead,lease);
  expect(view?.caches[0]?.bodyId).toBe("pushpull-box");
  f.change({view,layerName:"Default",defaultWritable:true});
  // Wire the same host start port as physical P/toolbar. A native document
  // without a preselection should enter face pick, not mutate or fall through.
  Object.assign(f.ports,{startExactPushPull});
  await f.run("PushPull");
  expect(startExactPushPull).toHaveBeenCalledOnce();
  expect(f.execute).not.toHaveBeenCalled();
  expect(f.executeParsedBody).not.toHaveBeenCalled();
});

describe("bare Line on a fresh Rhino document",()=>{
  function blankLine(){
    setViewportInteractionProfile("rhino");
    const f=dispatchFixture();
    f.change({layerName:"Default",defaultWritable:true,owner:undefined,view:undefined,lease:undefined});
    f.ports.exactEligible=()=>true; f.operation.locked=()=>false;
    const firstLease={...lease,revision:0};
    let resolve!:()=>void;
    f.operation.ensure.mockImplementation(()=>new Promise(r=>{resolve=()=>{
      f.change({owner:f.owner,lease:firstLease,view:{...firstLease,caches:[],curveCaches:[],pointCaches:[],unavailable:[],undoDepth:0,redoDepth:0} as KernelReadProjectionV2});
      r(f.owner);
    };}));
    return {f,release:()=>resolve(),mode:()=>f.interactiveSessionRef.current!};
  }
  it("retains immediate SketchUp input until the exact owner opens",async()=>{
    const {f,release,mode}=blankLine();
    setViewportInteractionProfile("sketchup");
    try{
      f.operation.active=()=>f.read().owner;
      const dispatch=f.run("Line");
      mode().exactDocumentText!("1,2,3");
      mode().exactDocumentText!("<2,0,0>");
      expect(mode().pickedPoints).toEqual([[3,2,3]]);
      release();await dispatch;
      expect(f.start).toHaveBeenCalledWith(expect.objectContaining({kind:"ready"}),true,[[1,2,3],[3,2,3]]);
      expect(f.executeParsedBody).not.toHaveBeenCalled();
    }finally{setViewportInteractionProfile("rhino");}
  });
  it.each(["second click","typed offset","cancel","document switch"] as const)("keeps the immediate first pick through %s",async variant=>{
    const {f,release,mode}=blankLine();
    const dispatch=f.run("Line"); // intentionally no await or animation frame before picking
    expect(mode().stepIndex).toBe(0);
    mode().exactCurveConstruction!.point([1,2,3]);
    expect(mode().pickedPoints).toEqual([[1,2,3]]);
    expect(f.operation.ensure).not.toHaveBeenCalled();
    expect(mode().exactCurveConstruction!.preview([1.6,2,3])?.guideLines).toMatchObject([{from:[1,2,3],to:[1.6,2,3]}]);
    if(variant==="typed offset")mode().exactCurveConstruction!.text("r600mm,0,0");
    else mode().exactCurveConstruction!.point([1.6,2,3]);
    expect(f.operation.ensure).toHaveBeenCalledOnce();
    expect(f.execute).not.toHaveBeenCalled();
    if(variant==="cancel")f.ports.setArraySession!(null);
    if(variant==="document switch")f.change({session:{}});
    release();await dispatch;await Promise.resolve();
    if(variant==="cancel"||variant==="document switch")expect(f.execute).not.toHaveBeenCalled();
    else expect(f.execute.mock.calls).toEqual([[{...lease,revision:0},
      {type:"line",id:expect.any(String),start:{x:1,y:2,z:3},end:{x:1.6,y:2,z:3}}]]);
    expect(f.executeParsedBody).not.toHaveBeenCalled();
  });
});

it("matches a large authored batch's complete identities, change receipt and projection",()=>{
 const entries=Array.from({length:10000},(_,n)=>({object_id:uuid(1000+n),
  geometry:{type:"point",id:`survey-${n}`,point:{x:n,y:0,z:0}}}));
 const command={type:"document_edit",edit:{kind:"create_on_layer_batch",edit:{layer,objects:entries}}};
 const identities=layerCreationIdentitiesV2(command);
 expect(identities).toHaveLength(entries.length);
 if(!identities)throw Error("missing identities");
 const change={document_changed:true,upserted:identities.map(i=>i.entityId),document_upserted:identities.map(i=>i.objectId),removed:[]};
 expect(matchesLayerCreationChangeV2(identities,{kind:"edited",change})).toBe(true);
 const objects=identities.map(i=>({id:i.objectId,entityId:i.entityId,layer:i.layer,owner:{kind:"model"},mode:"normal",material:null,material_source:"layer",name:""}));
 const projection={documentGraph:{...graph(),objects},pointCaches:identities.map(i=>({entityId:i.entityId}))};
 expect(matchesLayerCreationProjectionV2(identities,projection)).toBe(true);
 expect(matchesLayerCreationProjectionV2(identities,{...projection,documentGraph:{...projection.documentGraph,objects:[...objects,objects[0]]}})).toBe(false);
});

function firstTemplateFixture(){
  const f=dispatchFixture(),initialLease={...lease,revision:0};
  f.change({layerName:"Layer 02",lease:initialLease,view:{...f.read().view!,...initialLease,documentGraph:undefined,undoDepth:0}});
  f.ports.captureLayerCreation=allow=>captureExactLayerCreationV2(()=>({...f.read(),shellLayer:{name:"Layer 02",color:[17,129,201]}}),f.mint,allow);
  f.ports.exactEligible=()=>true;
  f.operation.ensure.mockResolvedValue(f.owner);
  return {...f,initialLease};
}
const firstTemplateObject=(geometry:unknown)=>({type:"document_edit",edit:{kind:"create_on_new_layer",edit:{
  layer:{...row(objectId,"Layer 02"),color:[17,129,201,0]},object_id:uuid(21),geometry,
}}});
it.each([
  ["Point 1,2,3",{type:"point",point:{x:1,y:2,z:3}}],
  ["Polyline Points=0,0,0|2,0,0|3,1,0",{type:"polyline",closed:false,points:[{x:0,y:0,z:0},{x:2,y:0,z:0},{x:3,y:1,z:0}]}],
  ["Rectangle Origin=0,0,0 Width=2 Height=3",{type:"rectangle",width:2,height:3}],
  ["Circle Center=1,2,0 Radius=2",{type:"circle",radius:2,placement:{origin:{x:1,y:2,z:0}}}],
])("dispatches %s as the first exact object on the real chosen template layer", async(command,geometry)=>{
  const f=firstTemplateFixture(); await f.run(command);
  f.interactiveSessionRef.current?.exactCurveConstruction?.finish?.();
  await Promise.resolve();
  expect(f.execute.mock.calls).toMatchObject([[f.initialLease,firstTemplateObject(geometry)]]);
  expect(f.mint).toHaveBeenCalledTimes(2);
});
it("passes the one captured template layer into native Box placement without recapturing",async()=>{
  const f=firstTemplateFixture();
  f.ports.runExactPrimitiveV2=(name,raw,argsOnly,_authorized,pinned,creation)=>runExactAppPrimitiveV2({
    name,raw,argsOnly,pinned,creation,units:"m",plane:WORLD_TOP_CPLANE,operation:f.operation as never,
    eligible:()=>true,canStart:()=>true,valid:()=>creation?.current()===true,pickAllowed:true,
    arm:vi.fn(),report:vi.fn(),id:()=>"first-box",
  });
  await f.run("Box Width=5m Depth=3m Height=4m");
  expect(f.execute.mock.calls).toEqual([[f.initialLease,firstTemplateObject({
    type:"box",id:"first-box",width:5,depth:3,height:4,placement:{
      origin:{x:-2.5,y:-1.5,z:-2},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1},
    },
  })]]);
  expect(f.mint).toHaveBeenCalledTimes(2);
});
it("routes a finished Curve through native preparation before its single first-layer publish",async()=>{
  const f=firstTemplateFixture();
  const controls=[{x:0,y:0,z:0},{x:3,y:0,z:0},{x:3,y:4,z:1},{x:5,y:5,z:2}];
  const prepareSurfaceFeature=vi.fn(async (_lease:typeof lease,request:{bodyId:string})=>({kind:"prepared",command:{
    type:"nurbs_curve",id:request.bodyId,degree:3,controls,knots:[0,0,0,0,1,1,1,1],
  }}));
  Object.assign(f.owner.controller,{prepareSurfaceFeature});
  await f.run("Curve Degree=3");
  for(const {x,y,z} of controls)f.interactiveSessionRef.current!.exactCurveConstruction!.point([x,y,z]);
  expect(f.execute).not.toHaveBeenCalled();
  f.interactiveSessionRef.current!.exactCurveConstruction!.finish?.();
  await Promise.resolve();await Promise.resolve();
  expect(prepareSurfaceFeature).toHaveBeenCalledWith(f.initialLease,expect.objectContaining({
    type:"curve_points",mode:"controls",degree:3,points:controls,
  }));
  expect(f.execute.mock.calls).toMatchObject([[f.initialLease,firstTemplateObject({type:"nurbs_curve",controls})]]);
});

it("keeps live Points picking on a fresh named template layer and publishes all three on one Enter",async()=>{
  setViewportInteractionProfile("rhino");
  const f=firstTemplateFixture();
  const put=()=>f.interactiveSessionRef.current!.exactCurveConstruction!;
  await f.run("Points");
  put().point([1,2,3]);
  put().text("w4m,5m,6m");
  put().point([-7,8,9]);
  put().text("Undo");
  put().point([1,2,3]);
  expect(f.interactiveSessionRef.current?.pickedPoints).toEqual([[1,2,3],[4,5,6],[1,2,3]]);
  expect(put().preview([11,12,13])?.markers).toEqual([[1,2,3],[4,5,6],[1,2,3],[11,12,13]]);
  expect(f.execute).not.toHaveBeenCalled();
  put().finish?.();
  await Promise.resolve();
  expect(f.execute).toHaveBeenCalledOnce();
  const [live,command]=f.execute.mock.calls[0];
  expect(live).toEqual(f.initialLease);
  const ids=layerCreationIdentitiesV2(command)!;
  expect(ids).toMatchObject([21,22,23].map(i=>({
    layer:objectId,objectId:uuid(i),kind:"point",provision:{name:"Layer 02",color:[17,129,201,0]},
  })));
  expect(new Set(ids.map(i=>i.entityId)).size).toBe(3);
  expect(command).toMatchObject({type:"document_edit",edit:{kind:"create_on_new_layer_batch",edit:{
    layer:{id:objectId,name:"Layer 02",color:[17,129,201,0]},
    objects:[[1,2,3],[4,5,6],[1,2,3]].map(([x,y,z],i)=>({
      object_id:ids[i].objectId,geometry:{type:"point",id:ids[i].entityId,point:{x,y,z}},
    })),
  }}});
});

it("keeps ordinary Points on Default as the existing single point_batch wire",async()=>{
  setViewportInteractionProfile("rhino");
  const f=dispatchFixture();
  f.change({layerName:"Default",defaultWritable:true,view:{...f.read().view!,documentGraph:undefined}});
  await f.run("Points");
  const current=()=>f.interactiveSessionRef.current!.exactCurveConstruction!;
  current().point([1,2,3]);current().point([1,2,3]);
  expect(f.execute).not.toHaveBeenCalled();
  current().finish?.();await Promise.resolve();
  expect(f.execute.mock.calls).toMatchObject([[lease,{type:"point_batch",points:[
    {id:expect.any(String),point:{x:1,y:2,z:3}},{id:expect.any(String),point:{x:1,y:2,z:3}},
  ]}]]);
  expect(f.mint).not.toHaveBeenCalled();
});

it("provisions writable shell Default when a ready native graph lacks Default",async()=>{
  setViewportInteractionProfile("rhino");
  const f=dispatchFixture();
  const onlyLayer01:Graph={...graph(),layers:[row(layer,"Layer 01",null)]};
  f.change({layerName:"Default",defaultWritable:true,view:{...f.read().view!,documentGraph:onlyLayer01}});
  f.ports.captureLayerCreation=allow=>captureExactLayerCreationV2(
    ()=>({...f.read(),shellLayer:{name:"Default",color:[198,110,58]}}),f.mint,allow,
  );
  const refused=f.ports.captureLayerCreation(false);
  expect(refused.kind).toBe("rejected");
  const ready=requireReady(f.ports.captureLayerCreation(true));
  expect(ready.authored).toBe(true);
  expect(ready.wrap(line,lease)).toEqual({kind:"ready",command:{type:"document_edit",edit:{
    kind:"create_on_new_layer",edit:{layer:{...row(objectId,"Default"),color:[198,110,58,0]},object_id:uuid(21),geometry:line},
  }}});
  // Without any native document graph, Default still uses the legacy unattached command path.
  const noGraph=captureExactLayerCreationV2(
    ()=>({...f.read(),view:{...f.read().view!,documentGraph:undefined},shellLayer:{name:"Default",color:[198,110,58]}}),
    vi.fn(()=>uuid(50)),true,
  );
  expect(requireReady(noGraph).authored).toBe(false);
  expect(requireReady(noGraph).wrap(line,lease)).toEqual({kind:"ready",command:line});
});
