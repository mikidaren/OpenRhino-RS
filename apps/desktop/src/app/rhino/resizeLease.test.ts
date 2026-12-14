import {expect,it,vi} from "vitest";
import type {CanonicalBody} from "../../api/canonicalKernel";
import type {HandleHost} from "../../api/canonicalHandles";
import {makeBox} from "../../core/geometry/meshBuilders";
import {ExactDocumentRegistry} from "./exactDocument";
import type {ExactScope,Host} from "./exactRequest";
import {ResizeRuntime} from "./resizeLease";

// Transport doubles exercise the CAS boundary. The browser smoke uses
// Worker receipts from the actual paired, migrated Rust bodies.
function setup(){
  const mesh={...makeBox(2,3,1,{x:0,y:0,z:.5}),id:"a",layer:"L"};
  const placement={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
  const body={format:"tomo.brep/1",shell:{id:"a",faces:["top"]},placement} as CanonicalBody;
  const triangleFaceIds=Array(12).fill("top");
  const registry=ExactDocumentRegistry.from([{shellId:"a",volume:6,archive:{version:"canonical",body},triangleFaceIds}]);
  const state:ExactScope={
    session:{},revision:0,mode:"extend",registry,meshes:[mesh],curves:[],selection:[],curveSelection:[],
    face:{kind:"face",meshId:"a",triangleIndices:[0],vertexIndices:[],area:6,normal:[0,0,1],centroid:[0,0,1]},
    pick:{current:()=>true},layers:[{name:"L",color:[0,0,0]}],activeLayer:"L",
    hidden:[],locked:[],deleted:[],hiddenCurves:[],lockedCurves:[],busy:false,mixed:false,extras:false,
  };
  const commit=vi.fn<Host["commit"]>(patch=>{
    state.registry=patch.exactRegistry;state.meshes=patch.sceneMeshes;state.revision++;
  });
  const host={read:()=>state,commit,log:vi.fn()};
  let ack!:()=>void;
  const display={volume:5,placement,triangleFaceIds,mesh:{
    positions:new Float32Array(mesh.positions.flat()),normals:new Float32Array(mesh.normals.flat()),
    edges:new Float32Array(mesh.edges.flat()),indices:new Uint32Array(mesh.indices),
  }};
  const payload={...structuredClone(display),body};
  const create=vi.fn((bridge:HandleHost)=>({
    close:vi.fn(),preview:async()=>({...display,ticket:"t"}),
    commit:async()=>{
      const base=bridge.current();
      await new Promise<void>(resolve=>{ack=resolve;});
      if(!bridge.compareAndSwap(base,"a",payload)) throw Error("rejected");
    },
  }));
  const runtime=new ResizeRuntime(create);
  const start=()=>runtime.start("ExactResize -.05",host,()=>true);
  return {state,commit,create,start,payload,runtime,host,ack:()=>ack()};
}

it.each(["lock","hidden","selection","layer","generation","revision","face","mode","buffer","cancel"])(
  "late receipt cannot publish after %s",async reason=>{
    const {state,commit,start,ack,payload}=setup();
    const lease=start();await lease.preview();
    const pending=lease.confirm();
    if(reason==="lock") state.locked=["a"];
    if(reason==="hidden") state.hidden=["a"];
    if(reason==="selection") state.selection=["a"];
    if(reason==="layer") state.layers[0]!.layerLocked={meshIds:["a"],curveIds:[]};
    if(reason==="generation") state.session={};
    if(reason==="revision") state.revision++;
    if(reason==="face") state.face=structuredClone(state.face);
    if(reason==="mode") state.mode="extrude";
    if(reason==="buffer") payload.mesh.positions[0]=42;
    if(reason==="cancel") lease.close();
    ack();await expect(pending).rejects.toThrow("rejected");
    expect(commit).not.toHaveBeenCalled();
  });

it("only a matching receipt transfers an immutable graph once, reusing the acknowledged client",async()=>{
  const {state,start,commit,ack,payload,create}=setup();
  const lease=start();
  const display=await lease.preview();
  expect(display.patch).not.toHaveProperty("exactRegistry");
  const pending=lease.confirm();
  await expect(lease.confirm()).rejects.toThrow();
  expect(commit).not.toHaveBeenCalled();
  ack();await pending;
  expect(commit).toHaveBeenCalledTimes(1);
  expect(state.registry!.projectBodies().canonicalBodies![0]).toBe(payload.body);
  expect(Object.isFrozen(payload.body.shell.faces)).toBe(true);
  expect(state.meshes).toEqual(display.patch.sceneMeshes);
  lease.close();
  const next=start();await next.preview();
  expect(create).toHaveBeenCalledTimes(1);
  next.close();
});

it("cannot borrow an idle lease for a different document at the same revision",async()=>{
  const {start,ack,runtime,create}=setup();
  const first=start();await first.preview();
  const pending=first.confirm();
  ack();await pending;
  const other=setup();
  other.state.revision=1;
  const next=runtime.start("ExactResize -.05",other.host,()=>true);
  await next.preview();
  expect(create).toHaveBeenCalledTimes(2);
  next.close();
});
