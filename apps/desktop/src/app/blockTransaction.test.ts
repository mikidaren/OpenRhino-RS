import { guardBlockCopy } from "./guardBlockCopy";
import { beginBlockGumball } from "./blockGumball";
import { buildGumballSnapshot,buildGumballTransformDelta } from "../viewport/gumball";
import { Object3D } from "three";
import { describe,it,expect } from "vitest";
import type { GumballTransformDelta,TriMeshData } from "../types/blueprint";
import { deserializeTomo3DProject,serializeTomo3DProjectStrict } from "../core/projectIO";
import { prepareBlockEdit,restoreBlockLinks,type BlockEditContext,type BlockScene } from "./blockTransaction";

const rotate:GumballTransformDelta={mode:"rotate",pivot:[0,0,0],rotateDeg:[0,0,90],translate:[0,0,0],scale:[1,1,1]};
function windowScene():BlockScene {
  const mesh=(id:string,x:number):TriMeshData=>({
    id,name:"same",layer:"Default",color:[255,255,255],normals:[[0,0,1],[0,0,1],[0,0,1]],
    positions:[[x,0,0],[x+2,0,0],[x,2,0]],indices:[0,1,2],edges:[[x,0,0],[x+2,0,0]],
  });
  return {
    sceneMeshes:[mesh("a",3),mesh("b",6),mesh("c",9)],sceneCurves:[],
    blocks:[{name:"W",basePoint:[1,0,0],meshes:[mesh("local",1)],curves:[]}],
    blockInstances:["a","b","c"].map((id,i)=>({
      id:"i"+id,blockName:"W",insertion:[(i+1)*3,0,0],scale:1,angleDeg:0,objectIds:[id],
    })),
  };
}
function open(scene:BlockScene):BlockScene {
  const r=deserializeTomo3DProject(serializeTomo3DProjectStrict({
    blocks:scene.blocks,blockInstances:scene.blockInstances,meshes:scene.sceneMeshes,curves:scene.sceneCurves,
  }));
  if (!r.ok) throw Error(r.error);
  const {meshes,curves,blocks,blockInstances}=r.project;
  return {sceneMeshes:meshes,sceneCurves:curves,blocks:blocks!,blockInstances:blockInstances!};
}
function context():BlockEditContext {
  return {session:{},revision:1,scene:windowScene(),unavailable:new Set()};
}
describe("block edit publication boundary",()=>{
  it("publishes geometry and placement once; same history handles undo, redo and reopen",()=>{
    const state=context();
    state.scene.sceneMeshes.reverse();
    state.scene.sceneMeshes[1]!.name="new label";
    const before=structuredClone(state.scene);
    const past:BlockScene[]=[],future:BlockScene[]=[];
    const edit=prepareBlockEdit(state,"ib",rotate);
    if(!edit.ok) throw Error(edit.error);
    edit.preview.positions[0]![0]=999;
    expect(state.scene).toEqual(before);
    const patch=edit.confirm(state);
    if(!patch.ok) throw Error(patch.error);
    past.push(structuredClone(state.scene));
    state.scene={...state.scene,...patch.patch}; state.revision++;
    expect(edit.confirm(state).ok).toBe(false);
    expect(past).toHaveLength(1);
    expect(state.scene.sceneMeshes[1]!.positions[0]![1]).toBeCloseTo(6);
    expect(state.scene.blockInstances[1]!.angleDeg).toBe(90);
    for (const i of [0,2]) expect(state.scene.sceneMeshes[i]).toEqual(before.sceneMeshes[i]);
    const after=open(state.scene);
    const install=(s:BlockScene)=>{
      const links=restoreBlockLinks(s);
      if(!links.ok) throw Error(links.error);
      expect(links.index.get("b")).toBe("ib");
      state.scene=structuredClone(s);state.revision++;
    };
    future.push(structuredClone(state.scene));
    install(past.pop()!);
    expect(open(state.scene)).toEqual(open(before));
    state.scene.blocks[0]!.meshes[0]!.positions[0]![0]=777;
    expect(future[0]!.blocks[0]!.meshes[0]!.positions[0]![0]).toBe(1);
    install(future.pop()!);
    expect(open(state.scene)).toEqual(after);
    expect(prepareBlockEdit({...state,scene:after},"ib",rotate).ok).toBe(true);
  });
  it("edits by ID across rename/reorder, with one Move history item above a legacy rename",()=>{
    const state=context(), stack=[structuredClone(state.scene)];
    state.scene.sceneMeshes.reverse();
    state.scene.sceneMeshes[2]!.name="renamed";
    state.revision++;
    const move:GumballTransformDelta={...rotate,mode:"translate",rotateDeg:[0,0,0],translate:[0,.3,0]};
    const edit=prepareBlockEdit(state,"ia",move);
    if(!edit.ok) throw Error(edit.error);
    move.translate[1]=15; // subsequent input must not modify a pending command
    const commit=edit.confirm(state);
    if(!commit.ok) throw Error(commit.error);
    stack.push(structuredClone(state.scene));
    const moved=open({...state.scene,...commit.patch});
    expect(moved.sceneMeshes.find(m=>m.id==="a")!.positions[0]).toEqual([3,.3,0]);
    expect(moved.blockInstances[0]!.insertion).toEqual([3,.3,0]);
    expect(moved.sceneMeshes.find(m=>m.id==="b")!.positions[0]).toEqual([6,0,0]);
    const undoMove=stack.pop()!;
    expect(undoMove.sceneMeshes[2]!.name).toBe("renamed");
    expect(undoMove.blockInstances[0]!.insertion).toEqual([3,0,0]);
    expect(stack.pop()).toEqual(windowScene());
  });
  it("refuses stale, replaced, locked, cancelled, unsupported and in-place modified targets",()=>{
    for (const change of ["switch","revision","lock","cancel","replace","modify"]) {
      const state=context();
      const edit=prepareBlockEdit(state,"ib",rotate);
      if(!edit.ok) throw Error(edit.error);
      if(change==="switch")state.session={};
      if(change==="revision")state.revision++;
      if(change==="lock")state.unavailable=new Set(["b"]);
      if(change==="cancel")edit.cancel();
      if(change==="replace")state.scene=structuredClone(state.scene);
      if(change==="modify")state.scene.sceneMeshes[1]!.positions[0]![1]=23;
      const before=structuredClone(state.scene);
      expect(edit.confirm(state).ok).toBe(false);
      expect(state.scene).toEqual(before);
    }
    expect(prepareBlockEdit(context(),"ib",{...rotate,scale:[1,2,1]}).ok).toBe(false);
  });
  it("validates ownership after persistence and never silently repairs conflicting worlds",()=>{
    const original=windowScene();
    original.blockInstances[2]!.objectIds=["b"];
    expect(restoreBlockLinks(original).ok).toBe(false);
    expect(()=>open(original)).toThrow(/duplicate|member/);
    const duplicate=windowScene();
    duplicate.blockInstances[1]!.memberIds=["a"];
    expect(restoreBlockLinks(duplicate).ok).toBe(false);
    const bad=windowScene();
    bad.blockInstances[1]!.insertion[0]=123;
    const scene=open(bad),before=structuredClone(scene);
    expect(prepareBlockEdit({...context(),scene},"ib",rotate).ok).toBe(false);
    expect(scene).toEqual(before);
    bad.blockInstances[1]!.objectIds=["missing"];
    expect(()=>open(bad)).toThrow(/unknown object/);
  });
});

it("drives one placement commit from the real external-pivot Gumball delta and refuses a stale finish",()=>{
  const ctx=context(), pivot=new Object3D();
  pivot.position.set(2,-2,0);
  const snap=buildGumballSnapshot({mode:"rotate",pivot,pickedMeshes:[{id:"b",object:new Object3D()}],pickedCurves:[]});
  const published:BlockScene[]=[], errors:string[]=[];
  const begin=(id:string)=>beginBlockGumball(id,ctx,()=>ctx,
    patch=>published.push({...ctx.scene,...patch}),error=>errors.push(error));
  const drag=begin("b")!;
  pivot.rotation.z=Math.PI/2;
  const delta=buildGumballTransformDelta(snap,pivot,false)!;
  expect(begin("free")).toBeUndefined();
  expect(begin("b")!({...delta,copy:true})).toBeUndefined();
  expect(drag(delta)).toBe(true);
  expect(published).toHaveLength(1);
  const saved=open(published[0]!);
  expect(saved.blockInstances[1]!.insertion[0]).toBeCloseTo(0);
  expect(saved.blockInstances[1]!.insertion[1]).toBeCloseTo(2);
  expect(saved.sceneMeshes[1]!.positions[1]![1]).toBeCloseTo(4);
  const lock=begin("b")!;
  ctx.unavailable=new Set(["b"]);
  expect(lock(delta)).toBe(false);
  expect(published).toHaveLength(1);
  expect(errors).toHaveLength(1);
});

it("allows complete linked copies including multi-instance rotate/scale while rejecting unsafe ones",()=>{
  const ctx=context();
  let rejected=0,moved=0;
  const guard=(ids:string[])=>guardBlockCopy(ids,ctx,()=>({...ctx,ids}),()=>{moved++;return true;},()=>rejected++);
  const translate:GumballTransformDelta={...rotate,copy:true,mode:"translate",rotateDeg:[0,0,0],translate:[1,0,0]};
  expect(guard(["a"])(translate)).toBeUndefined();
  expect(guard(["a","b"])(rotate)).toBe(true);
  expect(moved).toBe(1);
  // Multi-instance rotate, non-uniform scale, and translate copies now delegate cleanly.
  expect(guard(["a","b"])({...rotate,copy:true})).toBeUndefined();
  expect(guard(["a"])({...translate,scale:[2,1,1]})).toBeUndefined();
  expect(guard(["a","b"])(translate)).toBeUndefined();
  // Zero scale is still rejected.
  expect(guard(["a"])({...translate,scale:[0,1,1]})).toBe(false);
  // Unavailable (locked/hidden) member is still rejected.
  ctx.unavailable=new Set(["a"]);
  expect(guard(["a"])(translate)).toBe(false);
  // Partial split block selection is still rejected.
  const splitCtx=context();
  splitCtx.unavailable=new Set();
  splitCtx.scene.blockInstances=[{id:"split",blockName:"W",insertion:[0,0,0],scale:1,angleDeg:0,objectIds:["a","b"]}];
  const splitGuard=guardBlockCopy(["a"],splitCtx,()=>({...splitCtx,ids:["a"]}),()=>{moved++;return true;},()=>rejected++);
  expect(splitGuard(translate)).toBe(false);
  // Stale revision is still rejected.
  const staleCtx=context();
  const staleGuard=guardBlockCopy(["a"],staleCtx,()=>({...staleCtx,revision:staleCtx.revision+1,ids:["a"]}),()=>{moved++;return true;},()=>rejected++);
  expect(staleGuard(translate)).toBe(false);
  expect(moved).toBe(1);
  expect(rejected).toBe(4);
});
