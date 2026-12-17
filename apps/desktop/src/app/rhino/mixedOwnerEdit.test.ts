import {expect,it,vi} from "vitest";
import type {CanonicalReply} from "../../api/canonicalKernel";
import witness from "../../api/canonicalBoxSideWitness.json";
import {makeBox} from "../../core/geometry/meshBuilders";
import type {CurveData} from "../../types/blueprint";
import {DocumentStore} from "../documentStore";
import type {DocSnapshot} from "../types";
import {ExactDocumentRegistry} from "./exactDocument";
import {admitMixedOwnerEdit,type MixedEditScope} from "./mixedOwnerEdit";
import {routeMixedOwnerCommand} from "./mixedOwnerCommand";
import {canonicalPart} from "./prismPilot";

const reply=(witness.samples[0] as unknown as {reply:Extract<CanonicalReply,{ok:true}>}).reply;
const [meshId,curveId,peerId]=["ordinary","line","neighbor"] as const;
const selected:{meshIds:string[];curveIds:string[]}={meshIds:[meshId],curveIds:[curveId]};
const layer={name:"L",color:[1,2,3] as [number,number,number]};
const base=()=>makeBox(2,3,4,{x:30,y:12,z:2});
const line:CurveData={id:curveId,layer:"L",kind:"Line",closed:false,points:[{x:-4,y:-1,z:0},{x:5,y:1,z:0}]};
const noop=()=>{};
function fixture(){
  const {owner,mesh:cache}=canonicalPart(structuredClone(reply),"L");
  const ordinary={...base(),id:meshId,layer:"L"},peer={...base(),id:peerId,layer:"L"};
  const registry=ExactDocumentRegistry.fromMixed([owner]);
  const store=new DocumentStore<typeof selected>();
  let selection:typeof selected=selected;
  function capture(){return selection;}
  function restore(value:typeof selected){selection=value;}
  expect(store.commit({exactRegistry:registry,sceneMeshes:[ordinary,cache,peer],sceneCurves:[line]},capture,noop,"replace")).toBe(true);
  const read=(override:Partial<MixedEditScope>={}):MixedEditScope=>({
    scene:store.getSnapshot(),session:store.session,revision:store.revision,marker:store.marker,viewport:1,
    meshIds:selection.meshIds,curveIds:selection.curveIds,component:null,otherSelection:false,busy:false,
    unsupportedOwnerContext:false,previewIds:new Set(),lockedIds:new Set(),layers:[layer],...override,
  });
  const publish=vi.fn((patch:Partial<DocSnapshot>)=>store.commit(patch,capture,()=>{
    selection={meshIds:patch.selectedMeshIds!,curveIds:patch.selectedCurveIds!};
  }));
  return {cache,owner,store,registry,ordinary,peer,read,publish,undo:()=>store.undo(capture,restore)};
}

it("plain/exclusive commands stay with the old gate; mixed requires explicit whole-object preselection",()=>{
  const f=fixture(), s=f.read();
  for(const exactRegistry of [null,ExactDocumentRegistry.from([f.owner])])
    expect(admitMixedOwnerEdit({...s,scene:{...s.scene,exactRegistry}},"move").kind).toBe("unchanged");
  for(const op of ["delete","move"] as const){
    expect(admitMixedOwnerEdit(f.read({meshIds:[],curveIds:[]}),op).kind).toBe("empty");
    expect(admitMixedOwnerEdit(f.read({meshIds:[f.cache.id],curveIds:[]}),op)).toEqual({kind:"exact",shellId:f.cache.id});
    expect(admitMixedOwnerEdit(f.read({meshIds:[f.cache.id,meshId],curveIds:[]}),op)).toMatchObject({kind:"blocked",reason:"mixed-ownership"});
    expect(admitMixedOwnerEdit(f.read({meshIds:[f.cache.id],curveIds:[curveId]}),op)).toMatchObject({kind:"blocked",reason:"mixed-ownership"});
    const face={kind:"face" as const,meshId:f.cache.id,triangleIndices:[0]};
    expect(admitMixedOwnerEdit(f.read({meshIds:[],curveIds:[],component:face}),op)).toEqual({
      kind:"exact-face",shellId:f.cache.id,faceId:f.owner.triangleFaceIds[0],
    });
    expect(admitMixedOwnerEdit(f.read({component:face}),op).kind).toBe("blocked");
    expect(admitMixedOwnerEdit(f.read({meshIds:[f.cache.id],curveIds:[],component:face}),op).kind).toBe("blocked");
    expect(admitMixedOwnerEdit(f.read({meshIds:[],curveIds:[],component:{...face,triangleIndices:[999]}}),op).kind).toBe("blocked");
    expect(admitMixedOwnerEdit(f.read({meshIds:[],curveIds:[],component:{...face,meshId}}),op).kind).toBe("blocked");
  }
  expect(f.publish).not.toHaveBeenCalled();
  expect(f.undo()).toBe(false);
});

it("does not drop locks/hidden members, missing or ambiguous IDs, previews, links, or other-selection",()=>{
  const f=fixture(), s=f.read();
  const ordinaryBake={...f.ordinary,bakeSource:{nodeId:"x"} as NonNullable<typeof f.ordinary["bakeSource"]>};
  for(const change of [
    {meshIds:[meshId,meshId]},{meshIds:[curveId]}, {meshIds:["absent"]}, {curveIds:[f.cache.id]},
    {lockedIds:new Set([curveId])},{previewIds:new Set([meshId])},{layers:[]},{layers:[layer,layer]},
    {busy:true},{otherSelection:true},{unsupportedOwnerContext:true},
    {layers:[{...layer,layerLocked:{meshIds:[],curveIds:[curveId]}}]},
    {layers:[{...layer,layerHidden:{meshIds:[meshId],curveIds:[]}}]},
    {scene:{...s.scene,deletedMeshIds:[meshId]}}, {scene:{...s.scene,hiddenCurveIds:[curveId]}},
    {scene:{...s.scene,sceneMeshes:[f.ordinary,f.cache,f.cache]}},
    {scene:{...s.scene,sceneMeshes:[ordinaryBake,f.cache,f.peer]}},
    {scene:{...s.scene,sceneMeshes:[f.ordinary]}},
  ] as Partial<MixedEditScope>[]) expect(admitMixedOwnerEdit(f.read(change),"delete").kind).toBe("blocked");
  const peerLocks=f.read({lockedIds:new Set([peerId,f.cache.id])});
  expect(admitMixedOwnerEdit(peerLocks,"move").kind).toBe("ordinary");
  expect(f.undo()).toBe(false);
});

it.each(["move","delete"] as const)("one ordinary %s commit retains exact registry, graph, cache and unselected peer; one Undo restores",op=>{
  const f=fixture(),before=f.store.getSnapshot(),owner=f.registry.get(f.cache.id);
  const admitted=admitMixedOwnerEdit(f.read(),op);
  if(admitted.kind!=="ordinary")throw Error("expected ordinary");
  const patch=admitted.stage(f.read(),op==="move"?[3,-2,1]:undefined)!;
  expect(patch).toBeDefined();
  expect(patch).not.toHaveProperty("exactRegistry");
  expect(f.store.getSnapshot()).toBe(before);
  expect(f.publish(patch)).toBe(true);
  const edited=f.store.getSnapshot();
  expect(edited.exactRegistry).toBe(f.registry);
  expect(edited.exactRegistry?.get(f.cache.id)).toBe(owner);
  expect(edited.sceneMeshes.find(m=>m.id===f.cache.id)).toBe(f.cache);
  expect(edited.sceneMeshes.find(m=>m.id===peerId)).toBe(f.peer);
  const moved=edited.sceneMeshes.find(m=>m.id===meshId);
  if(op==="move"){
    expect(moved?.positions[0]).toEqual(f.ordinary.positions[0]!.map((n,i)=>n+[3,-2,1][i]!));
    expect(moved?.indices).toEqual(f.ordinary.indices);
    expect(moved?.normals).toEqual(f.ordinary.normals);
    expect(edited.sceneCurves[0]?.points[0]).toEqual({x:-1,y:-3,z:1});
    expect(f.read().meshIds).toEqual([meshId]);
    expect(f.read().curveIds).toEqual([curveId]);
  }else{
    expect(moved).toBeUndefined();
    expect(edited.sceneCurves).toEqual([]);
    expect(edited.deletedMeshIds).toEqual([meshId]);
    expect(f.read().meshIds).toEqual([]);
    expect(f.read().curveIds).toEqual([]);
  }
  expect(admitted.stage(f.read(),[3,-2,1])).toBeUndefined();
  expect(f.undo()).toBe(true);
  const undone=f.store.getSnapshot();
  expect(undone.exactRegistry).toBe(f.registry);
  expect(undone.sceneMeshes).toEqual(before.sceneMeshes);
  expect(undone.sceneMeshes[1]).toBe(f.cache);
  expect(undone.sceneCurves).toEqual(before.sceneCurves);
  expect(f.read().meshIds).toEqual([meshId]);
  expect(f.read().curveIds).toEqual([curveId]);
  expect(f.undo()).toBe(false);
});

it("selection/session/document/locks/relation/viewport drift and invalid distance yield no patch and no Undo",()=>{
  const f=fixture(), s=f.read();
  const admitted=admitMixedOwnerEdit(s,"move");
  if(admitted.kind!=="ordinary")throw Error("expected ordinary");
  for(const change of [
    {meshIds:[meshId]},{meshIds:[f.cache.id]},{curveIds:[]},{session:{}},{revision:s.revision+1},
    {marker:s.marker+1},{viewport:s.viewport+1},{lockedIds:new Set([meshId])},{otherSelection:true},
    {unsupportedOwnerContext:true},{previewIds:new Set([curveId])},{busy:true},
  ] as Partial<MixedEditScope>[]) expect(admitted.stage(f.read(change),[3,0,0])).toBeUndefined();
  for(const delta of [[0,0,0],[Infinity,0,0],[1e-300,0,0]] as const)
    expect(admitted.stage(f.read(),delta)).toBeUndefined();
  expect(f.publish).not.toHaveBeenCalled();
  expect(f.undo()).toBe(false);
});

it("admits a loose ordinary curve alone even with meshes present",()=>{
  const f=fixture(),s=f.read({meshIds:[]});
  const route=admitMixedOwnerEdit(s,"delete");
  if(route.kind!=="ordinary")throw Error("expected ordinary");
  const patch=route.stage(s);
  expect(patch?.sceneMeshes).toBe(s.scene.sceneMeshes);
  expect(patch?.sceneCurves).toEqual([]);
  expect(patch?.deletedMeshIds).toBe(s.scene.deletedMeshIds);
});

function viaCommand(f:ReturnType<typeof fixture>,scope:Partial<MixedEditScope>={},intercept=()=>{}){
  const log=vi.fn();
  const run=(name:string,rawArgs="",other:{macro?:boolean;ai?:boolean}={})=>routeMixedOwnerCommand({
    spec:{name},rawArgs,hasExplicitArgs:!!rawArgs,inMacro:other.macro,
  },!!other.ai,{
    registry:f.store.getSnapshot().exactRegistry,
    read:()=>f.read(scope),blocked:()=>false, exactPreviewActive:()=>false,
    readExactDelete:()=>{
      const s=f.read(scope);return {session:s.session,revision:s.revision,mixed:false,
        sceneMeshes:s.scene.sceneMeshes,selectedMeshIds:s.meshIds as string[],blocked:s.lockedIds,layers:[layer],
        groups:[],instances:[],history:new Map(),previews:[],archPropsMap:{}};
    },
    cancelExactPreview:intercept,commit:f.publish,log,zh:false,
  });
  return {run,log};
}

it("command adapter consumes only opted-in ordinary direct explicit Move and bare Delete",()=>{
  for(const [name,args] of [["Move","Delta=3m,-2000mm,1m"],["Delete",""]]){
    const f=fixture(),via=viaCommand(f);
    expect(via.run(name!,args)).toBe("handled");
    expect(f.publish).toHaveBeenCalledOnce();
    expect(f.store.getSnapshot().exactRegistry).toBe(f.registry);
    expect(f.store.getSnapshot().sceneMeshes.find(m=>m.id===f.cache.id)).toBe(f.cache);
    expect(f.undo()).toBe(true);
    expect(f.undo()).toBe(false);
  }
});

it("holds the global gate; never starts ordinary two-point, macro, AI, mixed/empty, or exact-explicit legacy",()=>{
  const f=fixture(),via=viaCommand(f);
  expect(via.run("Rotate","45")).toBe("pass");
  for(const [name,args,mode] of [
    ["Move","",{}],["Move","Delta=2,0,0",{macro:true}],["Delete","",{ai:true}],
    ["Delete","Something=Yes",{}],["Move","bogus=2,0,0",{}],
  ] as const)expect(via.run(name,args,mode)).toBe("handled");
  expect(viaCommand(f,{meshIds:[f.cache.id,meshId],curveIds:[]}).run("Delete")).toBe("handled");
  expect(viaCommand(f,{meshIds:[],curveIds:[]}).run("Move","1")).toBe("handled");
  const exact=viaCommand(f,{meshIds:[f.cache.id],curveIds:[]});
  expect(exact.run("Move")).toBe("exact-move");
  expect(exact.run("Move","Delta=3,0,0")).toBe("handled");
  expect(f.publish).not.toHaveBeenCalled();
  expect(f.undo()).toBe(false);
});

it("command adapter keeps exact Delete authoritative and treats a repick after preview cancellation as stale",()=>{
  const f=fixture(), exact={meshIds:[f.cache.id],curveIds:[]};
  expect(viaCommand(f,exact).run("Delete")).toBe("handled");
  expect(f.store.getSnapshot().exactRegistry).toBeNull();
  expect(f.store.getSnapshot().sceneMeshes).toEqual([f.ordinary,f.peer]);
  expect(f.store.getSnapshot().deletedMeshIds).toEqual([]);
  expect(f.publish).toHaveBeenCalledOnce();
  expect(f.undo()).toBe(true);
  expect(f.store.getSnapshot().exactRegistry).toBe(f.registry);
  expect(f.store.getSnapshot().sceneMeshes[1]).toBe(f.cache);

  const g=fixture(), selection={meshIds:[g.cache.id],curveIds:[]};
  const chosen=viaCommand(g,selection,()=>{selection.meshIds=[meshId];});
  expect(chosen.run("Delete")).toBe("handled");
  expect(g.publish).not.toHaveBeenCalled();
  expect(g.store.getSnapshot().exactRegistry).toBe(g.registry);
  expect(g.undo()).toBe(false);
});

it("new ordinary-only admission does not veto the existing exact authority's standalone whole-owner route",()=>{
  const f=fixture(), selected={meshIds:[f.cache.id],curveIds:[],otherSelection:true,previewIds:new Set(["blueprint-curve"])};
  // E.g. focus is in Blueprint but no node is selected: prior exact-Delete
  // readExactDelete() is still writable even if ordinary eligibility is false.
  expect(viaCommand(f,selected).run("Move")).toBe("exact-move");
  expect(viaCommand(f,{...selected,lockedIds:new Set([f.cache.id])}).run("Delete")).toBe("handled");
  expect(f.publish).not.toHaveBeenCalled(); // existing exact lock gate
  expect(viaCommand(f,selected).run("Delete")).toBe("handled");
  expect(f.publish).toHaveBeenCalledOnce();
  expect(f.store.getSnapshot().deletedMeshIds).toEqual([]);
  expect(f.store.getSnapshot().exactRegistry).toBeNull();
});
