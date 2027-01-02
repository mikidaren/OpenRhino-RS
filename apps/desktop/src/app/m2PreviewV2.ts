import {isProjectedCurveV2,preparedProjectionBatchV2} from "../api/kernelProjectPullV2";
import type {M2Command} from "./m2ToolPortsV2";
type Kind="point"|"body"|"curve";
const record=(v:unknown):v is Record<string,unknown>=>!!v&&typeof v==="object"&&!Array.isArray(v);
const id=(x:unknown):x is string=>typeof x==="string"&&!!x.trim();
// Native preview_entities transport accepts at most 256 displayed outputs.
// This is a review-frame constraint, never a root edit eligibility limit.
const MAX_M2_PREVIEW_IDS=256;
const MAX_NATIVE_EDIT_IDS=32_768;
const ids=(x:unknown,limit=MAX_M2_PREVIEW_IDS):x is string[]=>Array.isArray(x)&&x.length<=limit&&x.every(id)&&new Set(x).size===x.length;
const matches=(a:string[],b:string[])=>a.length===b.length&&a.every(v=>b.includes(v));
type Plan={kind:Kind|"native_entity"|((id:string)=>Kind|undefined);owner:string;outputs(up:string[],removed:string[]):boolean;setPt?:true;removalRead?:true;removedProbe?:string};
/** Only outputs promised by these operation contracts may be rendered. No
 * result count, U/V location, B-Rep, or point is inferred from display geometry. */
export function m2PreviewPlan(c:M2Command,sourceKinds?:readonly ("body"|"curve")[]):Plan|undefined {
  const projected=preparedProjectionBatchV2(c);
  if(projected){
    const outputs=projected.objects.map(o=>o.geometry.id);
    return {kind:"curve",owner:outputs[0],outputs:(up,rm)=>!rm.length&&matches(up,outputs)};
  }
  if(isProjectedCurveV2(c)){
    const target=c.id;return {kind:"curve",owner:target,outputs:(up,rm)=>!rm.length&&matches(up,[target])};
  }
  if((c.type==="edge_srf"||c.type==="sphere"||c.type==="cylinder"||c.type==="cone"||c.type==="planar_srf"||c.type==="extrude_profile"||c.type==="loft_sections"||c.type==="box"||c.type==="box_mm")&&id(c.id)){
    const entity=c.id;return {kind:"body",owner:entity,outputs:(up,rm)=>!rm.length&&matches(up,[entity])};
  }
  if(c.type==="control_edit"&&Array.isArray(c.edits)&&c.edits.length){
    const targets=new Map<string,Kind>();
    for(const row of c.edits){
      if(!record(row)||!record(row.target)||!id(row.target.entity)||
        (row.target.face!==undefined&&!id(row.target.face)))return;
      const kind=typeof row.target.face==="string"?"body":record(row.action)&&row.action.operation==="set_coordinates"&&
        Array.isArray(row.action.indices)&&!row.action.indices.length?"point":"curve";
      if(targets.has(row.target.entity)&&targets.get(row.target.entity)!==kind)return;
      targets.set(row.target.entity,kind);
    }
    const setPt=c.edits.every(row=>record(row.action)&&row.action.operation==="set_coordinates");
    return {kind:entity=>targets.get(entity),owner:targets.keys().next().value!,...(setPt?{setPt:true as const}:{}),
      outputs:(up,rm)=>!rm.length&&up.length>0&&up.every(entity=>targets.has(entity))};
  }
  if((c.type==="extract_subobject"||c.type==="copy_transform_subobject")&&record(c.source)&&id(c.output_id)){
    const kind=c.source.kind==="face"?"body":c.source.kind==="edge"?"curve":c.source.kind==="vertex"?"point":undefined;
    if(!kind)return;
    const owner=c.output_id;
    return {kind,owner,outputs:(up,rm)=>!rm.length&&matches(up,[owner])};
  }
  if(c.type==="transform_subobject"&&record(c.target)&&id(c.target.body)){
    const owner=c.target.body;
    return {kind:"body",owner,outputs:(up,rm)=>!rm.length&&matches(up,[owner])};
  }
  if(c.type==="transform_subobjects"&&record(c.transform)&&Array.isArray(c.targets)&&
    c.targets.length>0&&c.targets.length<=256&&c.targets.every(t=>record(t)&&id(t.body)&&
      ((t.kind==="vertex"&&id(t.vertex))||(t.kind==="edge"&&id(t.edge))||(t.kind==="face"&&id(t.face))))){
    const keys=c.targets.map(t=>JSON.stringify([t.body,t.kind,t[t.kind as "face"|"edge"|"vertex"]]));
    if(new Set(keys).size!==keys.length)return;
    const bodies=[...new Set(c.targets.map(t=>t.body as string))];
    return {kind:"body",owner:bodies[0],outputs:(up,rm)=>!rm.length&&up.length>0&&up.every(body=>bodies.includes(body))};
  }
  if(c.type==="transform_batch"&&record(c.transform)&&
    Array.isArray(c.targets)&&c.targets.every(target=>record(target)&&target.kind==="entity")){
    const targets=c.targets.map(target=>target.id);
    const setPt=c.transform.kind==="set_pt"||c.transform.kind==="set_pt_in_frame";
    if(!ids(targets,setPt?MAX_NATIVE_EDIT_IDS:MAX_M2_PREVIEW_IDS)||!targets.length)return;
    const selected=new Set(targets);
    // Point, curve and body entities may share one batch. The kernel only
    // upserts those that moved, not stationary members of the selection.
    return {kind:"native_entity",owner:targets[0],...(setPt?{setPt:true as const}:{}),outputs:(up,rm)=>!rm.length&&
      up.length>0&&up.every(entity=>selected.has(entity))};
  }
  if(c.type==="copy_batch"&&Array.isArray(c.copies)&&c.copies.every(copy=>record(copy)&&
    record(copy.source)&&copy.source.kind==="entity"&&record(copy.destination)&&copy.destination.kind==="entity")){
    const outputs=c.copies.map(copy=>copy.destination.entity_id);
    if(!ids(outputs)||!outputs.length)return;
    return {kind:"native_entity",owner:outputs[0],outputs:(up,rm)=>!rm.length&&matches(up,outputs)};
  }
  if(c.type==="merge_all_coplanar_faces"&&ids(c.targets)&&c.targets.length){
    const sources=c.targets;return {kind:"body",owner:sources[0],outputs:(up,rm)=>!rm.length&&up.every(s=>sources.includes(s))};
  }
  if(c.type==="extra_curve_op"&&id(c.output_prefix)&&record(c.op)){
    const prefix=c.output_prefix,op=c.op;
    if((op.op==="crv_seam"||op.op==="crv_seam_at_point")&&id(op.source)){
      const source=op.source;return {kind:"curve",owner:source,outputs:(up,rm)=>!rm.length&&matches(up,[source])};
    }
    return {kind:"curve",owner:prefix,outputs:(up,rm)=>
      up.length+rm.length>0&&up.every(v=>id(v))&&rm.every(v=>id(v))};
  }
  if(c.type==="extra_subd_op"&&id(c.output_prefix)&&record(c.op)){
    const prefix=c.output_prefix,op=c.op;
    if(op.op==="display"&&ids(op.sources)&&op.sources.length){
      const sources=op.sources;return {kind:"body",owner:sources[0],outputs:(up,rm)=>!rm.length&&up.length>0&&up.every(v=>sources.includes(v))};
    }
    const removed=(op.op==="offset"||op.op==="to_nurbs")&&op.delete_input===true&&ids(op.sources)?op.sources:[];
    return {kind:"body",owner:prefix,outputs:(up,rm)=>matches(rm,removed)&&up.length>0&&
      matches(up,up.map((_,i)=>prefix+"_"+(i+1)))};
  }
  if(c.type==="extra_surface_op"&&id(c.output_prefix)&&record(c.op)){
    const prefix=c.output_prefix,op=c.op;
    if(op.op==="match_srf"&&id(op.a)&&id(op.b)){
      const owner=op.a,sources=op.average===true?[owner,op.b]:[owner];
      return {kind:"body",owner,outputs:(up,rm)=>!rm.length&&matches(up,sources)};
    }
    if(op.op==="merge_srf"&&id(op.a)&&id(op.b)){
      const owner=prefix+"_1",sources=[op.a,op.b];
      return {kind:"body",owner,outputs:(up,rm)=>matches(up,[owner])&&matches(rm,sources)};
    }
    if((op.op==="rebuild_surface"||op.op==="change_surface_degree")&&ids(op.targets)&&op.targets.length){
      const sources=op.targets;return {kind:"body",owner:sources[0],outputs:(up,rm)=>!rm.length&&matches(up,sources)};
    }
    if(op.op==="heightfield"){
      const owner=prefix+"_1";return {kind:"body",owner,outputs:(up,rm)=>!rm.length&&matches(up,[owner])};
    }
    if(op.op==="move_face_to_boundary"&&record(op.target)&&id(op.target.body)){
      const owner=op.target.body;return {kind:"body",owner,outputs:(up,rm)=>!rm.length&&matches(up,[owner])};
    }
    return {kind:"body",owner:prefix,outputs:(up,rm)=>
      up.length>0&&!rm.length&&up.every(v=>id(v))};
  }
  const rebuild=c.type==="curve_edit"&&Array.isArray(c.edits)&&c.edits.length===1?c.edits[0]:undefined;
  if(c.type==="curve_edit"&&Array.isArray(c.edits)&&c.edits.length&&
    c.edits.every(e=>record(e)&&e.operation==="set_curve_control_coordinates")){
    const targets=c.edits.map(e=>e.curve);
    if(!ids(targets,MAX_NATIVE_EDIT_IDS))return;
    const selected=new Set(targets);
    return {kind:"curve",owner:targets[0],setPt:true,outputs:(up,rm)=>!rm.length&&up.length>0&&up.every(entity=>selected.has(entity))};
  }
  if(record(rebuild)&&(rebuild.operation==="offset_2d"||rebuild.operation==="trim_2d")&&id(rebuild.curve)){
    const curve=rebuild.curve;
    return {kind:"curve",owner:curve,outputs:(up,rm)=>!rm.length&&matches(up,[curve])};
  }
  if(record(rebuild)&&rebuild.operation==="join_curves"&&id(rebuild.result)){
    const result=rebuild.result;
    return {kind:"curve",owner:result,outputs:(up,rm)=>!rm.length&&matches(up,[result])};
  }
  if(record(rebuild)&&(rebuild.operation==="fillet_2d"||rebuild.operation==="chamfer_2d")&&
    ids([rebuild.incoming,rebuild.outgoing,rebuild.connector])){
    const sources=[rebuild.incoming,rebuild.outgoing,rebuild.connector] as string[],result=sources[2];
    return {kind:"curve",owner:result,outputs:(up,rm)=>!rm.length&&up.includes(result)&&up.every(v=>sources.includes(v))};
  }
  if(record(rebuild)&&(rebuild.operation==="fillet_2d_directed"||rebuild.operation==="chamfer_2d_directed")&&
    ids([rebuild.incoming,rebuild.outgoing,rebuild.connector])){
    const source=[rebuild.incoming,rebuild.outgoing] as string[], result=rebuild.connector as string;
    if(rebuild.join===true)return rebuild.connector_only===true?undefined:
      {kind:"curve",owner:result,outputs:(up,rm)=>matches(up,[result])&&matches(rm,source)};
    return {kind:"curve",owner:result,outputs:(up,rm)=>!rm.length&&(rebuild.connector_only===true?
      matches(up,[result]):up.includes(result)&&up.every(id=>id===result||source.includes(id)))};
  }
  if(record(rebuild)&&rebuild.operation==="rebuild_curves"&&ids(rebuild.sources)&&rebuild.sources.length){
    const sources=rebuild.sources;
    return {kind:"curve",owner:sources[0],outputs:(up,rm)=>!rm.length&&up.every(id=>sources.includes(id))};
  }
  if(record(rebuild)&&rebuild.operation==="extend_picked"&&id(rebuild.curve)){
    const curve=rebuild.curve;
    return {kind:"curve",owner:curve,outputs:(up,rm)=>!rm.length&&matches(up,[curve])};
  }
  if(c.type==="curve_edit"&&Array.isArray(c.edits)&&c.edits.length&&c.edits.every(e=>record(e)&&e.operation==="trim_picked"&&id(e.curve)&&id(e.output_prefix))){
    const edits=c.edits as {curve:string;output_prefix:string}[];
    const targets=edits.map(e=>e.curve), prefixes=edits.map(e=>e.output_prefix);
    if(!ids(targets)||!ids(prefixes))return;
    return {kind:"curve",owner:prefixes[0],removalRead:true,outputs:(up,rm)=>{
      if(!rm.every(id=>targets.includes(id))||!targets.every(id=>up.includes(id)!==rm.includes(id)))return false;
      const extras=up.filter(id=>!targets.includes(id));
      let found=0;
      for(const prefix of prefixes){
        const group=extras.filter(id=>id.startsWith(prefix+":")&&/^[1-9]\d*$/.test(id.slice(prefix.length+1)));
        if(!group.every((_,i)=>group.includes(prefix+":"+(i+1))))return false;
        found+=group.length;
      }
      return found===extras.length;
    }};
  }
  const edit=c.type==="divide_curve"?c:c.type==="replace_exact"&&record(c.edit)?c.edit:undefined;
  if(edit?.operation==="join"&&ids(edit.sources)&&edit.sources.length>=2&&id(edit.result)&&
    sourceKinds?.length===edit.sources.length&&sourceKinds.every(k=>k===sourceKinds[0])){
    const sources=edit.sources,result=edit.result;
    return {kind:sourceKinds[0],owner:result,outputs:(up,rm)=>matches(up,[result])&&matches(rm,sources)};
  }
  if(!edit||!id(edit.output_prefix))return;
  const prefix=edit.output_prefix,divide=c.type==="divide_curve";
  const explode=edit.operation==="explode_curves"||edit.operation==="explode_objects",targets=explode?edit.sources:edit.targets;
  if(!divide&&(explode||edit.operation==="split_batch")&&ids(targets)&&targets.length&&(edit.operation==="explode_curves"||sourceKinds?.length===targets.length)){
    const kinds=edit.operation==="explode_curves"?targets.map(()=>"curve" as const):sourceKinds!;
    const read=(v:string)=>{if(!v.startsWith(prefix+":"))return;const m=/^(0|[1-9]\d*):(0|[1-9]\d*)$/.exec(v.slice(prefix.length+1));return m?[Number(m[1]),Number(m[2])]:undefined;};
    return {owner:prefix,kind:v=>{const r=read(v);return r&&kinds[r[0]];},outputs:(up,rm)=>{
      const counts=targets.map(()=>0);
      for(const v of up){const r=read(v);if(!r||r[0]>=counts.length)return false;counts[r[0]]++;}
      return matches(rm,explode?targets.filter((_,i)=>counts[i]>0):targets)&&counts.every((n,i)=>
        explode&&n===0||n>=2&&Array.from({length:n},(_,j)=>up.includes(prefix+":"+i+":"+j)).every(Boolean));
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
  if(!ids(up,plan.setPt?MAX_NATIVE_EDIT_IDS:MAX_M2_PREVIEW_IDS)||!ids(rm)||!plan.outputs(up,rm))return;
  plan.removedProbe=undefined;
  if(up.length)return up;
  // A singular native preview read of a staged deletion returns no rows.
  // Unlike a batch read, it certifies a real removed entity, not an upsert.
  if(plan.removalRead&&rm.length){plan.removedProbe=rm[0];return [rm[0]];}
}
export function m2PreviewRows(plan:Plan,expected:string[],rows:unknown):boolean {
  if(plan.removedProbe!==undefined)
    return expected.length===1&&expected[0]===plan.removedProbe&&Array.isArray(rows)&&!rows.length;
  if(!Array.isArray(rows)||rows.length!==expected.length)return false;
  const remaining=new Set(expected);
  return rows.every(r=>{
    if(!record(r)||!id(r.entityId)||!remaining.delete(r.entityId)||
      !record(r.display)||r.display.status!=="ready")return false;
    const actual=r.display.kind,kind=typeof plan.kind==="function"?plan.kind(r.entityId):plan.kind;
    return kind==="native_entity"?actual==="point"||actual==="curve"||actual==="body":actual===kind;
  });
}
