import {describe,expect,it,vi} from "vitest";
import {captureExactLayerCreationV2,captureIndependentLayerCreationGuardV2} from "./exactLayerCreationV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
import type {InteractiveSessionState} from "../types/blueprint";
import {WORLD_TOP_CPLANE} from "../viewport/cplane";
import {startExactPointCommandV2} from "./exactPointCommandV2";
import {standalonePointV2} from "./standalonePointV2";
import {executeExactAppCommandV2} from "./exactAppSessionV2";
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
  const mint=vi.fn(()=>objectId),capture=()=>captureExactLayerCreationV2(()=>state,mint);
  const operation={active:()=>state.owner,current:()=>state.lease,locked:()=>true,ensure:vi.fn()};
  return {owner,execute,mint,capture,operation,read:()=>state,change:(patch:Partial<typeof state>)=>{state={...state,...patch}}};
}
function requireReady(c:ReturnType<typeof captureExactLayerCreationV2>){
  if(c.kind!=="ready")throw Error(c.reason);return c;
}
const line={type:"line",id:"curve-x",start:{x:0,y:0,z:0},end:{x:2,y:0,z:0}};
const wrapped=(geometry:unknown,layerId=layer)=>({type:"document_edit",edit:{kind:"create_on_layer",edit:{layer:layerId,object_id:objectId,geometry}}});
describe("native authored layer capture",()=>{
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
    const layers=flag==="ambiguous"?[parent,child,row(uuid(12)," walls ")]:flag==="missing"?[parent]:
      flag==="hidden"?[parent,{...child,visible:false}]:flag==="locked"?[parent,{...child,locked:true}]:
      flag==="ancestorHidden"?[{...parent,visible:false},child]:flag==="ancestorLocked"?[{...parent,locked:true},child]:
      flag==="orphan"?[{...child,parent:uuid(99)}]:flag==="loop"?[{...parent,parent:layer},child]:[parent,child,row(layer,"Other")];
    const f=fixture({...g,layers});expect(f.capture().kind).toBe("rejected");expect(f.mint).not.toHaveBeenCalled();
  });
  it("does not revive A→B→A or a changed owner, document, revision, selection or group context",()=>{
    const mutations=[(f:ReturnType<typeof fixture>)=>{f.change({layerName:"Default",layerVersion:1});f.change({layerName:"Walls",layerVersion:2});},
      (f:ReturnType<typeof fixture>)=>f.change({owner:{}}),(f:ReturnType<typeof fixture>)=>f.change({workspaceRevision:11}),
      (f:ReturnType<typeof fixture>)=>f.change({lease:{...lease,revision:3}}),(f:ReturnType<typeof fixture>)=>f.change({selectionVersion:2}),
      (f:ReturnType<typeof fixture>)=>f.change({session:{}}),(f:ReturnType<typeof fixture>)=>f.change({grouped:true})];
    for(const mutate of mutations){const f=fixture(),c=requireReady(f.capture());mutate(f);expect(c.current()).toBe(false);expect(c.wrap(line,lease).kind).toBe("rejected");}
  });
  it("permits only legacy writable Default without a graph; refuses multi-point authored creation",()=>{
    const absent=fixture(undefined,"Default"); absent.change({view:{...absent.read().view!,documentGraph:undefined}});
    expect(requireReady(absent.capture()).wrap(line,lease)).toEqual({kind:"ready",command:line});expect(absent.mint).not.toHaveBeenCalled();
    const noNative=fixture();noNative.change({view:{...noNative.read().view!,documentGraph:undefined}});expect(noNative.capture().kind).toBe("rejected");
    const f=fixture();expect(requireReady(f.capture()).wrap({type:"point_batch",points:[]},lease).kind).toBe("rejected");
    const unavailable=fixture(graph(),"Default");unavailable.change({view:{...unavailable.read().view!,documentGraph:{status:"unavailable",code:"failed"}}});expect(unavailable.capture().kind).toBe("rejected");
  });
  it("runs actual Point state machine and one wrapped RPC; invalidated selection/multi-point never dispatch",async()=>{
    for(const flag of ["one","stale","two"]){
      const f=fixture(),creation=requireReady(f.capture());let session:InteractiveSessionState|null=null;
      startExactPointCommandV2(standalonePointV2,{name:"Point",raw:"",context:{id:"point-x",plane:WORLD_TOP_CPLANE,units:"m"},
        operation:f.operation as never,eligible:()=>true,current:creation.current,creation,session:()=>session,setSession:s=>{session=s;},log:vi.fn()});
      const mode=()=>session as unknown as InteractiveSessionState;
      mode().exactCurveConstruction!.point([1,2,3]);
      if(flag==="stale")f.change({selectionVersion:2});
      if(flag==="two")mode().exactCurveConstruction!.point([4,5,6]);
      mode().exactCurveConstruction!.finish?.();await Promise.resolve();
      if(flag==="one")expect(f.execute.mock.calls).toEqual([[lease,wrapped({type:"point",id:"point-x",point:{x:1,y:2,z:3}})]]);
      else expect(f.execute).not.toHaveBeenCalled();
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
  const unsupported=dispatchFixture();await unsupported.run("Polyline");
  expect(unsupported.execute).not.toHaveBeenCalled();expect(unsupported.executeParsedBody).not.toHaveBeenCalled();expect(unsupported.log).toHaveBeenCalledWith("info",expect.stringContaining("native layer creation is not supported"));
});

it.each(["Polyline","Points","Plane","Sphere Diameter","Sphere","Box Width=2m Depth=3m Height=4m","Circle Radius=2m","ExtrudeContour","PlanarSrf {}"])
 ("refuses unsupported independent %s even on native Default before a draft or RPC",async command=>{
  const f=dispatchFixture();f.change({layerName:"Default",defaultWritable:true});f.ports.lineLayerReady=()=>true;
  await f.run(command);
  expect(f.log).toHaveBeenCalledWith("info",expect.stringContaining("native layer creation is not supported"));
  expect(f.interactiveSessionRef.current).toBeNull();
  expect(f.execute).not.toHaveBeenCalled();expect(f.executeParsedBody).not.toHaveBeenCalled();
  expect(f.primitive).not.toHaveBeenCalled();expect(f.contour).not.toHaveBeenCalled();expect(f.m2).not.toHaveBeenCalled();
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
