import type {NativeDwgOverlayView,NativeDwgRegion,RawDrawingBounds} from "./nativeDwgReferenceOverlay";

type Query={actual_tool_result:boolean;event_sequence:number;receipt_id:number;kind:string;region_xy:unknown;source_regions:unknown;source_receipt_ids?:number[];sheet_id?:string|null;native_png_sha256?:string|null;alignment_candidate_state?:string|null;registration_state:string;measurement_verified:boolean};
export type NativeDwgReferenceProgress={schema:"tomoai.desktop-reference-progress/1";source_sha256:string;coordinates:"raw_source_units_world_xy";measurement_verified:false;project_write_authorized:false;preparation?:{schema:string;sequence:number;projection_phase:string;source_sha256:string;native_png_sha256:string;region_xy:unknown;registration_state:string;measurement_verified:boolean}|null;current_source_query?:Query|null;source_queries:Query[];reference_manifest_published:boolean;candidate_count?:number|null};
const rawBox=(value:unknown):RawDrawingBounds|undefined=>Array.isArray(value)&&value.length===4&&value.every(n=>typeof n==="number"&&Number.isFinite(n))&&value[2]>value[0]&&value[3]>value[1]?value as RawDrawingBounds:undefined;
/** A returned native sidecar or completed tool result, not an instruction, timer or inferred geometry. */
export function applyDrawingReferenceProgress(view:NativeDwgOverlayView|undefined,actual:NativeDwgReferenceProgress|null|undefined):NativeDwgOverlayView|undefined {
  if(!view||!actual||actual.schema!=="tomoai.desktop-reference-progress/1"||actual.source_sha256!==view.source.source_sha256||actual.coordinates!=="raw_source_units_world_xy"||actual.measurement_verified!==false||actual.project_write_authorized!==false)return view;
  const q=actual.current_source_query,p=actual.preparation;let region:NativeDwgRegion|undefined,progress:NativeDwgOverlayView["progress"];
  if(q?.actual_tool_result===true&&q.measurement_verified===false&&q.registration_state==="unknown"){
    const boxes=Array.isArray(q.source_regions)?q.source_regions.map(rawBox).filter((r):r is RawDrawingBounds=>!!r):[];
    const bounds=rawBox(q.region_xy)??boxes[0];const label=`${q.kind} #${q.receipt_id}${q.sheet_id?` ${q.sheet_id}`:""}${q.alignment_candidate_state?` · ${q.alignment_candidate_state}`:""}`;
    progress={origin:"tool_result",label,key:`tool:${q.event_sequence}:${q.receipt_id}`,eventSequence:q.event_sequence,receiptId:q.receipt_id};
    if(bounds)region={sourceSha256:actual.source_sha256,region:bounds,label,origin:"tool_result",relatedRegions:boxes.slice(1),receiptId:q.receipt_id,eventSequence:q.event_sequence,receiptSha256:q.native_png_sha256??undefined};
  }else if(p?.source_sha256===actual.source_sha256&&p.measurement_verified===false&&p.registration_state==="unknown"){
    const bounds=rawBox(p.region_xy);const label=`${p.projection_phase} #${p.sequence}`;
    if(bounds){region={sourceSha256:actual.source_sha256,region:bounds,label,origin:"native_preparation",receiptSha256:p.native_png_sha256,eventSequence:p.sequence};progress={origin:"native_preparation",label,key:`prepare:${p.sequence}:${p.native_png_sha256}`,eventSequence:p.sequence};}
  }
  if(!progress||(progress.key===view.progress?.key&&progress.label===view.progress?.label&&JSON.stringify(region?.region)===JSON.stringify(view.region?.region)&&JSON.stringify(region?.relatedRegions)===JSON.stringify(view.region?.relatedRegions)))return view;
  return {...view,region,progress};
}