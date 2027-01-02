import {viewportInteractionProfile} from "../rhino/interactionPreference";
import {applyInteractivePoint,applyInteractiveTextInput,startInteractiveSession,type SessionStepOutcome} from "../rhino/interactive";
import {explicitScaleRotate} from "../rhino/explicitScaleRotate";
import type {InteractiveSessionState,InteractiveViewportPointSource,TriMeshData,Vec3} from "../types/blueprint";
import {cplaneZAxis,type CPlanePt} from "../viewport/cplane";
import {MAX_ROOT_BATCH_TARGETS_V2,mintExactCopyDestinationsV2,type ExactBatchSelectionV2,type ExactBatchTargetV2,type ExactBatchDestinationV2} from "./exactBatchTargetsV2";
import {transformGhostCenter} from "./exactTransformGhostV2";
import type {ExactMoveToolPortsV2} from "./exactMoveAppToolV2";
import type {ExactAlignAppPortsV2} from "./exactAlignAppToolV2";
import {createSplitResultPreviewV2} from "./splitResultPreviewV2";
import {parseModelLength,type MeasurementUnit} from "../core/measurement";
import {explicitOptions,numeric,triple} from "./exactTypedEditV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
import type {ExactMoveFrameV2} from "./exactTwoPointMoveV2";

import {exactSubGripFrameV2,exactSubObjectGumballFrameV2} from "./exactSubGripFrameV2";
import {exactSelectedComponentsV2} from "./exactSubobjectSetV2";
import {exactMmMoveCommand,hasMmSuffix,moveMmGesture,type ExactMoveMm} from "./exactMoveMillimetresV2";

type Axis="x"|"y"|"z";
type Axes=[boolean,boolean,boolean];
type BatchTransform =
  | {kind:"move";world_displacement:Vec3}
  | {kind:"rotate";world_pivot:Vec3;world_axis:Vec3;quarter_turns:number}
  | {kind:"rotate_angle";world_pivot:Vec3;world_axis:Vec3;radians:number}
  | {kind:"scale";world_pivot:Vec3;factors:Vec3}
  | {kind:"scale_axis";world_pivot:Vec3;world_axis:Vec3;factor:number}
  | {kind:"scale_plane";world_pivot:Vec3;world_normal:Vec3;factor:number}
  | {kind:"scale_reference";world_pivot:Vec3;axes:Axes;reference_length:number;target_length:number}
  | {kind:"mirror";world_axis:Axis;world_coordinate:number}
  | {kind:"mirror_plane";world_origin:Vec3;world_normal:Vec3};
export type SubobjectTargetV2={kind:"face";body:string;face:string}|{kind:"edge";body:string;edge:string}|{kind:"vertex";body:string;vertex:string};
export type ExactSubobjectSelectionV2={pick:import("./kernelReadProjectionV2").KernelDisplayPickV2;center:CPlanePt;target:SubobjectTargetV2;layer?:string;objectId?:string;
  components?:readonly {pick:import("./kernelReadProjectionV2").KernelDisplayPickV2;target:SubobjectTargetV2}[]};
export type ExactTransformCommandV2=ExactMoveMm
  | {type:"transform_batch";targets:readonly ExactBatchTargetV2[];transform:BatchTransform}
  | {type:"copy_batch";copies:readonly {source:ExactBatchTargetV2;destination:ExactBatchDestinationV2}[];transform:BatchTransform}
  | {type:"array_batch";targets:readonly ExactBatchTargetV2[];pattern:{kind:"translations";world_displacements:Vec3[]};outputs:readonly ExactBatchDestinationV2[]}
  | {type:"extract_subobject";source:SubobjectTargetV2;output_id:string;world_displacement:Vec3;layer?:string;object_id?:string}
  | {type:"copy_transform_subobject";source:SubobjectTargetV2;output_id:string;transform:BatchTransform;layer?:string;object_id?:string}
  | {type:"transform_subobject";target:SubobjectTargetV2;transform:BatchTransform}
  | {type:"transform_subobjects";targets:readonly SubobjectTargetV2[];transform:BatchTransform};
export function resolveExactSubobjectSelectionV2(
  snapshot:ReturnType<ReturnType<typeof import("./exactInteractionSelectionV2").createExactInteractionSelectionV2>["get"]>,
  binding:ReturnType<typeof import("./kernelViewportV2").bindKernelViewportV2>&{owns?:(pick:ExactSubobjectSelectionV2["pick"])=>boolean},
):ExactSubobjectSelectionV2|undefined{
  if(snapshot.view!==binding.view||snapshot.body?.intent==="body"||snapshot.curve||
    snapshot.group?.bodies.length||snapshot.group?.curves.length||snapshot.group?.points?.length||
    snapshot.drawingOccurrences?.length||binding.view.documentGraph?.status==="unavailable")return;
  const picks=exactSelectedComponentsV2(snapshot);
  if(!picks.length)return;
  const graph=binding.view.documentGraph;
  const components=[] as NonNullable<ExactSubobjectSelectionV2["components"]>[number][];
  const caches=new Map(binding.view.caches.map(c=>[c.bodyId,c]));
  for(const pick of picks){
    const cache=caches.get(pick.bodyId);
    if(!cache||pick.documentId!==binding.view.documentId||pick.revision!==binding.view.revision||
       binding.ownsBody(pick)||binding.owns?.(pick)!==true)return;
    if(graph?.status==="ready"){
      const object=graph.objects.find(o=>o.entityId===pick.bodyId);
      if(object){
        const layer=graph.layers.find(l=>l.id===object.layer);
        if(object.mode==="hidden"||object.mode==="locked"||layer?.visible===false||layer?.locked===true)return;
      }
    }
    const validFace=pick.kind==="face"&&!!binding.faceEditSelection([pick]);
    const validEdge=pick.kind==="edge"&&cache.edgeSegmentIds.includes(pick.id);
    const validVertex=pick.kind==="vertex"&&!!cache.topologyVertices?.some(v=>v.id===pick.id);
    if(!validFace&&!validEdge&&!validVertex)return;
    const target:SubobjectTargetV2=pick.kind==="face"?{kind:"face",body:pick.bodyId,face:pick.id}:
      pick.kind==="vertex"?{kind:"vertex",body:pick.bodyId,vertex:pick.id}:{kind:"edge",body:pick.bodyId,edge:pick.id};
    components.push({pick,target});
  }
  const {pick,target}=components[components.length-1]!,cache=caches.get(pick.bodyId)!;
  const frame=components.length>1?exactSubObjectGumballFrameV2(binding.view.caches,picks):exactSubGripFrameV2(cache,pick);
  if((components.length>1||pick.kind==="vertex")&&!frame)return;
  const center:CPlanePt=frame?.center??[cache.placement.origin.x,cache.placement.origin.y,cache.placement.origin.z];
  const layer=graph?.status==="ready"?(graph.objects.find(o=>o.entityId===pick.bodyId)?.layer??graph.layers.find(l=>l.visible&&!l.locked)?.id):undefined;
  const objectId=layer?crypto.randomUUID():undefined;
  return {pick,center,target,layer,objectId,...components.length>1?{components}: {}};
}
export function exactSubobjectTransformCommandV2(sub:ExactSubobjectSelectionV2,transform:BatchTransform,copy:boolean):ExactTransformCommandV2|undefined{
  if(sub.components?.length){
    if(copy)return;
    return {type:"transform_subobjects",targets:sub.components.map(c=>c.target),transform};
  }
  if(copy){
    const output={source:sub.target,output_id:`${sub.pick.kind==="face"?"sheet":sub.pick.kind==="vertex"?"pt":"crv"}_${crypto.randomUUID().slice(0,8)}`,
      ...(sub.layer&&sub.objectId?{layer:sub.layer,object_id:sub.objectId}:{})};
    return transform.kind==="move"?{type:"extract_subobject",...output,world_displacement:transform.world_displacement}
      :{type:"copy_transform_subobject",...output,transform};
  }
  return {type:"transform_subobject",target:sub.target,transform};
}
const names = new Set(["Move","Copy","Rotate","Rotate3D","Scale","Scale1D","Scale2D","ScaleNU","Scale3D","Mirror"]);
export const isExactInteractiveTransformV2=(name:string)=>names.has(name);
export const normalizeExactTransformPointText=(raw:string)=>raw.trim()
  .replace(/^w(?=\s*[+-]?(?:\d|\.))/i,"")
  .replace(/^r(?=\s*[+-]?(?:\d|\.))/i,"@");

export function sameExactTransformFrameV2(before:ExactMoveFrameV2, now?:ExactMoveFrameV2) {
  return now?.owner===before.owner&&now.documentId===before.documentId&&now.revision===before.revision&&
    now.viewportGeneration===before.viewportGeneration&&now.cplane===before.cplane&&now.baseCPlane===before.baseCPlane;
}
const xyz=([x,y,z]:CPlanePt):Vec3=>({x,y,z});
const AXES=["x","y","z"] as const;
// A near-axis direction still uses the general native transform, just as in the viewport preview.
const axisIndex=(direction:CPlanePt)=>direction.findIndex((v,i)=>Math.abs(v)===1&&
  direction.every((other,j)=>j===i||other===0));
const cardinal=(i:number,sign:number):CPlanePt=>[0,1,2].map(j=>i===j?sign:0) as CPlanePt;
const displacement=(from:CPlanePt,to:CPlanePt):CPlanePt=>[to[0]-from[0],to[1]-from[1],to[2]-from[2]];
type Action=NonNullable<SessionStepOutcome["transformAction"]>;

const normalizeVec=(v:CPlanePt):CPlanePt|undefined=>{
  const len=Math.hypot(v[0],v[1],v[2]);
  return Number.isFinite(len)&&len>1e-12?[v[0]/len,v[1]/len,v[2]/len]:undefined;
};
function prepare(action:Action,frame:ExactMoveFrameV2,rotateAxis?:CPlanePt):BatchTransform|string {
  const {pivot,translate,rotateDegZ,scaleAxis,scaleFactor,mirrorNormal,mirrorOrigin,scaleReferenceLengths}=action;
  if(action.kind==="move"){
    return translate?.every(Number.isFinite)&&translate.some(v=>v!==0)
      ? {kind:"move",world_displacement:xyz(translate)}:"choose a different finite destination";
  }
  if(action.kind==="mirror"&&mirrorNormal&&mirrorOrigin){
    const axis=axisIndex(mirrorNormal);
    if(axis!==-1)return {kind:"mirror",world_axis:AXES[axis]!,world_coordinate:mirrorOrigin[axis]!};
    const unit=normalizeVec(mirrorNormal);
    return unit ? {kind:"mirror_plane",world_origin:xyz(mirrorOrigin),world_normal:xyz(unit)}
      : "choose two distinct points to define the mirror plane";
  }
  if(action.kind==="rotate"&&pivot&&rotateDegZ!==undefined){
    const normal=rotateAxis??action.rotateAxis??cplaneZAxis(frame.cplane), axis=axisIndex(normal);
    const turns=Math.round(rotateDegZ/90);
    if(axis!==-1&&Number.isSafeInteger(turns)&&Math.abs(rotateDegZ-turns*90)<=1e-9)
      return {kind:"rotate",world_pivot:xyz(pivot),world_axis:xyz(cardinal(axis,Math.sign(normal[axis]!))),quarter_turns:turns%4};
    const unit=normalizeVec(normal);
    return Number.isFinite(rotateDegZ)&&unit
      ? {kind:"rotate_angle",world_pivot:xyz(pivot),world_axis:xyz(unit),radians:(rotateDegZ*Math.PI)/180}
      : "enter a finite rotation angle and nonzero axis";
  }
  if(pivot&&scaleFactor!==undefined&&["scale","scale1d","scale2d"].includes(action.kind)){
    if(!(scaleFactor>0)||!Number.isFinite(scaleFactor))return "enter a positive finite scale";
    let axes:Axes=[true,true,true];
    if(action.kind==="scale1d"||action.kind==="scale2d"){
      const direction=action.kind==="scale1d"?scaleAxis:cplaneZAxis(frame.cplane);
      const axis=direction?axisIndex(direction):-1;
      if(axis===-1){
        const unit=direction?normalizeVec(direction):undefined;
        if(!unit)return "choose a nonzero direction for scaling";
        return action.kind==="scale1d"
          ? {kind:"scale_axis",world_pivot:xyz(pivot),world_axis:xyz(unit),factor:scaleFactor}
          : {kind:"scale_plane",world_pivot:xyz(pivot),world_normal:xyz(unit),factor:scaleFactor};
      }
      axes=axes.map((_,i)=>action.kind==="scale1d"?i===axis:i!==axis) as Axes;
    }
    return scaleReferenceLengths ? {kind:"scale_reference",world_pivot:xyz(pivot),axes,
      reference_length:scaleReferenceLengths[0],target_length:scaleReferenceLengths[1]}
      : {kind:"scale",world_pivot:xyz(pivot),factors:xyz(axes.map(selected=>selected?scaleFactor:1) as CPlanePt)};
  }
  return "invalid or unsupported exact transform";
}

function namedAxis(text:string,frame:ExactMoveFrameV2):CPlanePt|undefined {
  switch(text.trim().toLowerCase()){
    case "x": case "+x": case "worldx": return [1,0,0];
    case "-x": return [-1,0,0];
    case "y": case "+y": case "worldy": return [0,1,0];
    case "-y": return [0,-1,0];
    case "z": case "+z": case "worldz": return [0,0,1];
    case "-z": return [0,0,-1];
    case "cplanex": return normalizeVec(frame.cplane.xAxis);
    case "cplaney": return normalizeVec(frame.cplane.yAxis);
    case "cplanez": return normalizeVec(cplaneZAxis(frame.cplane));
    default: return undefined;
  }
}

export function prepareExactExplicitTransformV2(name:string,raw:string,units:MeasurementUnit,frame:ExactMoveFrameV2,defaultCenter?:CPlanePt):
    string|{transform:BatchTransform;copy:boolean} {
  const required:Readonly<Record<string,readonly string[]>>={
    Move:["delta"],Copy:["delta"],Rotate:["angle","center","axis"],Rotate3D:["angle","center","axis"],Scale:["factor","center"],
    Scale1D:["factor","center","axis"],Scale2D:["factor","center"],ScaleNU:["factors","center"],Scale3D:["factors","center"],Mirror:["point","normal"],
  };
  const keys=required[name], args=explicitOptions(raw), mode=args?.get("copy")?.toLowerCase();
  const copyOption=name!=="Copy"&&name!=="Move";
  const invalid=name==="ScaleNU"||name==="Scale3D"?"invalid explicit parameters; supply Factors=x,y,z Center=x,y,z (optional Copy=Yes/No)":
    "invalid explicit parameters; enter the bare command to pick in the viewport";
  const fallbackPivot=defaultCenter??frame.cplane.origin;
  const parseLength=(text:string)=>parseModelLength(text,units);
  const parsePt=(text:string):CPlanePt|undefined=>{
    const value=triple(text,parseLength);
    return value?[value.x,value.y,value.z] as CPlanePt:undefined;
  };
  const parseDir=(text:string):CPlanePt|undefined=>{
    const named=namedAxis(text,frame);
    if(named)return named;
    const vector=triple(text,numeric);
    if(!vector)return;
    return normalizeVec([vector.x,vector.y,vector.z]);
  };
  const part={targetIds:[]};

  if(name==="Rotate"&&!args){
    const trimmed=raw.trim(), bare=numeric(trimmed);
    if(bare!==null){
      const transform=prepare({targetIds:[],kind:"rotate",pivot:fallbackPivot,rotateDegZ:bare},frame,cplaneZAxis(frame.cplane));
      return typeof transform==="string"?transform:{transform,copy:false};
    }
    const shorthand=explicitScaleRotate("Rotate",raw);
    if(shorthand?.rotateDeg){
      const hasCenter=/(?:^|\s)(?:center|centre|point|base|origin)\s*=/i.test(trimmed);
      const hasAxis=/(?:^|\s)(?:axis|direction)\s*=/i.test(trimmed);
      const norm=Math.hypot(...shorthand.rotateDeg);
      const axis:CPlanePt=hasAxis&&norm>0?shorthand.rotateDeg.map(v=>v/norm) as CPlanePt:cplaneZAxis(frame.cplane);
      const pivot:CPlanePt=hasCenter?shorthand.pivot:fallbackPivot;
      const transform=prepare({targetIds:[],kind:"rotate",pivot,rotateDegZ:shorthand.value},frame,axis);
      return typeof transform==="string"?transform:{transform,copy:!!shorthand.copy};
    }
    return invalid;
  }

  if(name==="Scale1D"){
    const tokens=raw.trim().replace(/\s*=\s*/g,"=").replace(/\s*,\s*/g,",").split(/\s+/).filter(Boolean);
    if(!tokens.length)return invalid;
    const aliases:Record<string,string>={
      direction:"axis",scale:"factor",scalefactor:"factor",
      base:"center",centre:"center",point:"center",origin:"center",
    };
    const opts=new Map<string,string>();
    const positional:string[]=[];
    for(const token of tokens){
      if(!token.includes("=")){positional.push(token);continue;}
      const [rawKey,value,extra]=token.split("=");
      const k=aliases[rawKey!.toLowerCase()]??rawKey!.toLowerCase();
      if(!["copy","axis","center","factor"].includes(k)||opts.has(k)||!value||extra!==undefined)return invalid;
      opts.set(k,value);
    }
    const copyText=opts.get("copy")??"No";
    if(!/^(yes|no)$/i.test(copyText))return invalid;
    const copy=copyText.toLowerCase()==="yes";
    opts.delete("copy");
    if(!opts.size&&positional.length===3&&positional[0]!.includes(",")){
      const p0=parsePt(positional[0]!),p1=parsePt(positional[1]!),p2=parsePt(positional[2]!);
      if(!p0||!p1||!p2)return invalid;
      const refLen=Math.hypot(p1[0]-p0[0],p1[1]-p0[1],p1[2]-p0[2]);
      const axis=normalizeVec(displacement(p0,p1));
      const d2=displacement(p0,p2);
      const targetLen=axis?d2[0]*axis[0]+d2[1]*axis[1]+d2[2]*axis[2]:0;
      if(!axis||!(refLen>1e-12)||!(targetLen>1e-12))return "choose distinct finite base, reference, and target points";
      const transform=prepare({...part,kind:"scale1d",pivot:p0,scaleFactor:targetLen/refLen,scaleAxis:axis,
        scaleReferenceLengths:[refLen,targetLen]},frame);
      return typeof transform==="string"?transform:{transform,copy};
    }
    for(const value of positional){
      let k:string;
      if(namedAxis(value,frame))k="axis";
      else if(value.includes(","))k=opts.has("center")?"axis":"center";
      else k="factor";
      if(opts.has(k))return invalid;
      opts.set(k,value);
    }
    const factorText=opts.get("factor");
    const factor=factorText!==undefined?numeric(factorText):null;
    if(factor===null||!(factor>0)||!Number.isFinite(factor))return "enter a positive finite scale factor";
    const pivot=opts.has("center")?parsePt(opts.get("center")!):fallbackPivot;
    if(!pivot)return invalid;
    const axis=opts.has("axis")?parseDir(opts.get("axis")!):normalizeVec(frame.cplane.xAxis);
    if(!axis)return "choose a nonzero direction for scaling";
    const transform=prepare({...part,kind:"scale1d",pivot,scaleFactor:factor,scaleAxis:axis},frame);
    return typeof transform==="string"?transform:{transform,copy};
  }

  if(name==="Scale"||name==="Scale2D"){
    const trimmed=raw.trim();
    const bare=numeric(trimmed);
    if(bare!==null){
      if(!(bare>0)||!Number.isFinite(bare))return "enter a positive finite scale";
      const transform=prepare({...part,kind:name==="Scale2D"?"scale2d":"scale",pivot:fallbackPivot,scaleFactor:bare},frame);
      return typeof transform==="string"?transform:{transform,copy:false};
    }
    if(args&&args.has("factor")&&[...args.keys()].every(k=>k==="factor"||k==="center"||k==="copy")&&
        (mode===undefined||mode==="yes"||mode==="no")){
      const factor=numeric(args.get("factor")!);
      if(factor===null||!(factor>0)||!Number.isFinite(factor))return "enter a positive finite scale";
      const pivot=args.has("center")?parsePt(args.get("center")!):fallbackPivot;
      if(!pivot)return invalid;
      const transform=prepare({...part,kind:name==="Scale2D"?"scale2d":"scale",pivot,scaleFactor:factor},frame);
      return typeof transform==="string"?transform:{transform,copy:mode==="yes"};
    }
  }

  if(!keys||!args||keys.some(key=>!args.has(key))||
      [...args.keys()].some(key=>!keys.includes(key)&&!(copyOption&&key==="copy"))||
      mode!==undefined&&mode!=="yes"&&mode!=="no")return invalid;
  const copy=name==="Copy"||mode==="yes";
  const readPt=(key:string,read:(text:string)=>number|null)=>{
    const value=triple(args.get(key)!,read);
    return value?[value.x,value.y,value.z] as CPlanePt:undefined;
  };
  const length=(text:string)=>parseModelLength(text,units);
  const direction=(key:string)=>{
    const vector=readPt(key,numeric);
    if(!vector)return;
    const norm=Math.hypot(...vector);
    if(norm>0&&Number.isFinite(norm))return vector.map(x=>x/norm) as CPlanePt;
  };
  let transform:BatchTransform|string;
  if(name==="Move"||name==="Copy"){
    const delta=readPt("delta",length);
    if(!delta)return invalid;
    transform=name==="Copy"?{kind:"move",world_displacement:xyz(delta)}:prepare({...part,kind:"move",translate:delta},frame);
  }else if(name==="Mirror"){
    const origin=readPt("point",length),normal=direction("normal");
    if(!origin||!normal)return invalid;
    transform=prepare({...part,kind:"mirror",mirrorOrigin:origin,mirrorNormal:normal},frame);
  }else{
    const pivot=readPt("center",length);
    if(!pivot)return invalid;
    if(name==="Rotate"||name==="Rotate3D"){
      const degrees=numeric(args.get("angle")!),axis=direction("axis");
      if(degrees===null||!axis)return invalid;
      transform=prepare({...part,kind:"rotate",pivot,rotateDegZ:degrees},frame,axis);
    }else if(name==="ScaleNU"||name==="Scale3D"){
      const factors=readPt("factors",numeric);
      if(!factors||!factors.every(n=>n>0))return "ScaleNU requires three positive finite world XYZ factors";
      transform={kind:"scale",world_pivot:xyz(pivot),factors:xyz(factors)};
    }else{
      const factor=numeric(args.get("factor")!);
      if(factor===null)return invalid;
      transform=prepare({...part,kind:name==="Scale2D"?"scale2d":"scale",
        pivot,scaleFactor:factor},frame);
    }
  }
  return typeof transform==="string"?transform:{transform,copy};
}

export function exactBatchTransformCommandV2(selection:ExactBatchSelectionV2,view:KernelReadProjectionV2,
    transform:BatchTransform,copy:boolean):ExactTransformCommandV2|undefined{
  const targets=selection.targets;
  if(!copy)return {type:"transform_batch",targets,transform};
  const destinations=mintExactCopyDestinationsV2(selection,view);
  if(destinations.length===targets.length)return {type:"copy_batch",transform,
    copies:targets.map((source,i)=>({source,destination:destinations[i]!}))};
}

export function createExactTransformGestureV2(ports:()=>ExactAlignAppPortsV2){
  type Current=NonNullable<ReturnType<ExactMoveToolPortsV2["read"]>>;
  let active:{current:Current;targets?:ExactBatchSelectionV2;subobject?:ExactSubobjectSelectionV2;session:InteractiveSessionState;pending:boolean}|undefined;
  let previewing:typeof active;
  const preview=createSplitResultPreviewV2({observeFrame:true,
    peek:(...args)=>ports().alignPreview?.peek(...args)??Promise.resolve(undefined),
    paint:ghost=>ports().alignPreview?.paint(ghost)});
  const clear=()=>{
    const state=active;
    if(previewing){previewing=undefined;preview.clear();}
    active=undefined;
    if(state&&ports().readSession()===state.session)ports().setSession(null);
  };
  function valid(state:NonNullable<typeof active>) {
    const now=ports().read(),before=state.current;
    return sameExactTransformFrameV2(before.frame,now?.frame)&&now?.binding.view===before.binding.view&&
      now.selection===before.selection&&now.units===before.units&&ports().readSession()===state.session&&
      (!state.subobject||!!resolveExactSubobjectSelectionV2(now.selection,now.binding));
  }
  async function submit(state:NonNullable<typeof active>,run:()=>ReturnType<ExactMoveToolPortsV2["execute"]>){
    if(state.pending||!valid(state))return;
    state.pending=true;
    const host=ports(),name=state.session.commandName;
    try{
      const result=await run();
      if(active!==state)return;
      if(result.kind==="rejected"&&valid(state)){
        state.pending=false;
        host.report("error",result.code==="copyDestinationBudget"
          ? name+": copy destination budget exceeded. No geometry changed."
          : name+": native kernel refused this exact edit ("+(result.message??result.code)+"). No geometry changed.");
        return;
      }
      clear();
      if(result.kind==="published")host.report("result","Exact "+name+" complete.");
      else if(result.kind==="quarantined")host.report("error",name+": kernel result could not be confirmed.");
      else host.report("info",name+": no confirmed change.");
    }catch{
      if(active===state){clear();host.report("error",name+": kernel result could not be confirmed.");}
    }
  }

  function commit(state:NonNullable<typeof active>,transform:BatchTransform,copy:boolean){
    const {documentId,revision}=state.current.frame;
    return submit(state,()=>{
      if(state.subobject){
        const lease={documentId,revision}, command=exactSubobjectTransformCommandV2(state.subobject,transform,copy);
        if(!command)return Promise.resolve({kind:"rejected",code:"multiSubobjectCopyUnsupported",message:"Copying multiple sub-objects requires a native multi-output extraction; no geometry changed."});
        if(!ports().alignPreview)return ports().execute(lease,command);
        const current=()=>active===state&&valid(state);
        previewing=state;
        preview.confirm(lease,command,[],current);
        return (async()=>{
          await preview.settled();
          const frame=preview.frame();
          if(current()&&frame?.status==="pending")await frame.done;
          if(!current()||frame?.status==="retired")return {kind:"rejected" as const,code:"stalePreview"};
          previewing=undefined;
          try{return await ports().execute(lease,command);}
          finally{preview.clear();}
        })();
      }
      const command=state.targets&&exactBatchTransformCommandV2(state.targets,state.current.binding.view,transform,copy);
      return command?ports().execute({documentId,revision},command):Promise.resolve({kind:"rejected",code:"copyDestinationBudget"});
    });
  }

  function legacyMultiCopy(state:NonNullable<typeof active>){
    // The original atomic native loose-body endpoint supports independent
    // vectors. The new CopyBatch only accepts one transform for all outputs.
    return state.targets&&state.targets.targets.length===1&&state.targets.bodies.length===1&&
      !state.current.binding.view.documentGraph&&ports().executeCopies;
  }
  function publish(outcome:SessionStepOutcome){
    const state=active;
    if(!state||state.pending||!valid(state))return;
    const name=state.session.commandName;
    const host=ports(),action=outcome.transformAction;
    if(action?.kind==="copy"){
      const next=outcome.session;
      // Accepted placements consume native output IDs, not preview vertices.
      // A single CopyBatch remains available even when no array fan-out fits.
      const cap=state.targets?Math.max(1,Math.floor(MAX_ROOT_BATCH_TARGETS_V2/state.targets.targets.length)):1;
      if(!next||!action.translate?.every(Number.isFinite)){
        host.report("info","Copy: choose a finite destination.");return;
      }
      const target=next.pickedPoints[next.pickedPoints.length-1]!;
      if(state.session.pickedPoints.slice(1).some(p=>p.every((v,i)=>v===target[i]))){
        host.report("info","Copy: that position is already staged.");return;
      }
      if(next.pickedPoints.length>2&&!state.targets){
        host.report("info","Copy: choose whole objects for multiple stations; Enter confirms this sub-object copy.");return;
      }
      if(next.pickedPoints.length>cap+1){
        host.report("info","Copy: native output capacity reached. Enter to confirm the staged positions.");return;
      }
      state.session=next;
      host.setSession(next);
      host.report("info",`Copy: ${next.pickedPoints.length-1} positions staged. Enter to apply one edit.`);
      return;
    }
    if(!action){
      if(outcome.session){
        state.session=outcome.session;
        host.setSession(state.session);
      }else clear();
      if(outcome.logMessage)host.report("info",outcome.logMessage);
      return;
    }
    const op=prepare(action,state.current.frame);
    if(typeof op==="string"){
      host.report("info",name+": "+op+". No geometry changed.");return;
    }
    return commit(state,op,!!action.copy);
  }
  return {
    start(name:string,ghost:TriMeshData,current:Current,targets:ExactBatchSelectionV2|undefined,options:InteractiveSessionState["options"],subobject?:ExactSubobjectSelectionV2){
      const frame=current.frame;
      const ids=targets?targets.targets.map(t=>t.id):subobject?.components?subobject.components.map(c=>c.pick.id):subobject?[subobject.pick.id]:[];
      const session={
        ...startInteractiveSession(name,options,ids),exactGhostMesh:ghost,
        ...(name==="Copy"&&targets?{exactCopySnapSource:{view:current.binding.view,selection:targets}}:{}),
        ...(name==="Scale"&&viewportInteractionProfile()==="sketchup"?{scaleLengthMode:"factor" as const}:{}),
        canFinishWithEnter:/^(Move|Scale|Scale1D|Scale2D)$/.test(name),
        viewportPointFrame:Object.freeze({
          plane:frame.cplane,
          preset:"perspective" as const,
          anyPane:true as const,
          ...(frame.baseCPlane?{basePlane:frame.baseCPlane}:{}),
        }),
      };
      active={current,targets,subobject,session,pending:false};
      ports().setSession(session);
      ports().report("info",session.prompt);
    },
    owns:()=>!!active,
    cancel(){if(!active?.pending||previewing===active)clear();},
    reconcile(){if(active&&(!active.pending||previewing===active)&&!valid(active))clear();},
    point(point:CPlanePt,source?:InteractiveViewportPointSource){
      const state=active;
      if(!state||state.pending||!valid(state)||!point.every(Number.isFinite)||
        source?.session!==state.session||source.frame!==state.session.viewportPointFrame||
        source.generation!==state.current.frame.viewportGeneration)return;
      return publish(applyInteractivePoint(state.session,point,"Default",[],state.current.units));
    },
    text(raw:string,cursor:CPlanePt){
      const state=active;
      if(!state||state.pending||!valid(state)||!cursor.every(Number.isFinite))return;
      const moveCopy=/^(yes|true|1|on)$/i.test((state.session.options.Copy??"").trim());
      if(state.session.commandName==="Move"&&hasMmSuffix(raw)&&state.targets&&!moveCopy){
        const body=state.targets.bodies[0]?.bodyId;
        const graph=state.current.binding.view.documentGraph;
        const engineeringDirection=state.targets.targets.length!==1||state.targets.targets[0]?.id!==body||
          (graph?.status==="ready"&&graph.objects.some(o=>o.entityId===body));
        const parsed=moveMmGesture(raw,state.session.pickedPoints[0],cursor,state.current.units,engineeringDirection);
        if(typeof parsed==="string"){ports().report("info","Move: "+parsed+".");return;}
        if("base" in parsed)return publish(applyInteractivePoint(state.session,parsed.base,"Default",[],state.current.units));
        const cmd=exactMmMoveCommand(parsed.delta,state.targets,state.current.binding.view);
        if(typeof cmd==="string"){ports().report("info","Move: "+cmd+". No geometry changed.");return;}
        const {documentId,revision}=state.current.frame;
        return submit(state,()=>ports().execute({documentId,revision},cmd));
      }
      if(state.session.commandName==="Copy"&&state.session.pickedPoints.length>1&&/^(?:u|undo)$/i.test(raw.trim())){
        // Unlike ordinary Copy, these destinations are only a preview until Enter.
        const pickedPoints=state.session.pickedPoints.slice(0,-1);
        return publish({status:"continue",session:{...state.session,pickedPoints,canFinishWithEnter:pickedPoints.length>1},
          logMessage:"Copy: last staged position removed."});
      }
      if(!raw.trim()&&state.session.commandName==="Copy"){
        const [base,...targets]=state.session.pickedPoints, host=ports();
        if(!base||!targets.length){host.report("info",state.session.prompt);return;}
        const deltas=targets.map(p=>displacement(base,p));
        if(deltas.length===1)return commit(state,{kind:"move",world_displacement:xyz(deltas[0]!)},true);
        const run=legacyMultiCopy(state);
        const {revision,documentId}=state.current.frame;
        if(run&&state.targets&&deltas.length<=512)return submit(state,()=>run({revision,documentId},state.targets!.bodies[0]!.bodyId,deltas));
        const selected=state.targets;
        if(!selected)return;
        const outputs=mintExactCopyDestinationsV2(selected,state.current.binding.view,deltas.length);
        if(outputs.length!==deltas.length*selected.targets.length){host.report("info","Copy: destination capacity exceeded; stage fewer stations.");return;}
        return submit(state,()=>host.execute({revision,documentId},{type:"array_batch",targets:selected.targets,
          pattern:{kind:"translations",world_displacements:deltas.map(xyz)},outputs}));
      }
      if(!raw.trim()&&!state.session.pickedPoints.length&&state.session.canFinishWithEnter){
        const center=transformGhostCenter(state.session.exactGhostMesh);
        if(center)return publish(applyInteractivePoint(state.session,center,"Default",[],state.current.units));
      }
      if(!raw.trim()){ports().report("info",state.session.prompt);return;}
      return publish(applyInteractiveTextInput(state.session,normalizeExactTransformPointText(raw),cursor,"Default",[],state.current.units));
    },
  };
}
