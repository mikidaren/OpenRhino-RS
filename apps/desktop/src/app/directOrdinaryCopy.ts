import type {GumballTransformDelta} from "../types/blueprint";
import type {DocSnapshot} from "./types";
import {expandSelectionForGroupsAndBlocks,type GroupEditContext} from "../rhino/groupEdit";
import {stageOrdinaryDelete} from "./ordinaryDeleteGuard";
import {restoreBlockLinks} from "./blockTransaction";

type Live = {session:object;revision:number;scene:Pick<DocSnapshot,"sceneMeshes"|"sceneCurves"|"groups"|"blocks"|"blockInstances"|"deletedMeshIds"|"subdCages"|"sketchRectangleOwners"|"layers"|"hiddenMeshIds"|"lockedMeshIds"|"hiddenCurveIds"|"lockedCurveIds">;edit:GroupEditContext;exact:boolean};
export type DirectOrdinaryCopyLease = {ids:string[];current():boolean;commit(delta:GumballTransformDelta):void};

/** A direct pointer drag owns ordinary scene IDs from its press to release.
 * Blueprint previews, hidden fragments, and native owners cannot mint copies. */
export function beginDirectOrdinaryCopy(id:string,read:()=>Live,
  apply:(ids:string[],delta:GumballTransformDelta)=>void):DirectOrdinaryCopyLease|undefined {
  const start=read();
  if(start.exact || start.edit?.kind==="block")return;
  const {scene}=start;
  const ids=expandSelectionForGroupsAndBlocks([id],scene.groups??[],scene.blockInstances??[],start.edit);
  if(!ids.length)return;
  const meshes=new Set(scene.sceneMeshes.map(m=>m.id)),curves=new Set(scene.sceneCurves.map(c=>c.id));
  if (ids.some(id=>meshes.has(id)===curves.has(id) || scene.deletedMeshIds?.includes(id) ||
      scene.subdCages?.some(([owner])=>owner===id) || scene.sketchRectangleOwners?.some(r=>r.meshId===id))) return;
  if(!stageOrdinaryDelete(new Set(ids),scene).ok)return;
  if(scene.blockInstances?.some(inst=>inst.objectIds.some(member=>ids.includes(member))) &&
    !restoreBlockLinks({...scene,blocks:scene.blocks??[],blockInstances:scene.blockInstances??[]}).ok)return;
  let ended=false;
  const current=()=>{
    const live=read();
    return !ended && !live.exact && start.session===live.session && start.revision===live.revision && start.edit===live.edit;
  };
  return {ids,current,commit(delta){
    if(!current()||!delta.copy||delta.mode!=="translate"||!delta.translate.every(Number.isFinite))return;
    ended=true;apply(ids,delta);
  }};
}
