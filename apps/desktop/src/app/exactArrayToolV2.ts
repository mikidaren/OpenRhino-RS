import {exactSelectionTransformGhostV2} from "./exactTransformGhostV2";
import { cplaneZAxis, type CPlanePt as Point, type CPlaneState } from "../viewport/cplane";
import { viewportInteractionGeneration } from "../rhino/interactionPreference";
import { beginCell } from "../rhino/unitCell";
import { exactPolarQuarterTurn } from "../rhino/arrayPolarInput";
import { finishInteractiveSession, startInteractiveSession, type SessionStepOutcome } from "../rhino/interactive";
import type { CurveData, InteractiveSessionState, TriMeshData, Vec3 } from "../types/blueprint";
import type { bindKernelViewportV2 } from "./kernelViewportV2";
import type { createExactInteractionSelectionV2 } from "./exactInteractionSelectionV2";
import type { createExactAppSessionV2 } from "./exactAppSessionV2";
import type { KernelCurveRenderCacheV2, KernelDisplayPlacementV2, KernelReadProjectionV2, KernelRenderCacheV2 } from "./kernelReadProjectionV2";
import type { CommandLog } from "./commands/dispatch/commandContracts";
import {EXACT_PREVIEW_OUTPUT_LIMIT_V2} from "./exactAuthoringV2";
import type {ExactArrayRequestV2,createExactArrayDraftV2} from "./exactArrayDraftV2";
import type {ExactPreviewAuthorityV2} from "./exactPreviewAuthorityV2";
import { mintExactBatchDestinationsV2, resolveExactBatchSelectionV2 } from "./exactBatchTargetsV2";

type Selection = ReturnType<ReturnType<typeof createExactInteractionSelectionV2>["get"]>;
type Kind = "Array" | "ArrayLinear" | "ArrayPolar";
type NativeArrayPattern =
  | {kind:"linear"; world_step:Vec3; copies:number}
  | {kind:"rectangular"; counts:[number,number,number]; world_steps:[Vec3,Vec3,Vec3]}
  | {kind:"polar"; world_pivot:Vec3; world_axis:Vec3; quarter_turn_step:number; copies:number};

export type ExactArrayGestureV2 = {
  meshes:readonly TriMeshData[];
  curves:readonly CurveData[];
  maxItems:number;
  alive():boolean;
  accept?():SessionStepOutcome;
  submit(pattern:NativeArrayPattern):void;
  stage?(pattern:NativeArrayPattern):void;
  nativePreviewActive?():boolean;
  cancelPreview?():void;
};

const xyz = ([x,y,z]:Point):Vec3 => ({x:x===0?0:x,y:y===0?0:y,z:z===0?0:z});

function displayFrame({origin,x_axis:x,y_axis:y,normal:z}:KernelDisplayPlacementV2) {
  const vector = ([a,b,c]:readonly number[]):Point => [a*x.x+b*y.x+c*z.x,a*x.y+b*y.y+c*z.y,a*x.z+b*y.z+c*z.z];
  return {vector, world(p:readonly number[]):Point {
    const [a,b,c]=vector(p);
    return [a+origin.x,b+origin.y,c+origin.z];
  }};
}

// The geometry below only drives previews; ArrayBatch receives IDs and world vectors.
function previewMesh(cache:KernelRenderCacheV2):TriMeshData {
  const {world,vector}=displayFrame(cache.placement);
  return {id:cache.bodyId,name:cache.bodyId,layer:"Default",color:[150,155,160],
    positions:cache.positions.map(world),normals:cache.normals.map(vector),indices:[...cache.indices],edges:cache.edges.map(world)};
}

function previewCurve(cache:KernelCurveRenderCacheV2):CurveData {
  const {world}=displayFrame(cache.placement);
  return {id:cache.entityId,kind:cache.representation==="line"?"Line":"Polyline",closed:false,
    points:cache.positions.map(p=>xyz(world(p)))};
}

export function startExactArrayV2(name:Kind, binding:ReturnType<typeof bindKernelViewportV2>|undefined,
    readSelection:()=>Selection, owner:ReturnType<typeof createExactAppSessionV2>, readPlane:()=>CPlaneState,
    report:CommandLog, options:{Axis?:"CPlane"|"WorldZ";draft?:ReturnType<typeof createExactArrayDraftV2>;
      readAuthority?:()=>ExactPreviewAuthorityV2;readView?:()=>KernelReadProjectionV2|undefined;mintOwner?:()=>string}={}):SessionStepOutcome {
  const reject=(message:string):SessionStepOutcome=>({status:"cancel",session:null,logMessage:name+": "+message});
  const current=owner.active(),lease=owner.current(),plane=readPlane(),generation=viewportInteractionGeneration();
  if(!current||!lease||!binding||!current.controller.canSave())
    return reject("An editable exact document is required.");
  const {view}=binding,planeVersion=options.readAuthority?.().planeVersion;
  const documentLive=()=>{
    const activeLease=owner.current();
    return owner.active()===current&&activeLease?.documentId===lease.documentId&&activeLease.revision===lease.revision&&
      (!options.readView||options.readView()===view)&&readPlane()===plane&&
      options.readAuthority?.().planeVersion===planeVersion&&viewportInteractionGeneration()===generation;
  };
  const accept=():SessionStepOutcome=>{
    if(!documentLive())return reject("The exact revision or workplane changed.");
    const snapshot=readSelection(), selection=resolveExactBatchSelectionV2(snapshot,binding);
    if(!selection)return {status:"continue",session:selecting,logMessage:name+": select whole exact points, curves or bodies, then press Enter."};
    const meshes=selection.bodies.map(previewMesh), curves=selection.curves.map(previewCurve);
    if(selection.points?.length)meshes.push(exactSelectionTransformGhostV2({bodies:[],curves:[],points:selection.points}));
    const vertices=meshes.reduce((n,m)=>n+m.positions.length+m.edges.length,0)+curves.reduce((n,c)=>n+c.points.length,0);
    const linked=new Set(view.documentGraph?.status==="ready"?view.documentGraph.objects.map(row=>row.entityId):[]);
    const native=options.draft&&!selection.targets.some(({id})=>linked.has(id))?options.draft:undefined;
    const outputLimit=native?EXACT_PREVIEW_OUTPUT_LIMIT_V2:512;
    const maxItems=1+Math.min(Math.floor(outputLimit/selection.targets.length),Math.floor(200000/Math.max(1,vertices)));
    if(maxItems<2)return reject("Selection exceeds the exact array preview limit.");
    let submitted=false,prepared:{key:string;request:ExactArrayRequestV2}|undefined;
    const selectionVersion=options.readAuthority?.().selectionVersion;
    const authority=()=>documentLive()&&readSelection()===snapshot&&options.readAuthority?.().selectionVersion===selectionVersion;
    const live=()=>!submitted&&authority();
    if(options.draft&&!native)report("info",name+": linked objects keep the exact array edit, but do not have certified viewport preview.");
    const previewOwner=native?(options.mintOwner?.()??crypto.randomUUID()):undefined;
    const sourceKind=new Map([
      ...selection.curves.map(c=>[c.entityId,"curve"] as const),
      ...(selection.points??[]).map(p=>[p.entityId,"point"] as const),
    ]);
    function plan(pattern:NativeArrayPattern){
      const count=pattern.kind==="rectangular"?pattern.counts.reduce((a,b)=>a*b,1)-1:pattern.copies;
      const outputs=count<maxItems?mintExactBatchDestinationsV2(selection!,view,count):[];
      return {type:"array_batch" as const,targets:selection!.targets,pattern,outputs};
    }
    function draft(pattern:NativeArrayPattern){
      if(!native||!previewOwner||!live())return;
      const key=JSON.stringify(pattern);
      if(prepared?.key===key)return prepared.request;
      const command=plan(pattern);
      if(!command.outputs.length)return;
      const outputs=command.outputs.map(({entity_id},i)=>({id:entity_id,
        kind:sourceKind.get(command.targets[i%command.targets.length].id)??"body" as const}));
      const request={name,owner:previewOwner,lease:lease!,outputs,command,controller:current!.controller,current:authority};
      prepared={key,request};
      return request;
    }
    const gesture:ExactArrayGestureV2={meshes,curves,maxItems,alive:live,submit(pattern){
      if(!live()){if(native)native.cancel();report("info",name+": stale selection or revision. No geometry changed.");return;}
      if(native){
        const request=draft(pattern);
        submitted=true;
        if(request)native.confirm(request);
        else report("error",name+": invalid or oversized exact preview. No geometry changed.");
        return;
      }
      const command=plan(pattern);
      if(!command.outputs.length){report("info",name+": invalid or oversized exact array. No geometry changed.");return;}
      submitted=true;
      void current.controller.execute(lease,command).then(result=>{
        if(result.kind==="published")report("result",name+": "+command.outputs.length+" exact copies placed. One Undo removes the copies.");
        else if(result.kind==="rejected")report("error",name+": "+("message" in result && result.message ? result.message : "exact array refused ("+result.code+")."));
        else report(result.kind==="quarantined"?"error":"info",name+": exact array result "+result.kind+".");
      });
    },...(native?{
      stage(pattern:NativeArrayPattern){const request=draft(pattern);if(request)native.stage(request);},
      nativePreviewActive:()=>!!prepared,
      cancelPreview:()=>{native.cancel(true);},
    }:{})};
    const ids=selection.targets.map(t=>t.id);
    const staged:SessionStepOutcome=name==="Array"?beginCell(plane,meshes,curves,maxItems):{
      status:"continue",session:startInteractiveSession(name,name==="ArrayPolar"?{
        Count:String(Math.min(maxItems,4)),Axis:options.Axis??"CPlane",
      }:{},ids),
    };
    if(!staged.session)return staged;
    return {...staged,session:{...staged.session,exactArray:gesture,
      ...(native?{exactDocumentCancel:gesture.cancelPreview}:{}),...(name==="ArrayPolar"?{
      polarNormal:options.Axis==="WorldZ"?[0,0,1]:cplaneZAxis(plane),
    }:{})}};
  };
  const selecting:InteractiveSessionState={...startInteractiveSession(name,{},[]),
    exactArray:{meshes:[],curves:[],maxItems:0,alive:documentLive,accept,submit(){}}};
  return resolveExactBatchSelectionV2(readSelection(),binding) ? accept() : {status:"continue",session:selecting,logMessage:selecting.prompt};
}

function acceptedPattern(outcome:SessionStepOutcome):NativeArrayPattern|undefined {
  if(outcome.status!=="commit")return;
  if(outcome.cellEdit){
    const {cell,worldSteps}=outcome.cellEdit;
    const [nx,ny,nz]=cell.counts, [x,y,z]=worldSteps;
    return {kind:"rectangular",counts:[nx,ny,nz],world_steps:[xyz(x),xyz(y),xyz(z)]};
  }
  const step=outcome.transformAction;
  if(step?.kind==="array_linear" && step.arrayVector && step.arrayCount)
    return {kind:"linear",world_step:xyz(step.arrayVector),copies:step.arrayCount-1};
  if(step?.kind==="array_polar" && step.pivot && step.arrayCount && step.rotateDegZ!==undefined && step.polarNormal){
    const quarter=exactPolarQuarterTurn(step.arrayCount,step.rotateDegZ,step.polarNormal);
    if(quarter)return {kind:"polar",world_pivot:xyz(step.pivot),world_axis:xyz(step.polarNormal),
      quarter_turn_step:quarter,copies:step.arrayCount-1};
  }
}

export function applyExactArrayOutcomeV2(gesture:ExactArrayGestureV2,outcome:SessionStepOutcome):void {
  if(outcome.status==="cancel"){gesture.cancelPreview?.();return;}
  const confirmed=acceptedPattern(outcome);
  if(confirmed){gesture.submit(confirmed);return;}
  // Keep the existing points/options and final Enter/click. Once Rhino's
  // current state can finish, stage that exact pattern without committing it.
  const next=outcome.session;
  if(!gesture.stage||next?.exactArray!==gesture||!(next.unitCell?next.stepIndex===6:
    next.commandName==="ArrayLinear"?next.pickedPoints.length===2:next.commandName==="ArrayPolar"&&next.stepIndex===3))return;
  const staged=acceptedPattern(finishInteractiveSession(next,""));
  if(staged)gesture.stage(staged);
}
