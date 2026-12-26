import {parseModelLength,type MeasurementUnit} from "../core/measurement";

export type ExactSolidFeatureTargetV2=Readonly<
  {kind:"body";bodyId:string}|{kind:"face";bodyId:string;faceId:string}|{kind:"edge";bodyId:string;edgeId:string}
>;
export type ExactSolidFeatureSelectionV2=Readonly<{documentId:string;revision:number;targets:readonly ExactSolidFeatureTargetV2[]}>;
type BodyAuthority=Readonly<{kind:"body";faceIds:ReadonlySet<string>;edgeIds:ReadonlySet<string>}>;
export type ExactSolidFeatureAuthorityV2=Readonly<{
  documentId:string;revision:number;entities:ReadonlyMap<string,BodyAuthority|Readonly<{kind:"curve"}>>;
}>;
type EdgeTarget={body:string;edge:string};
type FilletMember={target:EdgeTarget;radius:number;new_face:string};
type ChamferMember={target:EdgeTarget;distance:number;new_face:string};
export type ExactEdgeFeatureNameV2="FilletEdge"|"ChamferEdge";
export type ExactEdgeFeatureBatchV2=
  | {type:"fillet_edges";members:readonly FilletMember[]}
  | {type:"chamfer_edges";members:readonly ChamferMember[]};
export const isExactEdgeFeatureV2=(name:string):name is ExactEdgeFeatureNameV2=>name==="FilletEdge"||name==="ChamferEdge";
/** Recognize plain model-unit length or Rhino's named Radius/Distance option.
 * undefined means unrelated command text; null means malformed feature value. */
export function readExactEdgeFeatureLengthV2(name:ExactEdgeFeatureNameV2,raw:string,unit:MeasurementUnit):number|null|undefined {
  const text=raw.trim(),key=name==="FilletEdge"?"radius":"distance";
  const named=/^_?(radius|distance)\s*(?:=\s*|\s+)(.*)$/i.exec(text);
  if(named&&named[1]!.toLowerCase()!==key)return null;
  if(!named&&!/^[+\-.\d]/.test(text)&&!/^_?(radius|distance)\s*=?$/i.test(text))return undefined;
  const result=parseModelLength(named?.[2]??text,unit);
  return result!==null&&result>0?result:null;
}
export function exactEdgeBatchV2(command:ExactSolidFeatureCommandV2):ExactEdgeFeatureBatchV2|undefined {
  if(command.type==="fillet_edges"||command.type==="chamfer_edges")return command;
  if(command.type==="fillet_edge"){const {target,radius,new_face}=command;return {type:"fillet_edges",members:[{target,radius,new_face}]};}
  if(command.type==="chamfer_edge"){const {target,distance,new_face}=command;return {type:"chamfer_edges",members:[{target,distance,new_face}]};}
}

export type ExactSolidFeatureCommandV2=
  | ExactEdgeFeatureBatchV2
  | ({type:"fillet_edge"}&FilletMember)
  | ({type:"chamfer_edge"}&ChamferMember)
  | {type:"shell_solid";body:string;inward_thickness:number;
      boundary:{kind:"sealed";void_shell:string}|{kind:"open";opening_faces:string[]}}
  | {type:"offset_solid";body:string;signed_distance:number};
type Rejection="staleSelection"|"invalidTargets"|"invalidParameters"|"invalidOutputId";
type Resolution={kind:"unhandled"}|{kind:"rejected";reason:Rejection}|
  {kind:"ready";documentId:string;expectedRevision:number;command:ExactSolidFeatureCommandV2};
const names=new Set(["FilletEdge","ChamferEdge","Shell","OffsetSolid"]);
export const isExactSolidFeatureV2=(name:string)=>names.has(name);
export const needsExactSolidFeatureArgsV2=(name:string)=>names.has(name)&&!isExactEdgeFeatureV2(name);
const encoder=new TextEncoder();
const id=(x:string)=>typeof x==="string"&&x.length>0&&x.trim()===x&&
  !/[\x00-\x1f\x7f-\x9f]/.test(x)&&encoder.encode(x).length<=128;
const reject=(reason:Rejection):Resolution=>({kind:"rejected",reason});
const units:readonly MeasurementUnit[]=["m","mm","cm","ft","in"];

function argumentsFor(raw:string,lengthKey:string,unit:MeasurementUnit,allowBoundary:boolean){
  if(raw.length>512||!units.includes(unit))return;
  const fields=new Map<string,string>(),s=raw.trim();
  const matcher=/\s*([a-z]+)\s*=\s*(\S+?)(?:\s+(mm|cm|m|ft|in)(?=\s|$))?(?=\s|$)/igy;
  while(matcher.lastIndex<s.length){
    const m=matcher.exec(s);
    if(!m)return;
    const k=m[1]!.toLowerCase();
    if(fields.has(k)||k!==lengthKey&&(!allowBoundary||k!=="boundary"))return;
    fields.set(k,m[2]!+(m[3]??""));
  }
  const input=fields.get(lengthKey);
  if(input===undefined)return;
  const distance=parseModelLength(input,unit);
  const boundary=fields.get("boundary")?.toLowerCase();
  if(distance===null||!Number.isFinite(distance)||distance===0||
    (boundary!==undefined&&boundary!=="closed"&&boundary!=="open"))return;
  return {distance,boundary};
}

/** Prepare one exact edit from a live selection already authenticated by the
 * viewport. Explicit IDs in command text never form an authority. Before
 * preview/commit, the caller must re-check the same current lease, gesture
 * and selection; Escape must cancel/invalidate any outstanding preview. */
export function prepareExactSolidFeatureV2(
  name:string,raw:string,units:MeasurementUnit,selection:ExactSolidFeatureSelectionV2|undefined,
  authority:ExactSolidFeatureAuthorityV2|undefined,mintId:()=>string,
):Resolution {
  if(!isExactSolidFeatureV2(name))return {kind:"unhandled"};
  if(!authority||!selection||!id(authority.documentId)||
    !Number.isSafeInteger(authority.revision)||authority.revision<0||
    authority.documentId!==selection.documentId||authority.revision!==selection.revision)return reject("staleSelection");
  const {documentId,revision,entities}=authority,{targets}=selection;
  const first=targets[0],shell=name==="Shell";
  const ready=(command:ExactSolidFeatureCommandV2):Resolution=>({kind:"ready",documentId,expectedRevision:revision,command});
  if(isExactEdgeFeatureV2(name)){
    const distance=readExactEdgeFeatureLengthV2(name,raw,units);
    if(distance==null)return reject("invalidParameters");
    if(!targets.length)return reject("invalidTargets");
    const seen=new Set<string>(),freshIds=new Set<string>(),members:{target:EdgeTarget;new_face:string}[]=[];
    for(const t of targets){
      if(t.kind!=="edge"||!id(t.bodyId)||!id(t.edgeId))return reject("invalidTargets");
      const stored=entities.get(t.bodyId),key=JSON.stringify([t.bodyId,t.edgeId]);
      if(stored?.kind!=="body"||!stored.edgeIds.has(t.edgeId)||seen.has(key))return reject("invalidTargets");
      seen.add(key);
      let next:string;try{next=mintId();}catch{return reject("invalidOutputId");}
      if(!id(next)||entities.has(next)||stored.faceIds.has(next)||stored.edgeIds.has(next)||freshIds.has(next))return reject("invalidOutputId");
      freshIds.add(next);members.push({target:{body:t.bodyId,edge:t.edgeId},new_face:next});
    }
    if(name==="FilletEdge"){
      const rounded=members.map(m=>({...m,radius:distance}));
      return ready(rounded.length===1?{type:"fillet_edge",...rounded[0]}:{type:"fillet_edges",members:rounded});
    }
    const beveled=members.map(m=>({...m,distance}));
    return ready(beveled.length===1?{type:"chamfer_edge",...beveled[0]}:{type:"chamfer_edges",members:beveled});
  }
  if(!first||(!shell&&targets.length!==1)||!id(first.bodyId)||
    targets.some(target=>target.bodyId!==first.bodyId))return reject("invalidTargets");
  const body=first.bodyId,stored=entities.get(body);
  if(stored?.kind!=="body")return reject("invalidTargets");
  const fresh=()=>{try {
    const next=mintId();
    return id(next)&&!entities.has(next)&&!stored.faceIds.has(next)&&!stored.edgeIds.has(next)?next:undefined;
  }catch{return undefined;}};
  const key=shell?"thickness":"distance";
  const args=argumentsFor(raw,key,units,shell);
  if(!args||name!=="OffsetSolid"&&args.distance<=0)return reject("invalidParameters");
  if(name==="OffsetSolid")return first.kind==="body"?
    ready({type:"offset_solid",body,signed_distance:args.distance}):reject("invalidTargets");
  if(shell){
    const boundary=args.boundary??(first.kind==="body"?"closed":"open");
    if(boundary==="closed"){
      if(first.kind!=="body"||targets.length!==1)return reject("invalidTargets");
      const void_shell=fresh();
      return void_shell?ready({type:"shell_solid",body,inward_thickness:args.distance,boundary:{kind:"sealed",void_shell}}):reject("invalidOutputId");
    }
    const faces:string[]=[];
    for(const target of targets){
      if(target.kind!=="face"||!id(target.faceId)||!stored.faceIds.has(target.faceId))return reject("invalidTargets");
      faces.push(target.faceId);
    }
    if(new Set(faces).size!==faces.length)return reject("invalidTargets");
    return ready({type:"shell_solid",body,inward_thickness:args.distance,boundary:{kind:"open",opening_faces:faces}});
  }
  return reject("invalidTargets");
}
