import {exactSelectionTransformGhostV2} from "./exactTransformGhostV2";
import { cplaneZAxis, type CPlanePt as Point, type CPlaneState } from "../viewport/cplane";
import { viewportInteractionGeneration } from "../rhino/interactionPreference";
import { beginCell } from "../rhino/unitCell";
import { exactPolarQuarterTurn } from "../rhino/arrayPolarInput";
import { startInteractiveSession, type SessionStepOutcome } from "../rhino/interactive";
import type { CurveData, InteractiveSessionState, TriMeshData, Vec3 } from "../types/blueprint";
import type { bindKernelViewportV2 } from "./kernelViewportV2";
import type { createExactInteractionSelectionV2 } from "./exactInteractionSelectionV2";
import type { createExactAppSessionV2 } from "./exactAppSessionV2";
import type { KernelCurveRenderCacheV2, KernelDisplayPlacementV2, KernelRenderCacheV2 } from "./kernelReadProjectionV2";
import type { CommandLog } from "./commands/dispatch/commandContracts";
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
    report:CommandLog, options:{Axis?:"CPlane"|"WorldZ"}={}):SessionStepOutcome {
  const reject=(message:string):SessionStepOutcome=>({status:"cancel",session:null,logMessage:name+": "+message});
  const current=owner.active(),lease=owner.current(),plane=readPlane(),generation=viewportInteractionGeneration();
  if(!current||!lease||!binding||!current.controller.canSave())
    return reject("An editable exact document is required.");
  const {view}=binding;
  const documentLive=()=>{
    const activeLease=owner.current();
    return owner.active()===current&&activeLease?.documentId===lease.documentId&&activeLease.revision===lease.revision&&
      readPlane()===plane&&viewportInteractionGeneration()===generation;
  };
  const accept=():SessionStepOutcome=>{
    if(!documentLive())return reject("The exact revision or workplane changed.");
    const snapshot=readSelection(), selection=resolveExactBatchSelectionV2(snapshot,binding);
    if(!selection)return {status:"continue",session:selecting,logMessage:name+": select whole exact curves or bodies, then press Enter."};
    const meshes=selection.bodies.map(previewMesh), curves=selection.curves.map(previewCurve);
    if(selection.points?.length)meshes.push(exactSelectionTransformGhostV2({bodies:[],curves:[],points:selection.points}));
    const vertices=meshes.reduce((n,m)=>n+m.positions.length+m.edges.length,0)+curves.reduce((n,c)=>n+c.points.length,0);
    const maxItems=1+Math.min(Math.floor(512/selection.targets.length),Math.floor(200000/Math.max(1,vertices)));
    if(maxItems<2)return reject("Selection exceeds the exact array preview limit.");
    let submitted=false;
    const live=()=>!submitted&&documentLive()&&readSelection()===snapshot;
    const gesture:ExactArrayGestureV2={meshes,curves,maxItems,alive:live,submit(pattern){
      if(!live()){report("info",name+": stale selection or revision. No geometry changed.");return;}
      const count=pattern.kind==="rectangular"?pattern.counts.reduce((a,b)=>a*b,1)-1:pattern.copies;
      const outputs=count<maxItems?mintExactBatchDestinationsV2(selection,view,count):[];
      if(!outputs.length){report("info",name+": invalid or oversized exact array. No geometry changed.");return;}
      submitted=true;
      void current.controller.execute(lease,{type:"array_batch",targets:selection.targets,pattern,outputs}).then(result=>{
        if(result.kind==="published")report("result",name+": "+outputs.length+" exact copies placed. One Undo removes the copies.");
        else if(result.kind==="rejected")report("error",name+": "+("message" in result && result.message ? result.message : "exact array refused ("+result.code+")."));
        else report(result.kind==="quarantined"?"error":"info",name+": exact array result "+result.kind+".");
      });
    }};
    const ids=selection.targets.map(t=>t.id);
    const staged:SessionStepOutcome=name==="Array"?beginCell(plane,meshes,curves,maxItems):{
      status:"continue",session:startInteractiveSession(name,name==="ArrayPolar"?{
        Count:String(Math.min(maxItems,4)),Axis:options.Axis??"CPlane",
      }:{},ids),
    };
    if(!staged.session)return staged;
    return {...staged,session:{...staged.session,exactArray:gesture,...(name==="ArrayPolar"?{
      polarNormal:options.Axis==="WorldZ"?[0,0,1]:cplaneZAxis(plane),
    }:{})}};
  };
  const selecting:InteractiveSessionState={...startInteractiveSession(name,{},[]),
    exactArray:{meshes:[],curves:[],maxItems:0,alive:documentLive,accept,submit(){}}};
  return resolveExactBatchSelectionV2(readSelection(),binding) ? accept() : {status:"continue",session:selecting,logMessage:selecting.prompt};
}

export function applyExactArrayOutcomeV2(gesture:ExactArrayGestureV2,outcome:SessionStepOutcome):void {
  if(outcome.status!=="commit")return;
  if(outcome.cellEdit){
    const {cell,worldSteps}=outcome.cellEdit;
    const [nx,ny,nz]=cell.counts, [x,y,z]=worldSteps;
    gesture.submit({kind:"rectangular",counts:[nx,ny,nz],world_steps:[xyz(x),xyz(y),xyz(z)]});
  }
  const step=outcome.transformAction;
  if(step?.kind==="array_linear" && step.arrayVector && step.arrayCount){
    gesture.submit({kind:"linear",world_step:xyz(step.arrayVector),copies:step.arrayCount-1});
  }
  if(step?.kind==="array_polar" && step.pivot && step.arrayCount && step.rotateDegZ!==undefined && step.polarNormal){
    const quarter=exactPolarQuarterTurn(step.arrayCount,step.rotateDegZ,step.polarNormal);
    if(quarter)gesture.submit({kind:"polar",world_pivot:xyz(step.pivot),world_axis:xyz(step.polarNormal),
      quarter_turn_step:quarter,copies:step.arrayCount-1});
  }
}
