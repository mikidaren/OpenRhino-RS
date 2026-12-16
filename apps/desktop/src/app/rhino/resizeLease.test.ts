import {expect,it,vi} from "vitest";
import type {CanonicalBody} from "../../api/canonicalKernel";
import type {HandleHost} from "../../api/canonicalHandles";
import {makeBox} from "../../core/geometry/meshBuilders";
import {DocumentStore} from "../documentStore";
import {ExactDocumentRegistry} from "./exactDocument";
import type {ExactScope,Host} from "./exactRequest";
import {ResizeRuntime} from "./resizeLease";

// Transport doubles exercise the CAS boundary. The browser smoke uses
// Worker receipts from the actual paired, migrated Rust bodies.
function setup(sampleDistance=-.05, base=false){
  const mesh={...makeBox(2,3,1,{x:0,y:0,z:.5}),id:"a",layer:"L"};
  const placement={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
  // Compact transport graph; real Rust/WASM verifies the complete shell.
  const body:CanonicalBody={format:"tomo.brep/1",shell:{id:"a",topFace:"top",faces:["top"]},placement,
    vertices:[{id:"base",point:[0,0,0]},{id:"up",point:[0,0,1]}],
    edges:[{id:"rise",start:"base",end:"up"}],coedges:[],
    loops:[{id:"rim",first:"use",inner:false}],faces:[{id:"top",loops:["rim"]}],
  };
  const triangleFaceIds=Array(12).fill("top");
  if(base) {
    body.shell.faces.push("back");
    body.faces.push({id:"back",loops:["back-rim"]});
    body.loops.push({id:"back-rim",first:"use0",inner:false});
    body.vertices.push({id:"base1",point:[1,0,0]},{id:"base2",point:[0,1,0]});
    for(const [i,start,end] of [[0,"base","base1"],[1,"base1","base2"],[2,"base2","base"]] as const) {
      body.edges.push({id:"edge"+i,start,end});
      body.coedges.push({id:"use"+i,edge:"edge"+i,reversed:false,next:"use"+((i+1)%3),twin:"side"+i});
    }
    triangleFaceIds[0]="back";
  }
  const registry=ExactDocumentRegistry.from([{shellId:"a",volume:6,archive:{version:"canonical",body},triangleFaceIds}]);
  const state:ExactScope={
    session:{},revision:0,mode:"extend",registry,meshes:[mesh],curves:[],selection:[],curveSelection:[],
    face:{kind:"face",meshId:"a",triangleIndices:[0],vertexIndices:[],area:6,normal:[0,0,base?-1:1],centroid:[0,0,base?0:1]},
    pick:{current:()=>true},layers:[{name:"L",color:[0,0,0]}],activeLayer:"L",
    hidden:[],locked:[],deleted:[],hiddenCurves:[],lockedCurves:[],busy:false,mixed:false,extras:false,
  };
  const commit=vi.fn<Host["commit"]>(patch=>{
    state.registry=patch.exactRegistry;state.meshes=patch.sceneMeshes;state.revision++;
  });
  const host={read:()=>state,commit,log:vi.fn()};
  let ack!:()=>void;
  const height=1+sampleDistance, nextMesh=makeBox(2,3,height,{x:0,y:0,z:height/2});
  const movedPlacement=structuredClone(placement);
  if(base) movedPlacement.origin.z=1-height;
  const display={volume:6*height,placement:movedPlacement,triangleFaceIds,mesh:{
    positions:new Float32Array(nextMesh.positions.flat()),normals:new Float32Array(nextMesh.normals.flat()),
    edges:new Float32Array(nextMesh.edges.flat()),indices:new Uint32Array(nextMesh.indices),
  }};
  const candidate=structuredClone(body);
  candidate.vertices[1]!.point[2]=height;
  candidate.placement=structuredClone(movedPlacement);
  const payload={...structuredClone(display),body:candidate};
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

it.each(["archive", "edge", "older drag sample"])(
  "does not save a matching preview whose acknowledgement has the wrong %s",async reason=>{
    const distance=reason==="older drag sample" ? -.125 : -.05;
    const {state,start,ack,commit,payload}=setup(distance);
    const before=state.registry;
    const lease=start();
    await lease.preview(distance);
    if (reason==="archive") payload.body.vertices[1]!.point[2]=1;
    if (reason==="edge") payload.body.edges[0]!.start="up";
    if (reason==="older drag sample") payload.body.vertices[1]!.point[2]=.95;
    const pending=lease.confirm();
    ack();
    await expect(pending).rejects.toThrow("rejected");
    expect(commit).not.toHaveBeenCalled();
    expect(state.registry).toBe(before);
  });

it("accepts a matching confirmation for the current drag sample",async()=>{
  const {start,ack,commit}=setup(-.125);
  const lease=start();
  await lease.preview(-.125);
  const pending=lease.confirm();
  ack();
  await pending;
  expect(commit).toHaveBeenCalledTimes(1);
});

it("accepts a base preview without publishing, then confirms the shifted graph exactly once",async()=>{
  const {state,start,ack,commit}=setup(-.05,true);
  const initial=state.registry;
  const lease=start();
  await lease.preview();
  expect(state.registry).toBe(initial);
  const pending=lease.confirm();
  ack();await pending;
  expect(commit).toHaveBeenCalledTimes(1);
  expect(state.registry!.origins.get("a")?.[2]).toBeCloseTo(.05,12);
});

it("a shifted base preview cannot publish an archive with the old origin",async()=>{
  const {state,start,ack,commit,payload}=setup(-.05,true);
  const before=state.registry;
  const lease=start();await lease.preview();
  payload.body.placement.origin.z=0;
  const pending=lease.confirm();
  ack();await expect(pending).rejects.toThrow("rejected");
  expect(commit).not.toHaveBeenCalled();
  expect(state.registry).toBe(before);
});

function mixedSetup(){
  const fixture=setup(),{state,commit}=fixture;
  const canonical=state.meshes[0]!,owner=state.registry!.get(canonical.id)!;
  const ordinary={...makeBox(2,3,1,{x:-7,y:4,z:.5}),id:"ordinary",layer:"L"};
  const curve={id:"loose-line",kind:"Line" as const,closed:false,points:[{x:1,y:2,z:0},{x:4,y:2,z:0}]};
  const store=new DocumentStore<null>(),capture=()=>null,publish=()=>{};
  expect(store.commit({exactRegistry:ExactDocumentRegistry.fromMixed([owner]),sceneMeshes:[ordinary,canonical],
    sceneCurves:[curve]},capture,publish,"replace")).toBe(true);
  const sync=()=>{
    const scene=store.getSnapshot();
    Object.assign(state,{session:store.session,revision:store.revision,registry:scene.exactRegistry,
      meshes:scene.sceneMeshes,curves:scene.sceneCurves});
  };
  commit.mockImplementation(patch=>{
    expect(store.commit(patch,capture,publish)).toBe(true);
    sync();
  });
  sync();
  return {...fixture,store,ordinary,canonical,curve,capture,publish,sync};
}

it("replaces only the picked canonical cache in a mixed scene through one acknowledged commit",async()=>{
  const {state,start,ack,store,ordinary,canonical,curve,commit,capture,publish}=mixedSetup();
  const before=store.getSnapshot();
  const lease=start();
  const display=await lease.preview();
  expect(display.patch.sceneMeshes[0]).toBe(ordinary);
  expect(display.patch.sceneMeshes[1]).not.toBe(canonical);
  expect(store.getSnapshot()).toBe(before);
  const pending=lease.confirm();
  ack();
  await pending;
  expect(commit).toHaveBeenCalledTimes(1);
  expect(store.revision).toBe(2);
  expect(store.getSnapshot().exactRegistry?.scope).toBe("mixed");
  expect(state.meshes[0]).toBe(ordinary);
  expect(store.getSnapshot().sceneCurves[0]).toBe(curve);
  expect(store.undo(capture,publish)).toBe(true);
  expect(store.getSnapshot().exactRegistry).toBe(before.exactRegistry);
  expect(store.getSnapshot().sceneMeshes[1]).toBe(canonical);
  expect(store.undo(capture,publish)).toBe(false);
});

it("rejects an ordinary target and late acknowledgement after an ordinary neighbour changes",async()=>{
  const {state,start,ack,store,ordinary,commit,capture,sync}=mixedSetup();
  const exactPick=state.face!;
  state.face={...exactPick,meshId:ordinary.id};
  expect(start).toThrow(/exact face/);
  state.face=exactPick;
  const lease=start();
  await lease.preview();
  const pending=lease.confirm();
  const moved=structuredClone(ordinary);
  moved.positions[0]![0]+=1;
  expect(store.updateLegacy({sceneMeshes:[moved,state.meshes[1]!]},capture)).toBe(true);
  sync();
  ack();
  await expect(pending).rejects.toThrow("rejected");
  expect(commit).not.toHaveBeenCalled();
  expect(store.getSnapshot().sceneMeshes[0]).toBe(moved);
});
