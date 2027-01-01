import {parseModelLength,type MeasurementUnit} from "../core/measurement";
import {explicitOptions,triple} from "./exactTypedEditV2";
import {exactSelectionTransformGhostV2} from "./exactTransformGhostV2";
import { cplaneZAxis, type CPlanePt as Point, type CPlaneState } from "../viewport/cplane";
import { viewportInteractionGeneration } from "../rhino/interactionPreference";
import { beginCell } from "../rhino/unitCell";
import { exactPolarAngleStep, exactPolarQuarterTurn, validPolarCount, validPolarAngle } from "../rhino/arrayPolarInput";
import { exactArrayStageOutcome, startInteractiveSession, type SessionStepOutcome } from "../rhino/interactive";
import type { CurveData, InteractiveSessionState, TriMeshData, Vec3 } from "../types/blueprint";
import type { bindKernelViewportV2 } from "./kernelViewportV2";
import type { createExactInteractionSelectionV2 } from "./exactInteractionSelectionV2";
import type { createExactAppSessionV2 } from "./exactAppSessionV2";
import type { KernelCurveRenderCacheV2, KernelDisplayPlacementV2, KernelReadProjectionV2, KernelRenderCacheV2 } from "./kernelReadProjectionV2";
import type { CommandLog } from "./commands/dispatch/commandContracts";
import {EXACT_PREVIEW_OUTPUT_LIMIT_V2} from "./exactAuthoringV2";
import type {ExactArrayRequestV2,createExactArrayDraftV2} from "./exactArrayDraftV2";
import type {ExactPreviewAuthorityV2} from "./exactPreviewAuthorityV2";
import { MAX_ARRAY_BATCH_OUTPUTS_V2, mintExactBatchDestinationsV2, resolveExactBatchSelectionV2 } from "./exactBatchTargetsV2";

type Selection = ReturnType<ReturnType<typeof createExactInteractionSelectionV2>["get"]>;
type Kind = "Array" | "ArrayLinear" | "ArrayPolar";
type NativeArrayPattern =
  | {kind:"linear"; world_step:Vec3; copies:number}
  | {kind:"rectangular"; counts:[number,number,number]; world_steps:[Vec3,Vec3,Vec3]}
  | {kind:"translations"; world_displacements:Vec3[]}
  | {kind:"polar"; world_pivot:Vec3; world_axis:Vec3; quarter_turn_step:number; copies:number}
  | {kind:"polar_angle"; world_pivot:Vec3; world_axis:Vec3; radians_step:number; copies:number};

/** Count/Step are existing catalog options. Number is Rhino's documented count
 * name. A supplied Step is a world vector, not a point or total array span. */
export type ExactLinearArrayInlineV2=Readonly<{count:number;step?:Point}>;
export function parseExactLinearArrayInlineV2(raw:string,units:MeasurementUnit):ExactLinearArrayInlineV2|string|undefined{
  if(!raw.trim())return;
  const args=explicitOptions(raw), invalid="ArrayLinear: supply a whole Count (or Number) and optional finite nonzero world Step=x,y,z. No geometry changed.";
  if(!args||[...args.keys()].some(k=>!["count","number","step"].includes(k))||
      args.has("count")===args.has("number"))return invalid;
  const countRaw=args.get("count")??args.get("number")!;
  const count=Number(countRaw);
  if(!/^\d+$/.test(countRaw)||!Number.isSafeInteger(count)||count<2||count>MAX_ARRAY_BATCH_OUTPUTS_V2+1)return invalid;
  const stepRaw=args.get("step");
  if(stepRaw===undefined)return {count};
  const parsed=triple(stepRaw,v=>parseModelLength(v,units));
  if(!parsed)return invalid;
  const step:Point=[parsed.x,parsed.y,parsed.z];
  if(!step.some(v=>v!==0)||!step.every(v=>Number.isFinite(v*(count-1))))return invalid;
  return {count,step};
}

export type ExactPolarArrayOptionsV2=Readonly<{Axis?:"CPlane"|"WorldZ";count?:number;angle?:number}>;
export function parseExactPolarArrayOptionsV2(raw:string,units:MeasurementUnit):ExactPolarArrayOptionsV2|string|undefined {
  if(!raw.trim())return;
  const args=explicitOptions(raw.trim().replace(/^_/,""));
  const invalid="ArrayPolar: specify Count (or Items), Angle, Axis=CPlane/WorldZ; then pick the center. No geometry changed.";
  if(!args||[...args.keys()].some(k=>!["count","items","angle","axis","rotate","zoffset"].includes(k))||args.has("count")&&args.has("items"))return invalid;
  if(args.has("rotate")&&args.get("rotate")?.toLowerCase()!=="yes"||args.has("zoffset")&&parseModelLength(args.get("zoffset")!,units)!==0)
    return "ArrayPolar: the native kernel requires Rotate=Yes and ZOffset=0. No geometry changed.";
  const rawAxis=args.get("axis")?.toLowerCase(),rawCount=args.get("count")??args.get("items"),rawAngle=args.get("angle");
  if(rawAxis&&rawAxis!=="worldz"&&rawAxis!=="cplane")return invalid;
  const count=rawCount===undefined?undefined:Number(rawCount),angle=rawAngle===undefined?undefined:Number(rawAngle);
  if(count!==undefined&&(!/^\d+$/.test(rawCount!)||!validPolarCount(count)||count>4097)||
     angle!==undefined&&(!/^[+-]?(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?$/.test(rawAngle!)||!validPolarAngle(angle)))return invalid;
  return {...(rawAxis?{Axis:rawAxis==="worldz"?"WorldZ" as const:"CPlane" as const}:{}),
    ...(count!==undefined?{count}:{}),...(angle!==undefined?{angle}:{})};
}
export type ExactArrayGestureV2 = {
  meshes:readonly TriMeshData[];
  curves:readonly CurveData[];
  maxItems:number;
  /** Inclusive station count for bounded display-only ghosts. Larger valid
   * patterns keep the guide and exact planned count, not fabricated geometry. */
  previewMaxItems?:number;
  targetCount?:number;
  alive():boolean;
  accept?():SessionStepOutcome;
  submit(pattern:NativeArrayPattern):void;
  stage?(pattern:NativeArrayPattern):void;
  confirmOutcome?(session:InteractiveSessionState,outcome:SessionStepOutcome):SessionStepOutcome;
  clearStagedPreview?():void;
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
      readAuthority?:()=>ExactPreviewAuthorityV2;readView?:()=>KernelReadProjectionV2|undefined;mintOwner?:()=>string;
      inlineLinear?:ExactLinearArrayInlineV2;inlinePolar?:ExactPolarArrayOptionsV2;readUnits?:()=>MeasurementUnit}={}):SessionStepOutcome {
  const reject=(message:string):SessionStepOutcome=>({status:"cancel",session:null,logMessage:name+": "+message});
  const current=owner.active(),lease=owner.current(),plane=readPlane(),generation=viewportInteractionGeneration();
  const inline=options.inlineLinear,polar=options.inlinePolar,units=options.readUnits?.();
  if((inline&&name!=="ArrayLinear")||(polar&&name!=="ArrayPolar"))return reject("Options do not match this array command.");
  if(!current||!lease||!binding||!current.controller.canSave())
    return reject("An editable exact document is required.");
  const {view}=binding,planeVersion=options.readAuthority?.().planeVersion;
  const documentLive=()=>{
    const activeLease=owner.current();
    return owner.active()===current&&activeLease?.documentId===lease.documentId&&activeLease.revision===lease.revision&&
      (!options.readView||options.readView()===view)&&readPlane()===plane&&
      options.readAuthority?.().planeVersion===planeVersion&&(!(inline||polar)||options.readUnits?.()===units)&&viewportInteractionGeneration()===generation;
  };
  const accept=():SessionStepOutcome=>{
    if(!documentLive())return reject("The exact revision or workplane changed.");
    const snapshot=readSelection(), selection=resolveExactBatchSelectionV2(snapshot,binding);
    if(!selection)return {status:"continue",session:selecting,logMessage:name+": select whole exact points, curves or bodies, then press Enter."};
    const targetCount=selection.targets.length;
    const maxItems=1+Math.floor(MAX_ARRAY_BATCH_OUTPUTS_V2/targetCount);
    if(maxItems<2)return reject("Selection exceeds the native array output capacity (4096 new objects per command).");
    if(inline&&(!Number.isSafeInteger(inline.count)||inline.count<2||inline.count>maxItems))
      return reject("Inline count exceeds the native array output capacity for this selection.");
    if(polar?.count!==undefined&&polar.count>maxItems)return reject("Polar count exceeds the native array output capacity for this selection.");
    const linked=new Set(view.documentGraph?.status==="ready"?view.documentGraph.objects.map(row=>row.entityId):[]);
    const native=options.draft&&!selection.instances?.length&&!selection.targets.some(({id})=>linked.has(id))?options.draft:undefined;
    const vertices=selection.bodies.reduce((n,b)=>n+b.positions.length+b.edges.length,0)
      +selection.curves.reduce((n,c)=>n+c.positions.length,0)+(selection.points?.length??0);
    // Linked occurrences may expand far beyond their root count. Use the
    // station guide without copying their potentially huge display hierarchy.
    const previewMaxItems=selection.instances?.length?1:1+Math.min(
      Math.floor((native?EXACT_PREVIEW_OUTPUT_LIMIT_V2:512)/targetCount),Math.floor(200000/Math.max(1,vertices)));
    const meshes=previewMaxItems>=2?selection.bodies.map(previewMesh):[];
    const curves=previewMaxItems>=2?selection.curves.map(previewCurve):[];
    if(previewMaxItems>=2&&selection.points?.length)
      meshes.push(exactSelectionTransformGhostV2({bodies:[],curves:[],points:selection.points},view));
    let submitted=false,prepared:{key:string;request:ExactArrayRequestV2}|undefined,reportedGuide:string|undefined;
    const selectionVersion=options.readAuthority?.().selectionVersion;
    const authority=()=>documentLive()&&readSelection()===snapshot&&options.readAuthority?.().selectionVersion===selectionVersion;
    const live=()=>!submitted&&authority();
    if(options.draft&&!native)report("info",name+": associated or occurrence objects use a display guide; native confirmation places every valid copy.");
    const previewOwner=native?(options.mintOwner?.()??crypto.randomUUID()):undefined;
    const sourceKind=new Map([
      ...selection.curves.map(c=>[c.entityId,"curve"] as const),
      ...(selection.points??[]).map(p=>[p.entityId,"point"] as const),
    ]);
    function stations(pattern:NativeArrayPattern){
      return pattern.kind==="rectangular"?pattern.counts.reduce((a,b)=>a*b,1)-1:
        pattern.kind==="translations"?pattern.world_displacements.length:pattern.copies;
    }
    function validCount(count:number){return Number.isSafeInteger(count)&&count>=1&&count<maxItems;}
    function plan(pattern:NativeArrayPattern){
      const count=stations(pattern);
      const outputs=validCount(count)?mintExactBatchDestinationsV2(selection!,view,count):[];
      return {type:"array_batch" as const,targets:selection!.targets,pattern,outputs};
    }
    function canStage(pattern:NativeArrayPattern){const count=stations(pattern);return !!native&&validCount(count)&&count<previewMaxItems;}
    function guideText(pattern:NativeArrayPattern){
      return name+": guide only, "+stations(pattern)*targetCount+" planned native copies. Enter or click to apply all, Esc to cancel.";
    }
    function clearStaged(){if(prepared){prepared=undefined;native?.cancel();}}
    function stage(pattern:NativeArrayPattern){
      if(!live())return;
      if(!canStage(pattern)){
        clearStaged();
        const key=JSON.stringify(pattern);
        if(validCount(stations(pattern))&&key!==reportedGuide){reportedGuide=key;report("info",guideText(pattern));}
        return;
      }
      const request=draft(pattern);if(request)native!.stage(request);
    }
    function draft(pattern:NativeArrayPattern){
      if(!native||!previewOwner||!live()||!canStage(pattern))return;
      const key=JSON.stringify(pattern);
      if(prepared?.key===key)return prepared.request;
      const command=plan(pattern);
      if(!command.outputs.length)return;
      const outputs=command.outputs.map((out,i)=>out.kind==="entity"
        ?{id:out.entity_id,kind:sourceKind.get(command.targets[i%command.targets.length].id)??"body" as const}
        :undefined).filter((x):x is {id:string;kind:"body"|"curve"|"point"}=>!!x);
      if(outputs.length!==command.outputs.length)return;
      const request={name,owner:previewOwner,lease:lease!,outputs,command,controller:current!.controller,current:authority};
      prepared={key,request};
      return request;
    }
    const gesture:ExactArrayGestureV2={meshes,curves,maxItems,previewMaxItems,targetCount,alive:live,submit(pattern){
      if(!live()){native?.cancel();report("info",name+": stale selection or revision. No geometry changed.");return;}
      if(canStage(pattern)){
        const request=draft(pattern);
        if(!request||native!.previewStatus(request)!=="ready"){
          report("info",name+": all exact copies must draw before confirmation. No geometry changed.");return;
        }
        submitted=true;
        native!.confirm(request);
        return;
      }
      const command=plan(pattern);
      if(!command.outputs.length){report("info",name+": invalid or oversized exact array. No geometry changed.");return;}
      submitted=true;
      const execute=()=>{
        if(!authority()||!current.controller.canSave()){
          report("info",name+": selection, document or preview changed. No geometry changed.");return;
        }
        void current.controller.execute(lease,command).then(result=>{
          if(result.kind==="published")report("result",name+": "+command.outputs.length+" exact copies placed. One Undo removes the copies.");
          else if(result.kind==="rejected")report("error",name+": "+("message" in result && result.message ? result.message : "exact array refused ("+result.code+")."));
          else report(result.kind==="quarantined"?"error":"info",name+": exact array result "+result.kind+".");
        });
      };
      // A smaller staged pattern may have owned a real lease. Never issue a
      // direct write until its asynchronous cancellation has been verified.
      if(native)void native.retireForDirect().then(retired=>{
        if(retired)execute();else report("error",name+": previous native preview could not be retired. No fallback was attempted.");
      });else execute();
    },
      stage,
      confirmOutcome(session:InteractiveSessionState,outcome:SessionStepOutcome){
        if(!live()){native?.cancel(true);return reject("Selection, revision, units or workplane changed. No geometry changed.");}
        const pattern=acceptedPattern(outcome);
        if(!pattern||!validCount(stations(pattern)))return reject("Invalid or oversized native array. No geometry changed.");
        if(!canStage(pattern))return outcome; // explicit confirmation of the guide, never a failed native preview
        const request=draft(pattern);
        if(!request)return reject("Invalid exact preview. No geometry changed.");
        const status=native!.previewStatus(request);
        if(status==="ready")return outcome;
        if(status==="unavailable")return reject("Native preview is unavailable. No geometry changed.");
        return {status:"continue",session,logMessage:name+": all exact preview copies must draw before confirmation. Zoom out if needed, then press Enter or click again."};
      },
      clearStagedPreview:clearStaged,
      nativePreviewActive:()=>!!prepared,
      cancelPreview:()=>{native?.cancel(true);},
    };
    const ids=selection.targets.map(t=>t.id);
    const staged:SessionStepOutcome=name==="Array"?beginCell(plane,meshes,curves,maxItems,true):{
      status:"continue",session:startInteractiveSession(name,name==="ArrayPolar"?{
        Count:String(polar?.count??Math.min(maxItems,native?6:4)),Axis:options.Axis??"CPlane",
        ...(polar?.angle!==undefined?{Angle:String(polar.angle)}:{}),
      }:inline?{Items:String(inline.count)}:{},ids),
    };
    if(!staged.session)return staged;
    if(inline?.step){
      const v=inline.step;
      if(!v.some(n=>n!==0)||!v.every(n=>Number.isFinite(n*(inline.count-1))))return reject("Invalid world step.");
      // The two coordinates encode the explicitly supplied vector for the
      // existing finish routine, not simulated viewport reference clicks.
      // Native preview suppresses display-derived ghosts before returning.
      const pattern:NativeArrayPattern={kind:"linear",world_step:xyz(v),copies:inline.count-1};
      const exactPreview=canStage(pattern);
      const prompt=exactPreview?"ArrayLinear: review the certified native step preview, Enter or click to apply, Esc to cancel.":guideText(pattern);
      const session:InteractiveSessionState={...staged.session,selectedTargetIds:ids,exactArray:gesture,
        exactDocumentCancel:gesture.cancelPreview,stepIndex:3,prompt,canFinishWithEnter:true,pickedPoints:[[0,0,0],[...v]]};
      gesture.accept=()=>{
        if(!live()){native?.cancel(true);return reject("Selection, revision, units or workplane changed. No geometry changed.");}
        if(exactPreview){
          const request=draft(pattern);
          const status=request?native!.previewStatus(request):"unavailable";
          if(status==="unavailable")return reject("Native preview is unavailable. No geometry changed.");
          if(status==="waiting")return {status:"continue",session,
            logMessage:"ArrayLinear: all exact preview copies must draw before confirmation. Zoom out if needed, then press Enter or click again."};
        }
        return {status:"commit",session:null,transformAction:{kind:"array_linear",targetIds:ids,
          arrayCount:inline.count,arrayVector:[...v],pivot:[0,0,0]},logMessage:"ArrayLinear: confirmed native step."};
      };
      stage(pattern);
      return {status:"continue",logMessage:prompt,session};
    }
    const initialPrompt=name==="ArrayLinear"
      ?inline?"First reference point (array direction start):":name+": enter total count (2–"+maxItems+"):"
      :staged.session.prompt;
    return {...staged,logMessage:initialPrompt,session:{...staged.session,prompt:initialPrompt,
      ...(name==="ArrayLinear"&&inline?{stepIndex:1}:{}),
      selectedTargetIds:ids,exactArray:gesture,
      exactDocumentCancel:gesture.cancelPreview,...(name==="ArrayPolar"?{
      polarNormal:options.Axis==="WorldZ"?[0,0,1]:cplaneZAxis(plane),
    }:{})}};
  };
  const selecting:InteractiveSessionState={...startInteractiveSession(name,inline?{Items:String(inline.count)}:polar?{...(polar.count!==undefined?{Count:String(polar.count)}:{}),...(polar.angle!==undefined?{Angle:String(polar.angle)}:{})}:{},[]),
    ...(inline?.step?{prompt:"ArrayLinear: select whole exact objects, then press Enter to preview the supplied world step."}:{}),
    exactArray:{meshes:[],curves:[],maxItems:0,alive:documentLive,accept,submit(){}}};
  return resolveExactBatchSelectionV2(readSelection(),binding) ? accept() : {status:"continue",session:selecting,logMessage:selecting.prompt};
}

function acceptedPattern(outcome:SessionStepOutcome):NativeArrayPattern|undefined {
  if(outcome.status!=="commit")return;
  if(outcome.cellEdit){
    const {cell,offsets,worldSteps}=outcome.cellEdit;
    const [nx,ny,nz]=cell.counts, [x,y,z]=worldSteps;
    if(worldSteps.every(step=>step.filter(v=>v!==0).length<=1))
      return {kind:"rectangular",counts:[nx,ny,nz],world_steps:[xyz(x),xyz(y),xyz(z)]};
    // Scaled binary64 axes of a tilted CPlane need not be exactly orthogonal.
    // Reuse its visible stations (Z fastest) in native output order (X fastest).
    const stations:Vec3[]=[];
    for(let k=0;k<nz;k++)for(let j=0;j<ny;j++)for(let i=0;i<nx;i++){
      if(i||j||k)stations.push(xyz(offsets[(i*ny+j)*nz+k-1]));
    }
    return {kind:"translations",world_displacements:stations};
  }
  const step=outcome.transformAction;
  if(step?.kind==="array_linear" && step.arrayVector && step.arrayCount)
    return {kind:"linear",world_step:xyz(step.arrayVector),copies:step.arrayCount-1};
  if(step?.kind==="array_polar" && step.pivot && step.arrayCount && step.rotateDegZ!==undefined && step.polarNormal){
    const quarter=exactPolarQuarterTurn(step.arrayCount,step.rotateDegZ,step.polarNormal);
    if(quarter)return {kind:"polar",world_pivot:xyz(step.pivot),world_axis:xyz(step.polarNormal),
      quarter_turn_step:quarter,copies:step.arrayCount-1};
    const radians=exactPolarAngleStep(step.arrayCount,step.rotateDegZ,step.polarNormal);
    if(radians!==undefined)return {kind:"polar_angle",world_pivot:xyz(step.pivot),world_axis:xyz(step.polarNormal),
      radians_step:radians,copies:step.arrayCount-1};
  }
}

export function applyExactArrayOutcomeV2(gesture:ExactArrayGestureV2,outcome:SessionStepOutcome):void {
  if(outcome.status==="cancel"){gesture.cancelPreview?.();return;}
  const confirmed=acceptedPattern(outcome);
  if(confirmed){gesture.submit(confirmed);return;}
  // Keep the existing points/options and final Enter/click. Once Rhino's
  // current state can finish, stage that exact pattern without committing it.
  const next=outcome.session;
  if(!gesture.stage||next?.exactArray!==gesture)return;
  if(!(next.unitCell?next.stepIndex===6:next.commandName==="ArrayLinear"?next.pickedPoints.length===2:
      next.commandName==="ArrayPolar"&&next.stepIndex===3)){
    gesture.clearStagedPreview?.();return;
  }
  const staged=acceptedPattern(exactArrayStageOutcome(next));
  if(staged)gesture.stage(staged);
}
