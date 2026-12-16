import { DocumentStore } from "./documentStore";
import * as transaction from "./blockTransaction";
import { prepareBlockEdit, prepareSeparateTranslation } from "./blockTransaction";
import {expect,it,vi} from "vitest";
import {prepareSelectedMove,parseSelectedTranslation,selectedMoveLabel} from "./selectedMoveReceipt";
import type {BlockScene} from "./blockTransaction";
import type {TriMeshData} from "../types/blueprint";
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
const prompt="将选中对象沿 X 轴移动 5 米";
function context(){
  return {session:{},revision:9,scene:windowScene(),meshIds:["b"],curveIds:[] as string[],
    unavailable:new Set(["a","c"]),historyLinks:new Map<string,string>()};
}
it("parses only complete single translations",()=>{
  expect(parseSelectedTranslation(prompt)).toEqual([5,0,0]);
  expect(parseSelectedTranslation("Move the selected block by -25 mm along Y")).toEqual([0,-.025,0]);
  expect(parseSelectedTranslation("所选图块沿Z轴平移30厘米")).toEqual([0,0,.3]);
  for(const input of ["移动中间块",prompt+"再删除",prompt+";Undo",prompt.replace("5 米","5"),prompt.replace("5","0")]){
    expect(parseSelectedTranslation(input)).toBeNull();
  }
});
it("commits exactly once on middle ID; equal names, unavailable siblings, and authored normals stay intact",()=>{
  const state=context(),before=structuredClone(state.scene);
  const draft=prepareSelectedMove(prompt,()=>state,patch=>{Object.assign(state.scene,patch);return true;});
  expect(draft?.confirm()).toBe(true);expect(draft?.confirm()).toBe(false);
  expect(state.scene.blockInstances[1]!.insertion).toEqual([11,0,0]);
  expect(state.scene.sceneMeshes[1]!.positions[0]).toEqual([11,0,0]);
  expect(state.scene.sceneMeshes[1]!.normals).toEqual(before.sceneMeshes[1]!.normals);
  for(const i of [0,2])expect(state.scene.sceneMeshes[i]).toEqual(before.sceneMeshes[i]);
});
it.each(["change","session","lock","revision","history","cancel","curve"])("rejects stale %s",kind=>{
  const state=context(),draft=prepareSelectedMove(prompt,()=>state,()=>{throw Error("published");});
  if(kind==="change"){state.unavailable.clear();state.meshIds=["a"];}
  if(kind==="session")state.session={};
  if(kind==="lock")state.unavailable.add("b");
  if(kind==="revision")state.revision++;
  if(kind==="history")state.historyLinks.set("c","b");
  if(kind==="cancel")draft?.cancel();
  if(kind==="curve")state.curveIds=["x"];
  expect(draft?.confirm()).toBe(false);
});

it("disambiguates same-name blocks using the insertion, without exposing IDs",()=>{
  const state=context();
  const receipt=prepareSelectedMove(prompt,()=>state,()=>{throw Error("published")});
  expect(receipt?.preview).toBe("X 5 m · (6 m, 0 m, 0 m) → (11 m, 0 m, 0 m)");
  expect(prepareSelectedMove("Move selected block 2 ft along X",()=>state,()=>false)).toBeNull();
});

function floors(){
  const s=context();
  const scene=s.scene;
  const mesh=scene.sceneMeshes[0]!;
  scene.blocks[0]!.meshes.push({...scene.blocks[0]!.meshes[0]!,id:"local2"});
  scene.sceneMeshes=[mesh,{...structuredClone(mesh),id:"a2",layer:"MEP",color:[1,2,3]},
    scene.sceneMeshes[1]!,{...scene.sceneMeshes[1]!,id:"b2"}];
  scene.blockInstances=scene.blockInstances.slice(0,2);
  for(const b of scene.blockInstances)b.objectIds.push(b.objectIds[0]+"2");
  s.meshIds=["a2","a"];
  s.unavailable.clear();
  return s;
}

it("moves one complete separate instance in reverse selection order exactly once",()=>{
  const s=floors(), expected=structuredClone(s.scene);
  for(const m of expected.sceneMeshes.slice(0,2)){
    for(const p of [...m.positions,...m.edges])p[0]+=5;
  }
  expected.blockInstances[0]!.insertion[0]+=5;
  const receipt=prepareSelectedMove(prompt,()=>s,patch=>{Object.assign(s.scene,patch);return true;});
  expect(receipt?.confirm()).toBe(true);
  expect(receipt?.confirm()).toBe(false);
  expect(s.scene).toEqual(expected);
});

it.each(["partial","duplicate","mixed","stale member","curve","baked"])("rejects %s separate slots",kind=>{
  const s=floors();
  if(kind==="partial")s.meshIds=["a"];
  if(kind==="duplicate")s.meshIds=["a","a"];
  if(kind==="mixed")s.meshIds=["a","b2"];
  if(kind==="stale member")s.scene.sceneMeshes[1]!.positions=[[999,0,0]];
  if(kind==="curve")s.curveIds=["line"];
  if(kind==="baked")s.scene.sceneMeshes[1]!.bakeSource={nodeId:"n",portId:"o",itemIndex:0,revision:1};
  expect(prepareSelectedMove(prompt,()=>s,()=>{throw Error("published")})).toBeNull();
});

it.each(["switch","lock","history","undo"])("invalidates multi-member receipt on %s",kind=>{
  const s=floors();
  const receipt=prepareSelectedMove(prompt,()=>s,()=>{throw Error("published")});
  if(kind==="switch")s.meshIds=["b","b2"];
  if(kind==="lock")s.unavailable.add("a2");
  if(kind==="history")s.historyLinks.set("x","a2");
  if(kind==="undo")s.revision++;
  expect(receipt?.confirm()).toBe(false);
});

it("does not broaden regular placements or allow a different complete owner",()=>{
  const s=floors();
  expect(prepareBlockEdit(s,"ia",{
    mode:"translate",translate:[0,0,1],pivot:[0,0,0],scale:[1,1,1],rotateDeg:[0,0,0],
  }).ok).toBe(false);
  expect(prepareSeparateTranslation(s,"ia",["b","b2"],[0,0,1]).ok).toBe(false);
  expect(prepareSeparateTranslation(s,"ia",["a"],[0,0,1]).ok).toBe(false);
});

it("reads selection metadata without staging, cloning or touching vertex buffers",()=>{
  const s=floors(),single=context();
  const one=vi.spyOn(transaction,"prepareBlockEdit");
  const multi=vi.spyOn(transaction,"prepareSeparateTranslation");
  const clone=vi.spyOn(globalThis,"structuredClone");
  try {
    for(const ctx of [s,single]) for(const m of [...ctx.scene.sceneMeshes,...ctx.scene.blocks[0]!.meshes]){
      Object.defineProperty(m,"positions",{get(){throw Error("unexpected geometry read")}});
    }
    expect(selectedMoveLabel(single)).toBe("same");
    expect(selectedMoveLabel(s)).toBe("W");
    s.meshIds=["b","b2"];
    expect(selectedMoveLabel(s)).toBe("W");
    expect(one).not.toHaveBeenCalled();
    expect(multi).not.toHaveBeenCalled();
    expect(clone).not.toHaveBeenCalled();
  } finally {one.mockRestore();multi.mockRestore();clone.mockRestore();}
});

it.each(["missing","partial","curve","ownership","history","locked","slots"])("hides invalid %s membership",kind=>{
  const s=floors();
  if(kind==="missing")s.scene.sceneMeshes.shift();
  if(kind==="partial")s.meshIds.pop();
  if(kind==="curve")s.curveIds=["x"];
  if(kind==="ownership")s.scene.blockInstances[1]!.objectIds.push("a");
  if(kind==="history")s.historyLinks.set("a","x");
  if(kind==="locked")s.unavailable.add("a2");
  if(kind==="slots")s.scene.blocks[0]!.meshes.pop();
  expect(selectedMoveLabel(s)).toBeNull();
});

function documentFixture() {
  const initial=context();
  const store=new DocumentStore<BlockScene["blockInstances"]>();
  let instances=initial.scene.blockInstances;
  const capture=()=>structuredClone(instances);
  const restore=(value:typeof instances)=>{instances=value;};
  store.commit({sceneMeshes:initial.scene.sceneMeshes},capture,()=>{},"update");
  const read=()=>({
    ...initial,session:store.session,revision:store.revision,
    scene:{ ...initial.scene, sceneMeshes:store.getSnapshot().sceneMeshes,
      sceneCurves:store.getSnapshot().sceneCurves, blockInstances:instances },
  });
  const publish=vi.fn((patch:Pick<BlockScene,"sceneMeshes"> & Partial<Pick<BlockScene,"blockInstances">>)=>
    store.commit(patch,capture,()=>{if(patch.blockInstances) restore(patch.blockInstances);}));
  const prepare=()=>prepareSelectedMove(prompt,read,publish);
  return {store,initial,read,capture,restore,publish,prepare};
}

it("publishes graph-free local Move through a single real store commit and restores both arrays together",()=>{
  const {store,read,capture,restore,publish,prepare}=documentFixture();
  const before=read().scene, revision=store.revision;
  const preview=prepare()!;
  expect(store.revision).toBe(revision);
  expect(store.hasHistory).toBe(false);
  expect(publish).not.toHaveBeenCalled();
  expect(preview.confirm()).toBe(true);
  expect(preview.confirm()).toBe(false);
  const moved=read().scene;
  expect(moved.blockInstances[1]!.insertion).toEqual([11,0,0]);
  expect(moved.sceneMeshes[1]!.positions[0]).toEqual([11,0,0]);
  for(const i of [0,2]){
    expect(moved.blockInstances[i]).toBe(before.blockInstances[i]);
    expect(moved.sceneMeshes[i]).toBe(before.sceneMeshes[i]);
  }
  expect(publish).toHaveBeenCalledTimes(1);
  expect(store.revision).toBe(revision+1);
  expect(store.undo(capture,restore)).toBe(true);
  expect(read().scene).toEqual(before);
  expect(store.undo(capture,restore)).toBe(false);
  expect(store.redo(capture,restore)).toBe(true);
  expect(read().scene).toEqual(moved);
});

it.each(["reopened","actual undo","same ID repick","other ID","lock","cancel"])(
  "does not publish a local Move preview after %s",change=>{
    const {store,initial,read,capture,restore,publish,prepare}=documentFixture();
    if(change==="actual undo") store.commit({},capture,()=>{});
    const preview=prepare()!;
    if(change==="reopened"){
      const {sceneMeshes,sceneCurves}=store.getSnapshot();
      store.commit({exactRegistry:null,sceneMeshes,sceneCurves},capture,()=>{},"replace");
    }
    if(change==="actual undo") expect(store.undo(capture,restore)).toBe(true);
    if(change==="same ID repick") initial.meshIds=["b"];
    if(change==="other ID"){initial.meshIds=["c"];initial.unavailable.clear();}
    if(change==="lock") initial.unavailable.add("b");
    if(change==="cancel") preview.cancel();
    const stable=read().scene, revision=store.revision, hasHistory=store.hasHistory;
    expect(preview.confirm()).toBe(false);
    expect(publish).not.toHaveBeenCalled();
    expect(read().scene).toEqual(stable);
    expect(store.revision).toBe(revision);
    expect(store.hasHistory).toBe(hasHistory);
  },
);

it("does not report success if the store refuses the patch, and never retries a spent receipt",()=>{
  const {store,publish,prepare}=documentFixture();
  publish.mockReturnValueOnce(false);
  const revision=store.revision;
  const preview=prepare()!;
  expect(preview.confirm()).toBe(false);
  expect(preview.confirm()).toBe(false);
  expect(publish).toHaveBeenCalledTimes(1);
  expect(store.revision).toBe(revision);
  expect(store.hasHistory).toBe(false);
});

it("does not move a loose mesh without the host’s audited mesh scope",()=>{
  const state=context();
  state.scene.sceneMeshes.push({...state.scene.sceneMeshes[1]!,id:"loose"});
  state.meshIds=["loose"];
  const publish=vi.fn(()=>true);
  expect(prepareSelectedMove(prompt,()=>state,publish)).toBeNull();
  expect(publish).not.toHaveBeenCalled();
});
