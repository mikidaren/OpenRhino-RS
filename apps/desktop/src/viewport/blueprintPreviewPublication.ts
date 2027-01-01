import {useRef} from "react";
import {MultiViewModel} from "./multiViewModel";
import {disposeObject} from "./constants";
import {adoptPreparedSnapPointIndex} from "./snapPointIndex";
import {packPreviewSnapMeshes,unpackPreviewSnapReply,type PackedPreviewSnapReply} from "./blueprintPreviewSnapWire";
import type {SnapCandidate} from "./osnap";
import type {EvaluationResult,TriMeshData} from "../types/blueprint";
import type {MeshRecord} from "./materials";
import type {KernelReadProjectionV2} from "../app/kernelReadProjectionV2";

const PREVIEW_THRESHOLD=512;
/** Narrow first path: exact Blueprint preview only, never committed/mixed CAD. */
export function shouldStageBlueprintPreview(result:EvaluationResult|null|undefined,extraMeshes:readonly unknown[],extraCurves:readonly unknown[],exactView:KernelReadProjectionV2|undefined) {
  return !!result?.exactBlueprint?.complete && result.meshes.length>=PREVIEW_THRESHOLD &&
    !result.curves.length && !result.blueprintVisuals?.length && !extraMeshes.length && !extraCurves.length && !(exactView&&Boolean(exactView.caches.length||exactView.pointCaches?.length||exactView.curveCaches?.length));
}

/** The App synthesizes preview lock IDs on each render. Equivalent ID
 * lists must not cancel a running publication (or restart a settled one). */
export function useStablePreviewIdLists(enabled:boolean, lists:readonly (readonly string[])[]) {
  const prior=useRef(lists);
  if(!enabled||!lists.every((row,i)=>row===prior.current[i]||
    row.length===prior.current[i]?.length&&row.every((id,j)=>id===prior.current[i][j]))) prior.current=lists;
  return prior.current;
}

export type StagedPreview = {root:MultiViewModel;records:Map<number,MeshRecord>;points:SnapCandidate[]};
type Args={
  meshes:TriMeshData[];hidden:Set<string>;prepareSnaps?:boolean;removed:ReturnType<MultiViewModel["detachRootsFrom"]>;
  build(root:MultiViewModel,mesh:TriMeshData,index:number):MeshRecord;
  publish(stage:StagedPreview):void;failed?:(message:string)=>void;
  // Owned cancellation, not a shared worker replying to the wrong generation.
  spawn?:()=>Worker;
  schedule?:(fn:()=>void)=>number;
  unschedule?:(id:number)=>void;
  clock?:()=>number;
};
const spawn=()=>new Worker(new URL("./blueprintPreviewSnap.worker.ts",import.meta.url),{type:"module"});
/** Prepare all geometry and exact snap points off-screen, in bounded main
 * thread slices, then publish together. No partial body/pick set is visible. */
export function stageBlueprintPreview({meshes,hidden,prepareSnaps=true,removed,build,publish,failed=()=>{},spawn:makeWorker=spawn,
  schedule=(fn)=>window.setTimeout(fn,0),unschedule=(id)=>window.clearTimeout(id),
  clock=()=>performance.now()}:Args):()=>void {
  const root=new MultiViewModel(), records=new Map<number,MeshRecord>();
  let timer:number|undefined, cancelled=false, done=false, cursor=0, points:SnapCandidate[]|undefined, worker:Worker|undefined;
  // Detached old materials are also retired in slices. A cancelled stage
  // releases both its own partial roots and any remaining detached old roots.
  const release=()=>{
    // Detached stale display roots can be large too. Never block a newer
    // publication while retiring their independent resources.
    const abandoned=removed.concat(root.detachRootsFrom(0));removed.length=0;
    const retire=()=>{const deadline=clock()+6;let n=0;while(abandoned.length&&(n===0||clock()<deadline)&&n<96){disposeObject(abandoned.pop()!);n++;}if(abandoned.length)schedule(retire);};
    if(abandoned.length)schedule(retire);
  };
  const closeWorker=()=>{worker?.terminate();worker=undefined;};
  const finish=()=>{
    if(cancelled||done||cursor!==meshes.length||removed.length||!points)return;
    try{closeWorker();publish({root,records,points});done=true;}
    catch(error){fail(error instanceof Error?error.message:String(error));}
  };
  function accept(reply:PackedPreviewSnapReply) {
    if(cancelled||done)return;
    closeWorker();
    const rows=unpackPreviewSnapReply(reply);
    if(!rows||(!adoptPreparedSnapPointIndex(rows,reply.index)&&rows.length>128)){fail("Invalid exact snap Worker reply.");return;}
    points=rows;finish();
  }
  function fail(message:string){
    if(cancelled||done)return;
    cancelled=true;if(timer!==undefined)unschedule(timer);closeWorker();release();records.clear();failed(message);
  }
  if(!prepareSnaps)points=[];
  else try{
    worker=makeWorker();
    worker.onmessage=({data}:MessageEvent<PackedPreviewSnapReply>)=>accept(data);
    worker.onerror=event=>fail(event.message||"Exact snap Worker failed.");worker.onmessageerror=()=>fail("Exact snap Worker reply could not be read.");
    const data=packPreviewSnapMeshes(meshes,hidden);
    worker.postMessage(data,[data.rows.buffer,data.positions.buffer,data.edges.buffer,data.indices.buffer] as ArrayBuffer[]);
  }catch(error){fail(error instanceof Error?error.message:String(error));}
  const step=()=>{
    timer=undefined;
    if(cancelled||done)return;
    const deadline=clock()+6; let work=0;
    while(removed.length&&(work===0||clock()<deadline)&&work<96){disposeObject(removed.pop()!);work++;}
    try{while(!removed.length&&cursor<meshes.length&&(work===0||clock()<deadline)&&work<96){
      const i=cursor++;if(!hidden.has(meshes[i].id))records.set(i,build(root,meshes[i],i));work++;
    }}catch(error){fail(error instanceof Error?error.message:String(error));return;}
    finish();
    if(!done&&(removed.length||cursor<meshes.length))timer=schedule(step);
  };
  if(!cancelled)timer=schedule(step);
  return ()=>{if(cancelled||done)return;cancelled=true;if(timer!==undefined)unschedule(timer);closeWorker();release();records.clear();};
}
