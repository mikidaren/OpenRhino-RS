import {afterEach, beforeEach, expect, it, vi} from "vitest";
import type {CanonicalBody} from "../../api/canonicalKernel";
import {makeBox} from "../../core/geometry/meshBuilders";
import {ExactDocumentRegistry} from "./exactDocument";
import {createExactRequests,type ExactScope,type Display} from "./exactRequest";

const solve=vi.hoisted(()=>vi.fn());
vi.mock("./prismPilot",()=>({solveOpening:solve}));
beforeEach(()=>{vi.resetAllMocks();vi.stubGlobal("__CANONICAL_KERNEL__",true);});
afterEach(()=>vi.unstubAllGlobals());

const command="ExactOpenRect 2.2,.9 3.2,2.1 Preview";
function fixture() {
  // Ownership doubles only. Rust checks the profile and computes the actual cut.
  const owner=(id:string)=>({shellId:id,volume:3.96,triangleFaceIds:["t","t",...Array(10).fill("side")],
    archive:{version:"canonical" as const,body:{format:"tomo.brep/1",shell:{id,topFace:"t"},
      placement:{origin:{x:2,y:0,z:0}}} as CanonicalBody}});
  const mesh=(id:string)=>({...makeBox(6,3.3,.2,{x:0,y:0,z:.1}),id,layer:"L"});
  const state:ExactScope={
    session:{},revision:1,mode:"extend",registry:ExactDocumentRegistry.from([owner("a"),owner("b")]),
    meshes:[mesh("b"),mesh("a")],curves:[],selection:[],curveSelection:[],
    face:{kind:"face",triangleIndices:[1,0],meshId:"a",normal:[0,0,1],vertexIndices:[],area:1,centroid:[0,0,0]},
    pick:{current:()=>true},layers:[{name:"L",color:[0,0,0]}],activeLayer:"L",
    hidden:[],locked:[],deleted:[],hiddenCurves:[],lockedCurves:[],busy:false,mixed:false,extras:false,
  };
  const host={read:()=>state,commit:vi.fn(),log:vi.fn()};
  const result={mesh:mesh("a"),owner:{...owner("a"),volume:3.72}};
  solve.mockResolvedValue(result);
  let display:Display=null;
  const slot=createExactRequests(d=>{display=d;});
  return {slot,host,state,result,screen:()=>display};
}

it("requires opt-in, ordered local metres, explicit Preview and a single live top pick",async()=>{
  const {slot,host,state,screen}=fixture();
  vi.stubGlobal("__CANONICAL_KERNEL__",false);
  expect(slot.dispatch(command,host)).toBeUndefined();
  vi.stubGlobal("__CANONICAL_KERNEL__",true);
  for(const raw of ["1,1 2,2","2,2 1,1 Preview","1m,1 2,2 Preview","1,1 2,2 Preview extra"])
    await slot.dispatch("ExactOpenRect "+raw,host);
  for(const ids of [[2],[0,2],[],[-1]]) {
    state.face!.triangleIndices=ids;
    await slot.dispatch(command,host);
  }
  state.face!.triangleIndices=[0];
  state.curves=[{id:"raw",kind:"Polyline",closed:true,points:[]}];
  await slot.dispatch(command,host);
  expect(solve).not.toHaveBeenCalled();
  expect(host.commit).not.toHaveBeenCalled();
  expect(screen()).toBeNull();
});

it("keeps neighbours and commits the displayed candidate once, never on Save",async()=>{
  const {slot,host,state,result,screen}=fixture();
  await slot.dispatch(command,host);
  const {ticket,candidate}=screen()!;
  expect(solve).toHaveBeenCalledWith(expect.objectContaining({op:"openRectThrough",shellId:"a",faceId:"t",
    localMin:[2.2,.9],localMax:[3.2,2.1],body:state.registry!.get("a")!.archive.body}),"L");
  slot.dispatch("Save",host);
  expect(host.commit).not.toHaveBeenCalled();
  slot.confirm(ticket);slot.confirm(ticket);
  expect(host.commit).toHaveBeenCalledTimes(1);
  const patch=host.commit.mock.calls[0][0];
  expect(patch).toBe(candidate!.patch);
  expect(patch.sceneMeshes[0]).toBe(state.meshes[0]);
  expect(patch.sceneMeshes[1]).toBe(result.mesh);
  expect(patch.exactRegistry.get("b")).toBe(state.registry!.get("b"));
  expect(state.registry!.get("a")!.volume).toBe(3.96);
});

it("drops stale results before preview and on confirmation",async()=>{
  const changes:((s:ExactScope)=>void)[]=[
    s=>{s.revision++;}, s=>{s.session={};}, s=>{s.face=null;}, s=>{s.pick=undefined;},
    s=>{s.selection=["b"];}, s=>{s.locked=["a"];}, s=>{s.hidden=["a"];}, s=>{s.mixed=true;},
    s=>{s.layers[0].layerLocked={meshIds:[],curveIds:[]};},
  ];
  for(const change of changes) for (const late of [true,false]) {
    const {slot,host,state,result,screen}=fixture();
    if(late) solve.mockImplementationOnce(async()=>{change(state);return result;});
    await slot.dispatch(command,host);
    if(!late){change(state);slot.confirm(screen()!.ticket);}
    expect(screen()).toBeNull();
    expect(host.commit).not.toHaveBeenCalled();
  }
});

it("Esc, Rust rejection and unchanged volume never publish",async()=>{
  const {slot,state,host,screen,result}=fixture();
  await slot.dispatch(command,host);
  const ticket=screen()!.ticket;
  slot.cancel();slot.confirm(ticket);
  solve.mockRejectedValueOnce(Error("unsupportedGeometry"));
  await slot.dispatch(command,host);
  expect(host.log).toHaveBeenCalledWith("error",expect.stringContaining("unsupportedGeometry"));
  result.owner.volume=state.registry!.get("a")!.volume;
  await slot.dispatch(command,host);
  expect(host.commit).not.toHaveBeenCalled();
  expect(screen()).toBeNull();
});
