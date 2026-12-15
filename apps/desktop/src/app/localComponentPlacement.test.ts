import {expect,it} from "vitest";
import { armLocalComponent,armLocalComponentCreation,localComponentChoice,type LocalComponentCreationScope,type LocalComponentWorkspace } from "./localComponentPlacement";
import type { OpenRhinoBlockDef } from "../core/projectIO";
import { deserializeOpenRhinoProject,serializeOpenRhinoProjectStrict } from "../core/projectIO";
import { createPrimitiveMesh } from "../core/geometry/localOps";
import type { Pt } from "../core/geometry/math";
import { DocumentStore } from "./documentStore";
import { stageBlockMoves } from "./blockMove";
import { stageSeparatePlacement } from "./stageSeparatePlacement";

const one={...createPrimitiveMesh("box",{Width:3,Depth:4,Height:2,Center:[2,3,4]}),id:"definition-frame",
  color:[11,21,31] as [number,number,number],opacity:.82,roughness:.52,metalness:.12};
const glass={...one,id:"definition-glass",name:"Glass",color:[100,150,182] as [number,number,number],
  opacity:.38,roughness:.08,metalness:.16};
const first:OpenRhinoBlockDef={name:'Entry "A"; _Undo',basePoint:[2,3,4],meshes:[one],curves:[]};
const second:OpenRhinoBlockDef={...first,name:"Local Window",meshes:[one,glass]};
const point:Pt=[12,-3,7];
function workspace():LocalComponentWorkspace{
  return {session:{},revision:7,layer:"Default",writable:true,definitions:[first,second]};
}
function allocate(){
  let i=0;
  return (kind:string)=>`${kind}-instance-${++i}`;
}

it("places the chosen local definition, not the final definition, with fresh owner and vertex slots",()=>{
  const scene=workspace(), before=structuredClone(first);
  const lease=armLocalComponent(scene,first)!;
  expect(lease.guides(point)).toHaveLength(12);
  const draft=lease.place(scene,point,new Set(),allocate());
  expect(draft.ok).toBe(true);
  if(!draft.ok)throw Error(draft.error);
  expect(draft.owner).toMatchObject({blockName:first.name,insertion:point,scale:1,angleDeg:0});
  expect(draft.meshes).toHaveLength(1);
  expect(draft.meshes[0]?.id).toBe(draft.owner.objectIds[0]);
  expect(draft.meshes[0]?.positions[0]).toEqual(one.positions[0]!.map((v,i)=>v+point[i]!-first.basePoint[i]!));
  expect(draft.meshes[0]?.color).toEqual(one.color);
  expect(first).toEqual(before);
  expect(lease.place(scene,point,new Set(),allocate()).ok).toBe(false);
});

it("follows the existing multi-member placement and exact project round trip, including per-member PBR",()=>{
  const scene=workspace();
  const draft=armLocalComponent(scene,second)!.place(scene,point,new Set(),allocate());
  if(!draft.ok)throw Error(draft.error);
  expect(draft.owner.objectIds).toEqual(draft.meshes.map(m=>m.id));
  expect(draft.meshes.map(m=>m.opacity)).toEqual([.82,.38]);
  const serialized=serializeOpenRhinoProjectStrict({meshes:draft.meshes,blocks:[...scene.definitions],blockInstances:[draft.owner]});
  const read=deserializeOpenRhinoProject(serialized);
  if(!read.ok)throw Error(read.error);
  expect(read.project.blockInstances?.[0]).toMatchObject(draft.owner);
  expect(read.project.meshes.map(m=>m.color)).toEqual([one.color,glass.color]);
  expect(read.project.meshes.map(m=>m.opacity)).toEqual([.82,.38]);
  expect(read.project.blocks?.[1]?.meshes.map(m=>m.id)).toEqual([one.id,glass.id]);
});

it("rejects staleness or cancel without allocating IDs and refuses collisions or invalid points",()=>{
  const s=workspace();
  let attempts=0;
  const next=(k:string)=>{attempts++;return k+attempts;};
  for(const current of [
    {...s,session:{}},{...s,revision:8},{...s,layer:"Other"},{...s,writable:false},
    {...s,definitions:[structuredClone(first),second]},
  ]){
    const lease=armLocalComponent(s,first)!;
    expect(lease.matches(current)).toBe(false);
    expect(lease.place(current,point,new Set(),next).ok).toBe(false);
    expect(lease.place(s,point,new Set(),next).ok).toBe(false);
  }
  const canceled=armLocalComponent(s,first)!;
  canceled.cancel();
  expect(canceled.guides(point)).toEqual([]);
  expect(canceled.place(s,point,new Set(),next).ok).toBe(false);
  expect(armLocalComponent(s,first)!.place(s,[NaN,0,0],new Set(),next).ok).toBe(false);
  expect(attempts).toBe(0);
  expect(armLocalComponent(s,first)!.place(s,point,new Set(["mesh-instance-2"]),allocate()).ok).toBe(false);
});

it("lists in-project definitions but refuses case-ambiguous and unsupported definitions",()=>{
  const ambiguous={...first,name:first.name.toLowerCase()};
  const s=workspace();
  expect(localComponentChoice([first,ambiguous],first)).toBe(false);
  expect(armLocalComponent({...s,definitions:[first,ambiguous]},first)).toBeNull();
  const curve={...first,curves:[{kind:"Line" as const,closed:false,points:[{x:0,y:0,z:0},{x:1,y:0,z:0}]}]};
  expect(localComponentChoice([curve],curve)).toBe(false);
  expect(armLocalComponent({...s,definitions:[curve]},curve)).toBeNull();
  expect(armLocalComponent({...s,writable:false},first)).toBeNull();
});

function creationScope():LocalComponentCreationScope{
  return {...workspace(),meshes:[one,{...glass,layer:"Glazing"}],meshIds:[one.id,glass.id],mixed:false,
    writableLayers:new Set([one.layer,"Glazing"]),blocked:new Set()};
}

it("creates a persisted in-place owner with exact original identities, geometry, layers and per-member material",()=>{
  const s=creationScope();
  const original=structuredClone(s.meshes);
  // JSON project snapshots canonicalize the sign of zero in triangle normals.
  const fileMeshes=JSON.parse(JSON.stringify(original));
  const lease=armLocalComponentCreation(s)!;
  const out=lease.create(s,new Set(s.meshIds),()=>"created-owner");
  if(!out.ok)throw Error(out.error);
  expect(out.owner.objectIds).toEqual(s.meshIds);
  expect(out.owner.insertion).toEqual(out.def.basePoint);
  expect(out.def.meshes).toEqual(fileMeshes);
  expect(out.def.meshes[0]).not.toBe(s.meshes[0]);
  expect(s.meshes).toEqual(original);

  const store=new DocumentStore<{blocks:OpenRhinoBlockDef[];owners:typeof out.owner[]}>();
  let extra={blocks:[] as OpenRhinoBlockDef[],owners:[] as typeof out.owner[]};
  store.commit({sceneMeshes:[...s.meshes]},()=>extra,()=>{},"update");
  const snapshot=store.getSnapshot();
  store.commit({blocks:[out.def],blockInstances:[out.owner]},()=>extra,()=>{
    extra={blocks:[out.def],owners:[out.owner]};
  });
  expect(store.getSnapshot()).toBe(snapshot);
  const reopen=deserializeOpenRhinoProject(serializeOpenRhinoProjectStrict({meshes:store.getSnapshot().sceneMeshes,
    blocks:extra.blocks,blockInstances:extra.owners,layers:[{name:one.layer,color:[150,160,170]},{name:"Glazing",color:[150,160,170]}]}));
  if(!reopen.ok)throw Error(reopen.error);
  expect(reopen.project.blocks).toEqual(extra.blocks);
  expect(reopen.project.blockInstances).toEqual(extra.owners);
  expect(reopen.project.meshes).toEqual(fileMeshes);

  // A legacy instance-only color override is valid geometry and must not
  // become the definition's appearance or spill into later placements.
  const scene={blocks:extra.blocks,blockInstances:extra.owners,
    meshes:reopen.project.meshes.map((mesh,i)=>i===0?{...mesh,color:[11,77,133] as Pt,opacity:.29}:mesh)};
  const moved=stageBlockMoves(scene,[...s.meshIds],[8,2,-1],new Set());
  if(!moved.ok)throw Error(moved.error);
  const scaled=stageSeparatePlacement({blocks:scene.blocks,blockInstances:moved.patch.blockInstances!,
    meshes:scene.meshes.map(m=>moved.moved.get(m.id)??m)},[...s.meshIds],
    {mode:"scale",pivot:[0,0,0],translate:[0,0,0],scale:[2,2,2],rotateDeg:[0,0,0]},new Set());
  if(!scaled.ok)throw Error(scaled.error);
  expect(scaled.next.blocks).toBe(scene.blocks);
  expect(scaled.next.meshes[0]).toMatchObject({id:one.id,color:[11,77,133],opacity:.29});
  expect(scaled.next.blockInstances[0]).toMatchObject({id:out.owner.id,blockName:out.def.name,scale:2});
  const reuse={...s,definitions:[out.def]};
  const placed=armLocalComponent(reuse,out.def)!.place(reuse,point,new Set(s.meshIds),allocate());
  if(!placed.ok)throw Error(placed.error);
  expect(placed.meshes.map(m=>m.opacity)).toEqual([.82,.38]);
  expect(placed.meshes.map(m=>m.color)).toEqual([one.color,glass.color]);
  expect(store.undo(()=>extra,state=>{extra=state;})).toBe(true);
  expect(extra).toEqual({blocks:[],owners:[]});
  expect(store.getSnapshot().sceneMeshes).toEqual(fileMeshes);
});

it("refuses changed selection, mixed/owned/locked sources, duplicate IDs and lossy geometry before commit",()=>{
  const s=creationScope();
  for(const invalid of [
    {...s,mixed:true}, {...s,writable:false}, {...s,blocked:new Set([glass.id])},
    {...s,writableLayers:new Set([one.layer])}, {...s,meshIds:[one.id,one.id]},
    {...s,meshes:[...s.meshes,{...one}]}, {...s,meshes:[{...one,opacity:NaN},s.meshes[1]!]},
  ])expect(armLocalComponentCreation(invalid)).toBeNull();
  for(const changed of [
    {...s,session:{}}, {...s,revision:8}, {...s,layer:"Glazing"}, {...s,mixed:true},
    {...s,meshIds:[glass.id,one.id]}, {...s,definitions:[...s.definitions]},
    {...s,meshes:[{...s.meshes[0]!,color:[100,70,33] as Pt},s.meshes[1]!]},
  ]){
    const lease=armLocalComponentCreation(s)!;
    const next=()=>{throw Error("invalid source cannot allocate an owner");};
    expect(lease.create(changed,new Set(),next).ok).toBe(false);
    expect(lease.create(s,new Set(),next).ok).toBe(false);
  }
  const occupied=armLocalComponentCreation(s)!;
  expect(occupied.create(s,new Set(["owned"]),()=>"owned").ok).toBe(false);
});
