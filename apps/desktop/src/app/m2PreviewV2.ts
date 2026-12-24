import type {M2Command} from "./m2ToolPortsV2";
type Kind="point"|"body"|"curve";
const record=(v:unknown):v is Record<string,unknown>=>!!v&&typeof v==="object"&&!Array.isArray(v);
const id=(x:unknown):x is string=>typeof x==="string"&&!!x.trim();
const ids=(x:unknown):x is string[]=>Array.isArray(x)&&x.length<=256&&x.every(id)&&new Set(x).size===x.length;
const matches=(a:string[],b:string[])=>a.length===b.length&&a.every(v=>b.includes(v));
type Plan={kind:Kind|((id:string)=>Kind|undefined);owner:string;outputs(up:string[],removed:string[]):boolean};
/** Only outputs promised by these operation contracts may be rendered. No
 * result count, U/V location, B-Rep, or point is inferred from display geometry. */
export function m2PreviewPlan(c:M2Command,splitKinds?:readonly ("body"|"curve")[]):Plan|undefined {
  if((c.type==="edge_srf"||c.type==="sphere"||c.type==="cylinder"||c.type==="cone"||c.type==="planar_srf"||c.type==="extrude_profile"||c.type==="loft_sections"||c.type==="box")&&id(c.id)){
    const entity=c.id;return {kind:"body",owner:entity,outputs:(up,rm)=>!rm.length&&matches(up,[entity])};
  }
  if(c.type==="merge_all_coplanar_faces"&&ids(c.targets)&&c.targets.length){
    const sources=c.targets;return {kind:"body",owner:sources[0],outputs:(up,rm)=>!rm.length&&up.every(s=>sources.includes(s))};
  }
  const edit=c.type==="divide_curve"?c:c.type==="replace_exact"&&record(c.edit)?c.edit:undefined;
  if(!edit||!id(edit.output_prefix))return;
  const prefix=edit.output_prefix,divide=c.type==="divide_curve";
  if(!divide&&edit.operation==="split_batch"&&ids(edit.targets)&&edit.targets.length&&splitKinds?.length===edit.targets.length){
    const targets=edit.targets,kinds=[...splitKinds];
    const read=(v:string)=>{if(!v.startsWith(prefix+":"))return;const m=/^(0|[1-9]\d*):(0|[1-9]\d*)$/.exec(v.slice(prefix.length+1));return m?[Number(m[1]),Number(m[2])]:undefined;};
    return {owner:prefix,kind:v=>{const r=read(v);return r&&kinds[r[0]];},outputs:(up,rm)=>{
      if(!matches(rm,targets))return false;const counts=targets.map(()=>0);
      for(const v of up){const r=read(v);if(!r||r[0]>=counts.length)return false;counts[r[0]]++;}
      return counts.every((n,i)=>n>=2&&(kinds[i]!=="body"||n===2)&&Array.from({length:n},(_,j)=>up.includes(prefix+":"+i+":"+j)).every(Boolean));
    }};
  }
  if(!divide&&edit.operation==="wire_cut"&&ids(edit.targets)&&edit.targets.length){
    const targets=edit.targets,expected=targets.flatMap((_,i)=>edit.keep_all===false?[prefix+":"+i+":0"]:[prefix+":"+i+":0",prefix+":"+i+":1"]);
    return {kind:"body",owner:prefix,outputs:(up,rm)=>matches(rm,targets)&&matches(up,expected)};
  }
  if(!divide&&edit.operation!=="close_curve"&&edit.operation!=="fillet_corners")return;
  if(!ids(edit.sources)||!edit.sources.length)return;
  const sources=edit.sources;
  return {kind:divide?"point":"curve",owner:prefix,outputs:(up,rm)=>
    (divide?!rm.length:matches(rm,sources)&&up.length===sources.length)&&
    up.every((_,i)=>up.includes(prefix+":"+(i+1)))};
}
export function m2PreviewIds(plan:Plan,change:{upserted?:unknown;removed?:unknown}|undefined){
  const up=change?.upserted,rm=change?.removed;
  return ids(up)&&up.length&&ids(rm)&&plan.outputs(up,rm)?up:undefined;
}
export function m2PreviewRows(plan:Plan,expected:string[],rows:unknown):boolean {
  if(!Array.isArray(rows)||rows.length!==expected.length)return false;
  const seen=new Set();
  return rows.every(r=>record(r)&&id(r.entityId)&&expected.includes(r.entityId)&&!seen.has(r.entityId)&&
    !!seen.add(r.entityId)&&record(r.display)&&r.display.kind===(typeof plan.kind==="function"?plan.kind(r.entityId):plan.kind)&&r.display.status==="ready");
}
