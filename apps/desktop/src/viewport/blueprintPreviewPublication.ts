import {useEffect,useMemo,useRef,useState} from "react";
import {MultiViewModel} from "./multiViewModel";
import {disposeObject} from "./constants";
import {adoptPreparedSnapPointIndex} from "./snapPointIndex";
import {packPreviewSnapMeshes,unpackPreviewSnapReply,type PackedPreviewSnapReply} from "./blueprintPreviewSnapWire";
import type {SnapCandidate,SnapSegment} from "./osnap";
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
type SnapArgs={meshes:TriMeshData[];hidden:Set<string>;publish:(points:SnapCandidate[])=>void;failed?:(message:string)=>void;spawn?:()=>Worker};
/** Every request owns its Worker; a late reply after cancellation is inert. */
function prepareBlueprintSnapPoints({meshes,hidden,publish,failed=()=>{},spawn:makeWorker=spawn}:SnapArgs):()=>void {
  let active=true,worker:Worker|undefined;
  const stop=()=>{if(!active)return;active=false;worker?.terminate();worker=undefined;};
  const fail=(message:string)=>{if(!active)return;stop();failed(message);};
  try{
    worker=makeWorker();
    worker.onmessage=({data:reply}:MessageEvent<PackedPreviewSnapReply>)=>{
      if(!active)return;
      const rows=unpackPreviewSnapReply(reply);
      if(!rows||(!adoptPreparedSnapPointIndex(rows,reply.index)&&rows.length>128)){fail("Invalid exact snap Worker reply.");return;}
      stop();publish(rows);
    };
    worker.onerror=event=>fail(event.message||"Exact snap Worker failed.");worker.onmessageerror=()=>fail("Exact snap Worker reply could not be read.");
    const data=packPreviewSnapMeshes(meshes,hidden);
    worker.postMessage(data,[data.rows.buffer,data.positions.buffer,data.edges.buffer,data.indices.buffer] as ArrayBuffer[]);
  }catch(error){fail(error instanceof Error?error.message:String(error));}
  return stop;
}
type PublishSnapArgs=Omit<SnapArgs,"publish">&{enabled:boolean;snapCandidatesRef:{current:SnapCandidate[]};snapSegmentsRef:{current:SnapSegment[]};ready:()=>void};
/** A snap transition never owns, disposes, or rebuilds the resident model. */
export function publishBlueprintSnapCandidates({enabled,snapCandidatesRef,snapSegmentsRef,ready,...args}:PublishSnapArgs):()=>void {
  snapCandidatesRef.current=[];snapSegmentsRef.current=[];
  if(!enabled)return ()=>{};
  return prepareBlueprintSnapPoints({...args,publish:points=>{snapCandidatesRef.current=points;ready();}});
}
/** The candidate algorithm depends only on actual preview geometry and hidden
 * IDs (not display mode or the locked/dimmed decoration of the same mesh). */
export function useBlueprintPreviewSnapReadiness(staging:boolean,enabled:boolean,result:EvaluationResult|null|undefined,hiddenIds:readonly string[],snapCandidatesRef:{current:SnapCandidate[]},snapSegmentsRef:{current:SnapSegment[]}){
  const hidden=useStablePreviewIdLists(staging,[hiddenIds])[0];
  const [prepared,setPrepared]=useState<object|null>(null),[failure,setFailure]=useState<{key:object|null;message:string}|null>(null),[attempt,setAttempt]=useState(0);
  const key=useMemo(()=>staging&&enabled?{}:null,[staging,enabled,result,hidden,attempt]);
  useEffect(()=>{
    if(!staging)return;
    return publishBlueprintSnapCandidates({enabled:!!key,meshes:result?.meshes??[],hidden:new Set(hidden),snapCandidatesRef,snapSegmentsRef,
      ready:()=>setPrepared(key),failed:message=>setFailure({key,message})});
  // The generation identity already contains all current inputs.
  // eslint-disable-next-line react-hooks/exhaustive-deps
  },[staging,key]);
  return {pending:!!key&&prepared!==key,error:key&&failure?.key===key?failure.message:undefined,retry:()=>setAttempt(v=>v+1)};
}
/** Prepare all geometry and exact snap points off-screen, in bounded main
 * thread slices, then publish together. No partial body/pick set is visible. */
export function stageBlueprintPreview({meshes,hidden,prepareSnaps=true,removed,build,publish,failed=()=>{},spawn:makeWorker=spawn,
  schedule=(fn)=>window.setTimeout(fn,0),unschedule=(id)=>window.clearTimeout(id),
  clock=()=>performance.now()}:Args):()=>void {
  const root=new MultiViewModel(), records=new Map<number,MeshRecord>();
  let timer:number|undefined, cancelled=false, done=false, cursor=0, points:SnapCandidate[]|undefined; let stopSnaps=()=>{};
  // Detached old materials are also retired in slices. A cancelled stage
  // releases both its own partial roots and any remaining detached old roots.
  const release=()=>{
    // Detached stale display roots can be large too. Never block a newer
    // publication while retiring their independent resources.
    const abandoned=removed.concat(root.detachRootsFrom(0));removed.length=0;
    const retire=()=>{const deadline=clock()+6;let n=0;while(abandoned.length&&(n===0||clock()<deadline)&&n<96){disposeObject(abandoned.pop()!);n++;}if(abandoned.length)schedule(retire);};
    if(abandoned.length)schedule(retire);
  };
  const finish=()=>{
    if(cancelled||done||cursor!==meshes.length||removed.length||!points)return;
    try{stopSnaps();publish({root,records,points});done=true;}
    catch(error){fail(error instanceof Error?error.message:String(error));}
  };
  function fail(message:string){
    if(cancelled||done)return;
    cancelled=true;if(timer!==undefined)unschedule(timer);stopSnaps();release();records.clear();failed(message);
  }
  if(!prepareSnaps)points=[];
  else stopSnaps=prepareBlueprintSnapPoints({meshes,hidden,spawn:makeWorker,failed:fail,publish:rows=>{points=rows;finish();}});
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
  return ()=>{if(cancelled||done)return;cancelled=true;if(timer!==undefined)unschedule(timer);stopSnaps();release();records.clear();};
}
