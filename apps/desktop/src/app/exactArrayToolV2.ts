import type { CPlanePt as Point, CPlaneState } from "../viewport/cplane";
import { viewportInteractionGeneration } from "../rhino/interactionPreference";
import { beginCell } from "../rhino/unitCell";
import { startInteractiveSession, type SessionStepOutcome } from "../rhino/interactive";
import type { InteractiveSessionState, TriMeshData } from "../types/blueprint";
import type { bindKernelViewportV2 } from "./kernelViewportV2";
import type { createExactInteractionSelectionV2 } from "./exactInteractionSelectionV2";
import type { createExactAppSessionV2 } from "./exactAppSessionV2";
import type { KernelRenderCacheV2 } from "./kernelReadProjectionV2";
import type { ExactTranslatedCopyV2 } from "./exactAuthoringV2";
import type { CommandLog } from "./commands/dispatch/commandContracts";
import { uid } from "./sceneHelpers";

type State=InteractiveSessionState;
type Selection=ReturnType<ReturnType<typeof createExactInteractionSelectionV2>["get"]>;
type Kind="Array"|"ArrayLinear";

export type ExactArrayGestureV2={
  meshes:readonly TriMeshData[];
  maxItems:number;
  alive():boolean;
  accept?():SessionStepOutcome;
  submit(offsets:readonly Point[]):void;
};

function previewMesh(cache:KernelRenderCacheV2):TriMeshData {
  const {origin,x_axis:x,y_axis:y,normal:z}=cache.placement;
  const vector=([a,b,c]:readonly number[]):Point=>[a*x.x+b*y.x+c*z.x,a*x.y+b*y.y+c*z.y,a*x.z+b*y.z+c*z.z];
  const world=(p:readonly number[]):Point=>{const [a,b,c]=vector(p);return [a+origin.x,b+origin.y,c+origin.z];};
  // Display buffers only. Native copies never accept this tessellation.
  return {id:cache.bodyId,name:cache.bodyId,layer:"Default",color:[150,155,160],
    positions:cache.positions.map(world),normals:cache.normals.map(vector),indices:[...cache.indices],edges:cache.edges.map(world)};
}

export function startExactArrayV2(name:Kind, binding:ReturnType<typeof bindKernelViewportV2>|undefined,
  readSelection:()=>Selection, owner:ReturnType<typeof createExactAppSessionV2>, readPlane:()=>CPlaneState,
  report:CommandLog):SessionStepOutcome {
  const reject=(message:string):SessionStepOutcome=>({status:"cancel",session:null,logMessage:name+": "+message+" No geometry changed."});
  const current=owner.active(),lease=owner.current(), plane=readPlane(), generation=viewportInteractionGeneration();
  if(!current||!lease||!binding||binding.view.documentGraph||!current.controller.canSave())
    return reject("Exact arrays require editable standalone native bodies in the current document.");
  const view=binding.view;
  function documentLive(){
    const currentLease=owner.current();
    return owner.active()===current&&currentLease?.documentId===lease?.documentId&&currentLease?.revision===lease?.revision&&
      readPlane()===plane&&viewportInteractionGeneration()===generation;
  }
  function targets(snapshot:Selection) {
    if(snapshot.view!==view||snapshot.curve||snapshot.subObjects?.length||snapshot.group?.curves.length)return;
    const picks=snapshot.group?.bodies??(snapshot.body?.intent==="body"?[snapshot.body.pick]:[]);
    if(!picks.length||!picks.every(pick=>!!binding!.bodyEditSelection(pick)))return;
    const ids=new Set(picks.map(p=>p.bodyId));
    const caches=view.caches.filter(c=>ids.has(c.bodyId));
    return caches.length===ids.size ? caches.map(previewMesh) : undefined;
  }
  function accept():SessionStepOutcome {
    if(!documentLive())return reject("The exact revision or workplane changed.");
    const snapshot=readSelection(), meshes=targets(snapshot);
    if(!meshes)return {status:"continue",session:selecting,logMessage:name+": select one or more whole exact bodies, then press Enter."};
    const maxItems=1+Math.floor(512/meshes.length);
    if(maxItems<2)return reject("Too many exact sources for one atomic copy.");
    let submitted=false;
    const live=()=>!submitted&&documentLive()&&readSelection()===snapshot;
    const gesture:ExactArrayGestureV2={
      meshes,maxItems,alive:live,
      submit(offsets){
        if(!live()){report("info",name+": stale selection or revision. No geometry changed.");return;}
        if(!offsets.length||offsets.length>=maxItems||offsets.some(d=>!d.every(Number.isFinite))){
          report("info",name+": invalid or oversized exact array. No geometry changed.");return;
        }
        const transfers=offsets.flatMap(([x,y,z])=>meshes.map((m):ExactTranslatedCopyV2=>({
          sourceId:m.id,newBodyId:uid("body"),displacement:{x,y,z},
        })));
        submitted=true;
        void current!.controller.copyBodiesTranslated(lease!,transfers).then(result=>{
          if(result.kind==="published")report("result",name+": "+transfers.length+" exact copies placed. One Undo restores the originals.");
          else report(result.kind==="quarantined"?"error":"info",name+": exact copy result "+result.kind+".");
        });
      },
    };
    const staged=name==="Array"?beginCell(plane,meshes,[],maxItems):{
      status:"continue" as const,session:startInteractiveSession(name,{},meshes.map(m=>m.id)),
    };
    return staged.session ? {...staged,session:{...staged.session,exactArray:gesture}} : staged;
  }
  const selecting:State={...startInteractiveSession(name,{},[]),
    exactArray:{meshes:[],maxItems:0,alive:documentLive,accept,submit(){}}};
  return targets(readSelection()) ? accept() : {status:"continue",session:selecting,logMessage:selecting.prompt};
}

export function applyExactArrayOutcomeV2(gesture:ExactArrayGestureV2,outcome:SessionStepOutcome):void {
  if (outcome.cellEdit) gesture.submit(outcome.cellEdit.offsets);
  const step=outcome.transformAction;
  if(step?.kind==="array_linear" && step.arrayVector && step.arrayCount){
    const [x,y,z]=step.arrayVector;
    gesture.submit(Array.from({length:step.arrayCount-1},(_,i)=>[x*(i+1),y*(i+1),z*(i+1)]));
  }
}
