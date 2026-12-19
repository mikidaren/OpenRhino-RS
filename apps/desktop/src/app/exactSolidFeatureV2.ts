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
export type ExactSolidFeatureCommandV2=
  | {type:"fillet_edge";target:EdgeTarget;radius:number;new_face:string}
  | {type:"chamfer_edge";target:EdgeTarget;distance:number;new_face:string}
  | {type:"shell_solid";body:string;inward_thickness:number;
      boundary:{kind:"sealed";void_shell:string}|{kind:"open";opening_faces:string[]}}
  | {type:"offset_solid";body:string;signed_distance:number};
type Rejection="staleSelection"|"invalidTargets"|"invalidParameters"|"invalidOutputId";
type Resolution={kind:"unhandled"}|{kind:"rejected";reason:Rejection}|
  {kind:"ready";documentId:string;expectedRevision:number;command:ExactSolidFeatureCommandV2};
const names=new Set(["FilletEdge","ChamferEdge","Shell","OffsetSolid"]);
export const isExactSolidFeatureV2=(name:string)=>names.has(name);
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
  if(!first||(!shell&&targets.length!==1)||!id(first.bodyId)||
    targets.some(target=>target.bodyId!==first.bodyId))return reject("invalidTargets");
  const body=first.bodyId,stored=entities.get(body);
  if(stored?.kind!=="body")return reject("invalidTargets");
  const ready=(command:ExactSolidFeatureCommandV2):Resolution=>({kind:"ready",documentId,expectedRevision:revision,command});
  const fresh=()=>{try {
    const next=mintId();
    return id(next)&&!entities.has(next)&&!stored.faceIds.has(next)&&!stored.edgeIds.has(next)?next:undefined;
  }catch{return undefined;}};
  const key=shell?"thickness":name==="FilletEdge"?"radius":"distance";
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
  if(first.kind!=="edge"||!id(first.edgeId)||!stored.edgeIds.has(first.edgeId))return reject("invalidTargets");
  const new_face=fresh();
  if(!new_face)return reject("invalidOutputId");
  const target={body,edge:first.edgeId};
  return name==="FilletEdge"?ready({type:"fillet_edge",target,radius:args.distance,new_face}):
    ready({type:"chamfer_edge",target,distance:args.distance,new_face});
}

