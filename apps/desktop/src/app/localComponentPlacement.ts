import type { OpenRhinoBlockDef, OpenRhinoBlockInstance } from "../core/projectIO";
import { transformMeshLocal } from "../core/geometry/localOps";
import { subPt, type Pt } from "../core/geometry/math";
import type { TriMeshData } from "../types/blueprint";
import { stageBlockMoves } from "./blockMove";
import { stageSeparateInsert } from "./memberInsert";
import { clone } from "./sceneHelpers";

type Workspace = {
  session:object;
  revision:number;
  layer:string;
  writable:boolean;
  definitions:readonly OpenRhinoBlockDef[];
};

export type LocalComponentWorkspace = Workspace;
export type LocalComponentDraft = {owner:OpenRhinoBlockInstance;meshes:TriMeshData[]};

const fail = (error:string)=>({ok:false as const,error});
const finitePoint=(p:readonly number[])=>p.length===3&&p.every(v=>Number.isFinite(v)&&Math.abs(v)<=1e9);
const meshVertexBudget=100000;
const componentMemberBudget=32;
const folded=(value:string)=>value.trim().toLowerCase();

function validAppearance(mesh:TriMeshData){
  return mesh.color.length===3&&mesh.color.every(v=>Number.isInteger(v)&&v>=0&&v<=255) &&
    [mesh.opacity,mesh.roughness,mesh.metalness].every(v=>v===undefined||(Number.isFinite(v)&&v>=0&&v<=1));
}

function validGeometry(mesh:TriMeshData) {
  return mesh.positions.length>=3 && mesh.normals.length===mesh.positions.length && !mesh.bakeSource &&
    !mesh.vertexColors?.length && !mesh.heatmapMeta && mesh.positions.every(finitePoint) &&
    mesh.normals.every(finitePoint) && mesh.edges.every(finitePoint) &&
    mesh.indices.length>=3 && mesh.indices.length%3===0 && mesh.indices.length<=6*meshVertexBudget &&
    mesh.indices.every(i=>Number.isSafeInteger(i)&&i>=0&&i<mesh.positions.length);
}

/** A SketchUp Create draft links the existing world meshes in place. It does
 * not call Rhino Block (which merges the original and its appearances). */
export type LocalComponentCreationScope = Workspace & {
  meshes:readonly TriMeshData[];
  meshIds:readonly string[];
  mixed:boolean;
  writableLayers:ReadonlySet<string>;
  blocked:ReadonlySet<string>;
};
function sameWorkspace(before:Workspace,after:Workspace){
  return before.writable && after.writable && before.session===after.session &&
    before.revision===after.revision && before.layer===after.layer && before.definitions===after.definitions;
}
function creationMembers(scope:LocalComponentCreationScope):TriMeshData[]|null{
  const ids=new Set(scope.meshIds);
  if(!scope.writable || scope.mixed || !ids.size || ids.size>componentMemberBudget || ids.size!==scope.meshIds.length)return null;
  const found=new Map<string,TriMeshData>();
  for(const mesh of scope.meshes)if(ids.has(mesh.id)){
    if(found.has(mesh.id) || !mesh.id.trim() || !scope.writableLayers.has(mesh.layer) || scope.blocked.has(mesh.id))return null;
    found.set(mesh.id,mesh);
  }
  const ordered=scope.meshIds.map(id=>found.get(id));
  if(ordered.some(mesh=>!mesh))return null;
  return ordered as TriMeshData[];
}
export function armLocalComponentCreation(start:LocalComponentCreationScope){
  const originals=creationMembers(start);
  if(!originals || originals.reduce((sum,mesh)=>sum+mesh.positions.length,0)>meshVertexBudget ||
    !originals.every(mesh=>validGeometry(mesh)&&validAppearance(mesh)))return null;
  let consumed=false;
  return {
    create(current:LocalComponentCreationScope,occupied:ReadonlySet<string>,nextOwnerId:()=>string){
      const live=creationMembers(current);
      if(consumed)return fail("The component creation is already closed.");
      consumed=true;
      if(!sameWorkspace(start,current) || !live || live.length!==originals.length || live.some((mesh,i)=>mesh!==originals[i]))
        return fail("The document, layer or exact selection changed. No component was created.");
      const names=new Set(current.definitions.map(def=>folded(def.name)));
      let i=1;
      while(names.has("component_"+i))i++;
      // A deterministic world-space anchor makes the original placement an
      // identity transform; the user can later pick where this anchor lands.
      const basePoint:Pt=[Infinity,Infinity,Infinity];
      for(const mesh of originals)for(const p of mesh.positions)for(const k of [0,1,2] as const)
        basePoint[k]=Math.min(basePoint[k],p[k]);
      const def:OpenRhinoBlockDef={name:"Component_"+i,basePoint,meshes:originals.map(clone),curves:[]};
      const id=nextOwnerId();
      if(!id.trim()||occupied.has(id)||originals.some(mesh=>mesh.id===id))return fail("Cannot allocate a unique component ID.");
      const owner:OpenRhinoBlockInstance={id,instanceId:id,blockName:def.name,objectIds:originals.map(mesh=>mesh.id),
        insertion:[...basePoint],scale:1,angleDeg:0};
      owner.memberIds=[...owner.objectIds];
      const check=stageBlockMoves({blocks:[def],blockInstances:[owner],meshes:originals},owner.objectIds,[0,0,0],new Set());
      return check.ok ? {ok:true as const,def,owner} : fail(check.error);
    },
  };
}

/** For UI badges only. A live placement rechecks geometry and ownership. */
export function localComponentChoice(definitions:readonly OpenRhinoBlockDef[],definition:OpenRhinoBlockDef){
  const name=folded(definition.name);
  return Boolean(name)&&definitions.filter(item=>folded(item.name)===name).length===1 &&
    !definition.curves.length && definition.meshes.length>0 && definition.meshes.length<=componentMemberBudget &&
    definition.meshes.every(mesh=>!mesh.bakeSource&&!mesh.vertexColors?.length&&!mesh.heatmapMeta);
}

export function armLocalComponent(workspace:Workspace,definition:OpenRhinoBlockDef){
  if(!workspace.writable || !workspace.layer || !workspace.definitions.includes(definition) ||
     !localComponentChoice(workspace.definitions,definition) || !finitePoint(definition.basePoint) ||
     definition.meshes.reduce((n,mesh)=>n+mesh.positions.length,0)>meshVertexBudget ||
     new Set(definition.meshes.map(mesh=>mesh.id)).size!==definition.meshes.length ||
     !definition.meshes.every(mesh=>Boolean(mesh.id)&&validGeometry(mesh))) return null;
  const low:Pt=[Infinity,Infinity,Infinity],high:Pt=[-Infinity,-Infinity,-Infinity];
  for(const mesh of definition.meshes)for(const p of mesh.positions)for(const k of [0,1,2] as const){
    low[k]=Math.min(low[k],p[k]-definition.basePoint[k]);
    high[k]=Math.max(high[k],p[k]-definition.basePoint[k]);
  }
  let consumed=false;
  const matches=(current:Workspace)=>!consumed && sameWorkspace(workspace,current) && current.definitions.includes(definition) &&
    localComponentChoice(current.definitions,definition);
  return {
    label:definition.name,
    matches,
    cancel(){consumed=true;},
    guides(point:Pt){
      if(consumed||!finitePoint(point))return [];
      const corners=Array.from({length:8},(_,i)=>point.map((v,k)=>v+((i&(1<<k))?high[k]!:low[k]!)) as Pt);
      if(!corners.every(finitePoint))return [];
      return corners.flatMap((from,i)=>[1,2,4].flatMap(bit=>{
        if(i&bit)return [];
        const to=corners[i|bit]!;
        return from.every((v,k)=>v===to[k])?[]:[{from,to,dashed:true}];
      }));
    },
    place(current:Workspace,point:Pt,occupied:ReadonlySet<string>,nextId:(kind:"blk"|"mesh")=>string) {
      if(!matches(current)){
        consumed=true;
        return fail("The document, definition, or active layer changed. No component was placed.");
      }
      consumed=true; // even an invalid final hit cannot replay the previous ticket
      if(!finitePoint(point))return fail("Pick a finite insertion point within the supported coordinate range.");
      const owner:OpenRhinoBlockInstance={id:nextId("blk"),blockName:definition.name,
        objectIds:definition.meshes.map(()=>nextId("mesh")),insertion:[...point],scale:1,angleDeg:0};
      const ids=[owner.id,...owner.objectIds];
      if(new Set(ids).size!==ids.length||ids.some(id=>!id||occupied.has(id)))return fail("Instance or member IDs are not unique.");
      const translate=subPt(point,definition.basePoint);
      const world=definition.meshes.map(mesh=>transformMeshLocal(mesh,{translate}));
      if(world.some(mesh=>!validGeometry(mesh)))return fail("The definition or placement cannot produce valid mesh geometry.");
      if(world.length>1)return stageSeparateInsert(definition,world,owner,occupied,current.layer);
      const mesh={...world[0]!,id:owner.objectIds[0]!,name:definition.name+" <Block>",layer:current.layer};
      const check=stageBlockMoves({blocks:[definition],blockInstances:[owner],meshes:[mesh]},owner.objectIds,[0,0,0],new Set());
      return check.ok ? {ok:true as const,owner,meshes:[mesh]} : fail(check.error);
    },
  };
}
