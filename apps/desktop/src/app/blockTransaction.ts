import type { OpenRhinoBlockDef,OpenRhinoBlockInstance } from "../core/projectIO";
import type { CurveData,GumballTransformDelta,TriMeshData } from "../types/blueprint";
import { stageSeparatePlacement } from "./stageSeparatePlacement";
import { stageBlockPlacement } from "./blockPlacement";

/** Include both arrays in the existing deep-cloned DocSnapshot; never serialize
 * session identity, draft, reverse index or history into the project file. */
export interface BlockSnapshot {
  blocks:OpenRhinoBlockDef[];
  blockInstances:OpenRhinoBlockInstance[];
}
export interface BlockScene extends BlockSnapshot {
  sceneMeshes:TriMeshData[];
  sceneCurves:CurveData[];
}
export interface BlockEditContext {
  session:object;
  revision:number;
  scene:BlockScene;
  unavailable:ReadonlySet<string>;
}

const fail=(error:string)=>({ok:false as const,error});

/** Validate before changing any ref or popping history. Rebuild rather than
 * reuse the reverse index from the document we are leaving. */
export function restoreBlockLinks(s:BlockScene) {
  const names=new Set<string>(),ids=new Set<string>(),members=new Set<string>();
  const index=new Map<string,string>();
  for(const def of s.blocks){
    if(!def.name.trim() || names.has(def.name)) return fail("Ambiguous definition.");
    names.add(def.name);
  }
  for(const objects of [s.sceneMeshes,s.sceneCurves]) for(const {id} of objects){
    if (!id) continue;
    if(members.has(id)) return fail("Ambiguous scene member.");
    members.add(id);
  }
  for(const b of s.blockInstances){
    if (!b.id.trim() || ids.has(b.id) || !names.has(b.blockName) ||
        (b.instanceId!==undefined && b.instanceId!==b.id)) return fail("Ambiguous block identity.");
    ids.add(b.id);
    const alias=b.memberIds;
    if(!b.objectIds.length || (alias && (alias.length!==b.objectIds.length ||
      b.objectIds.some((v,i)=>v!==alias[i])))) return fail("Inconsistent block members.");
    for (const id of b.objectIds) {
      if (!members.has(id) || index.has(id)) return fail("Missing or multiply owned block member.");
      index.set(id,b.id);
    }
  }
  return {ok:true as const,index};
}

/** No private undo stack. Confirm yields one atomic patch for the existing
 * synchronous commit() call; callers must not await between confirm and commit.
 * Source records are immutable. Advance revision on all document changes and
 * on undo/redo, and replace session on Open/New even for identical files. */
export function prepareBlockEdit(ctx:BlockEditContext,instanceId:string,input:GumballTransformDelta) {
  return preparePlacement(ctx,instanceId,input);
}

/** Opt-in for one complete separate-mesh instance. No implicit expansion. */
export function prepareSeparateTranslation(ctx:BlockEditContext,instanceId:string,
  ids:readonly string[],translate:[number,number,number]) {
  return preparePlacement(ctx,instanceId,{
    mode:"translate",translate,scale:[1,1,1],rotateDeg:[0,0,0],pivot:[0,0,0],
  },[...ids]);
}

function preparePlacement(ctx:BlockEditContext,instanceId:string,input:GumballTransformDelta,ids?:string[]) {
  const {session,revision,scene}=ctx;
  if (!Number.isSafeInteger(revision) || revision<0) return fail("Invalid document revision.");
  const {sceneMeshes,sceneCurves,blocks,blockInstances}=scene;
  const delta=structuredClone(input);
  const stage=(live:BlockEditContext)=>{
    const links=restoreBlockLinks(live.scene);
    if(!links.ok) return links;
    const source={meshes:live.scene.sceneMeshes,blocks:live.scene.blocks,
      blockInstances:live.scene.blockInstances};
    if(ids){
      if(!ids.every(id=>links.index.get(id)===instanceId)) return fail("Block selection changed.");
      return stageSeparatePlacement(source,ids,delta,live.unavailable);
    }
    return stageBlockPlacement(source,instanceId,delta,live.unavailable);
  };
  const draft=stage(ctx);
  if(!draft.ok) return draft;
  const target=draft.next.blockInstances.find(b=>b.id===instanceId)!.objectIds[0]!;
  const preview=structuredClone(draft.next.meshes.find(m=>m.id===target)!);
  let finished=false;
  return {
    ok:true as const,preview,
    cancel(){finished=true;},
    confirm(live:BlockEditContext){
      if(finished) return fail("Block edit already ended.");
      finished=true;
      if(live.session!==session || live.revision!==revision ||
         live.scene.blocks!==blocks || live.scene.blockInstances!==blockInstances ||
         live.scene.sceneMeshes!==sceneMeshes || live.scene.sceneCurves!==sceneCurves)
        return fail("Document changed. Restart the edit.");
      const result=stage(live);
      if(!result.ok) return result;
      return {ok:true as const,patch:{sceneMeshes:result.next.meshes,blockInstances:result.next.blockInstances}};
    },
  };
}
