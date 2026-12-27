import {parseModelLength,type MeasurementUnit} from "../core/measurement";
import type {ExactSolidFeatureAuthorityV2,ExactSolidFeatureSelectionV2} from "./exactSolidFeatureV2";

export type ExactSolidBatchFeatureNameV2="Shell"|"OffsetSolid"|"Cap";
export type ShellBoundaryV2={kind:"sealed";void_shell:string}|{kind:"open";opening_faces:readonly string[]};
export type ExactSolidBatchFeatureCommandV2=
  | {type:"shell_solids";members:readonly {body:string;inward_thickness:number;boundary:ShellBoundaryV2}[]}
  | {type:"offset_solids";members:readonly {body:string;signed_distance:number}[]}
  | {type:"cap_solids";members:readonly {body:string;face_prefix:string}[]};
export type SolidBatchInputV2={value?:number;boundary?:"open"|"closed"};
export const isExactSolidBatchFeatureV2=(name:string):name is ExactSolidBatchFeatureNameV2=>name==="Shell"||name==="OffsetSolid"||name==="Cap";
export const isSolidBatchCommandV2=(c:{type:string}):c is ExactSolidBatchFeatureCommandV2=>c.type==="shell_solids"||c.type==="offset_solids"||c.type==="cap_solids";
const id=(s:string)=>typeof s==="string"&&s.length>0&&s.trim()===s&&!/[\x00-\x1f\x7f-\x9f]/.test(s)&&new TextEncoder().encode(s).length<=128;

/** Bare lengths use the document units. Named engineering dimensions and an
 * optional explicit boundary remain compatible with the prior UI. */
export function readExactSolidBatchInputV2(name:ExactSolidBatchFeatureNameV2,raw:string,units:MeasurementUnit):SolidBatchInputV2|null|undefined{
  if(name==="Cap")return raw.trim()?undefined:{};
  let text=raw.trim();if(!text)return undefined;
  const shell=name==="Shell",key=shell?"thickness":"distance",result:SolidBatchInputV2={};
  if(shell){
    const boundary= /(?:^|\s)_?boundary\s*(?:=\s*|\s+)(open|closed)(?=\s|$)/i.exec(text);
    if(boundary){result.boundary=boundary[1]!.toLowerCase() as "open"|"closed";text=(text.slice(0,boundary.index)+text.slice(boundary.index+boundary[0].length)).trim();}
    if(!text&&result.boundary)return result;
  }
  const named=/^_?(thickness|distance)\s*(?:=\s*|\s+)(.*)$/i.exec(text);
  if(named&&named[1]!.toLowerCase()!==key)return null;
  if(!named&&!/^[+\-.\d]/.test(text)&&!/^_?(thickness|distance|boundary)\s*=?$/i.test(text))return result.boundary?null:undefined;
  const value=parseModelLength(named?.[2]??text,units);
  if(value===null||!Number.isFinite(value)||value===0||shell&&value<0)return null;
  return {...result,value};
}

/** Only authentic authored target identities and requested lengths cross this
 * boundary. The native solid operator alone discovers planar cap loops,
 * offset supports, shell closure and geometric legality. */
export function prepareExactSolidBatchFeatureV2(
  name:ExactSolidBatchFeatureNameV2,input:SolidBatchInputV2,selection:ExactSolidFeatureSelectionV2,
  authority:ExactSolidFeatureAuthorityV2,mintId:()=>string
):ExactSolidBatchFeatureCommandV2|undefined{
  if(!isExactSolidBatchFeatureV2(name)||!selection||!authority||selection.documentId!==authority.documentId||
    selection.revision!==authority.revision||!id(authority.documentId)||!Number.isSafeInteger(authority.revision)||authority.revision<0)return;
  if(name!=="Cap"&&(!Number.isFinite(input.value)||!input.value||name==="Shell"&&input.value<0))return;
  const groups=new Map<string,{root:boolean;faces:string[]}>();
  for(const target of selection.targets){
    const {bodyId}=target,stored=authority.entities.get(bodyId);
    if(!id(bodyId)||stored?.kind!=="body")return;
    const row=groups.get(bodyId)??{root:false,faces:[]};groups.set(bodyId,row);
    if(target.kind==="body")row.root=true;
    else if(target.kind==="face"&&id(target.faceId)&&stored.faceIds.has(target.faceId)&&(name==="Shell"||name==="Cap")){
      if(!row.faces.includes(target.faceId))row.faces.push(target.faceId);
    }else if(target.kind==="edge"&&name==="Cap"&&id(target.edgeId)&&stored.edgeIds.has(target.edgeId))row.root=true;
    else return;
  }
  if(!groups.size)return;
  const used=new Set<string>();
  const mint=()=>{try{
    const value=mintId();
    if(!id(value)||used.has(value)||authority.entities.has(value)||[...authority.entities.values()].some(x=>x.kind==="body"&&(x.faceIds.has(value)||x.edgeIds.has(value))))return;
    used.add(value);return value;
  }catch{return;}};
  if(name==="OffsetSolid")return {type:"offset_solids",members:[...groups.keys()].map(body=>({body,signed_distance:input.value!}))};
  if(name==="Cap"){
    const members:{body:string;face_prefix:string}[]=[];
    for(const body of groups.keys()){const face_prefix=mint();if(!face_prefix)return;members.push({body,face_prefix});}
    return {type:"cap_solids",members};
  }
  const members:{body:string;inward_thickness:number;boundary:ShellBoundaryV2}[]=[];
  for(const [body,group] of groups){
    const open=input.boundary==="open"||input.boundary===undefined&&group.faces.length>0;
    if(open&&!group.faces.length||!open&&!group.root)return;
    const boundary:ShellBoundaryV2|undefined=open?{kind:"open",opening_faces:group.faces}:(()=>{const void_shell=mint();return void_shell?{kind:"sealed",void_shell}:undefined;})();
    if(!boundary)return;
    members.push({body,inward_thickness:input.value!,boundary});
  }
  return {type:"shell_solids",members};
}
