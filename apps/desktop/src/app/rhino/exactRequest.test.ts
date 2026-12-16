import {expect,it,vi} from "vitest";
import {makeBox} from "../../core/geometry/meshBuilders";
import {ExactDocumentRegistry} from "./exactDocument";
import {createExactRequests,type ExactScope,type Display} from "./exactRequest";
import type {ExactOwner} from "./prismArchive";

// Kernel-shaped doubles isolate request ownership from geometry validation.
function fixture() {
  const owner=(x:number):ExactOwner=>({
    shellId:"b",volume:6,triangleFaceIds:Array(12).fill("b/face/z+"),
    archive:{version:2,unit:"m",body:{local:{shellId:"b",solid:{}},
      placement:{origin:[x,0,0],xAxis:[1,0,0],yAxis:[0,1,0],zAxis:[0,0,1]}}},
  });
  const mesh=(x:number)=>({...makeBox(1,2,3,{x,y:0,z:0}),id:"b",layer:"L"});
  const state:ExactScope={
    session:{},revision:0,mode:"extend",registry:ExactDocumentRegistry.from([owner(0)]),
    meshes:[mesh(0)],curves:[],selection:["b"],curveSelection:[],face:null,
    layers:[{name:"L",color:[0,0,0]}],activeLayer:"L",
    hidden:[],locked:[],deleted:[],hiddenCurves:[],lockedCurves:[],busy:false,mixed:false,extras:false,
  };
  const result={mesh:mesh(1),owner:owner(1),message:"moved"};
  const host={read:()=>state,commit:vi.fn(),log:vi.fn()};
  const solve=vi.fn(async()=>result),load=vi.fn(async()=>solve);
  let screen:Display=null;
  const show=vi.fn((d:Display)=>{screen=d;});
  return {host,load,solve,result,state,show,screen:()=>screen,request:createExactRequests(show,load)};
}
const command="ExactMove 1 0 0 Preview";

it.each([command,"ExactResize 1 Preview","ExactExtrude .2 Hole"])("refuses %s before loading or showing a ticket",text=>{
  const {host,load,state,show,request}=fixture();
  state.selection=[];
  request.dispatch(text,host);
  expect(host.log).toHaveBeenCalledWith("error",expect.stringContaining(text.split(" ")[0]+":"));
  expect(load).not.toHaveBeenCalled();
  expect(show).not.toHaveBeenCalled();
  expect(host.commit).not.toHaveBeenCalled();
});

it("commits the displayed patch and anchor exactly once, across every save alias",async()=>{
  const {host,solve,request,screen,result}=fixture();
  await request.dispatch(command,host);
  const ready=screen()!;
  expect(ready.candidate!.origins!.get("b")).toEqual([1,0,0]);
  expect(ready.candidate!.patch.sceneMeshes[0]).toBe(result.mesh);
  for(const save of ["Save","SaveAs","SaveProject","SaveACopy"]) {
    expect(request.dispatch(save,host)).toBeUndefined();
    expect(screen()).toBe(ready);
    expect(host.commit).not.toHaveBeenCalled();
  }
  request.confirm(ready.ticket);
  request.confirm(ready.ticket);
  expect(host.commit).toHaveBeenCalledTimes(1);
  expect(host.commit.mock.calls[0]![0]).toBe(ready.candidate!.patch);
  expect(solve).toHaveBeenCalledTimes(1);
});

it("superseded cold requests never dispatch, publish errors or clear a newer preview",async()=>{
  const {host,solve,request,screen}=fixture();
  const old=request.dispatch(command,host);
  const next=request.dispatch(command,host);
  const ticket=screen()!.ticket;
  await Promise.all([old,next]);
  expect(screen()!.ticket).toBe(ticket);
  expect(screen()!.candidate).toBeDefined();
  expect(solve).toHaveBeenCalledTimes(1);
  expect(host.log).not.toHaveBeenCalled();
});

it.each(["selection","lock","open"])("refuses a stale confirmation after %s without needing a render",async change=>{
  const {host,state,request,screen}=fixture();
  await request.dispatch(command,host);
  const ticket=screen()!.ticket;
  if(change==="selection") state.selection=["b"];
  if(change==="lock") state.locked=["b"];
  if(change==="open") state.session={};
  request.confirm(ticket);
  expect(host.commit).not.toHaveBeenCalled();
  expect(host.log).not.toHaveBeenCalled();
  expect(screen()).toBeNull();
});

it.each(["locked","hidden","mixed","layer","selection"] as const)("rechecks canonical whole-object Move before confirm: %s",async issue=>{
  const {host,state,result}=fixture();
  // This is an ownership fixture, not a geometry validation double.
  const target=(x:number)=>({...result.owner,archive:{version:"canonical" as const,body:{
    format:"tomo.brep/1",shell:{id:"b"},placement:{origin:{x,y:0,z:0}},
  } as import("../../api/canonicalKernel").CanonicalBody}});
  state.registry=ExactDocumentRegistry.from([target(0)]);
  const output={...result,owner:target(1)};
  let visible:Display=null;
  const slot=createExactRequests(d=>{visible=d;},async()=>async()=>output);
  const read=():Display=>visible;
  await slot.dispatch(command,host);
  const ready=read()!;
  expect(ready.candidate!.origins!.get("b")).toEqual([1,0,0]);
  if(issue==="locked"||issue==="hidden")state[issue]=["b"];
  if(issue==="layer")state.layers[0]!.layerHidden={meshIds:["b"],curveIds:[]};
  if(issue==="mixed")state.mixed=true;
  if(issue==="selection")state.selection=["b"];
  slot.confirm(ready.ticket);
  expect(host.commit).not.toHaveBeenCalled();
});

it.each(["frame","hidden","locked","mixed"] as const)("drops an in-flight CPlane extrusion after %s changes",async issue=>{
  const {state,host,result}=fixture();
  state.registry=null;state.meshes=[];state.selection=[];
  state.cplane={name:"3-Point",origin:[0,0,0],xAxis:[1,0,0],yAxis:[0,0,1]};
  state.curves=[{id:"wall",layer:"L",kind:"Polyline",closed:true,
    points:[{x:0,y:0,z:0},{x:2,y:0,z:0},{x:2,y:0,z:1}]}];
  state.curveSelection=["wall"];
  let release!:()=>void;
  const wait=new Promise<void>(resolve=>{release=resolve;});
  const solve=vi.fn(async()=>{await wait;return result;});
  const slot=createExactRequests(()=>{},async()=>solve);
  const pending=slot.dispatch("ExactExtrude .2 CPlane",host);
  await Promise.resolve();
  expect(solve).toHaveBeenCalledTimes(1);
  if(issue==="frame") state.cplane={...state.cplane,origin:[0,1e-8,0]};
  if(issue==="hidden") state.hiddenCurves=["wall"];
  if(issue==="locked") state.lockedCurves=["wall"];
  if(issue==="mixed") state.mixed=true;
  release();await pending;
  expect(host.commit).not.toHaveBeenCalled();
  expect(host.log).not.toHaveBeenCalled();
});

it("dispatches a typed mixed resize only for the picked exact owner, without deleting ordinary curves",async()=>{
  const {state,host,result}=fixture();
  const owner=(volume:number):import("./canonicalArchive").DocumentOwner=>({...result.owner,volume,archive:{version:"canonical",body:{
    format:"tomo.brep/1",shell:{id:"b"},placement:{origin:{x:0,y:0,z:0}},
  } as import("../../api/canonicalKernel").CanonicalBody}});
  const ordinary={...makeBox(1,2,3,{x:-8,y:0,z:0}),id:"ordinary",layer:"L"};
  const line={id:"loose-line",kind:"Line" as const,closed:false,points:[{x:0,y:0,z:0},{x:1,y:1,z:0}]};
  state.registry=ExactDocumentRegistry.fromMixed([owner(6)]);
  state.selection=[];
  state.meshes=[ordinary,state.meshes[0]!];
  state.curves=[line];
  const pick={kind:"face" as const,meshId:"b",triangleIndices:[0],vertexIndices:[0,1,2],
    normal:[0,0,1] as [number,number,number],centroid:[0,0,1] as [number,number,number],area:6};
  state.face=pick;
  state.pick={current:()=>true};
  const output={...result,owner:owner(7)};
  const solver=vi.fn(async()=>output);
  const request=createExactRequests(()=>{},async()=>solver);
  await request.dispatch("ExactResize 1",host);
  expect(solver).toHaveBeenCalledTimes(1);
  const patch=vi.mocked(host.commit).mock.calls[0]?.[0];
  expect(patch?.exactRegistry.scope).toBe("mixed");
  expect(patch?.sceneMeshes[0]).toBe(ordinary);
  expect(patch?.sceneMeshes[1]).toBe(output.mesh);
  expect(patch).not.toHaveProperty("sceneCurves");
  state.face={...pick,meshId:ordinary.id};
  await request.dispatch("ExactResize 1",host);
  state.face=null;
  state.selection=["b"];
  await request.dispatch("ExactMove 1 0 0",host);
  expect(solver).toHaveBeenCalledTimes(1);
  expect(host.commit).toHaveBeenCalledTimes(1);
});
