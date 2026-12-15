/** Private opt-in LINE-only worker contract; not wired into App or loading. */
import type { CurveData } from "../types/blueprint";
import { buildSnapCandidates } from "./osnap";
import type { PackedSnapWire } from "./packedEndMidSnap";
import { takePackedSnapIndex } from "./snapPointIndex";

export interface PackedCadRequest {
  readonly requestId:number;
  readonly geometryRevision:number;
  readonly visibilityRevision:number;
  readonly coords:Float64Array;
  readonly lineCount:number;
}
type Key = Pick<PackedCadRequest,"requestId"|"geometryRevision"|"visibilityRevision">;
export type PackedCadReply = Key & ({ readonly status:"ready";readonly packet:PackedSnapWire } |
  { readonly status:"unsupported"|"failed" });
export const MIN_PACKED_CAD_LINES=512;
export const MAX_PACKED_CAD_LINES=400_000;
const codes=["End","Point","Mid","Cen","Quad"] as const;
export function buildPackedCadWorkerIndex(request:PackedCadRequest):PackedCadReply {
  const {requestId,geometryRevision,visibilityRevision,coords,lineCount}=request;
  const stamp={requestId,geometryRevision,visibilityRevision};
  if(![requestId,geometryRevision,visibilityRevision,lineCount].every(n=>Number.isSafeInteger(n)&&n>=0)||
      !(coords instanceof Float64Array)||lineCount<MIN_PACKED_CAD_LINES||lineCount>MAX_PACKED_CAD_LINES||
      coords.length<lineCount*6||coords.length>MAX_PACKED_CAD_LINES*6)return {...stamp,status:"unsupported"};
  const curves:CurveData[]=[];
  for(let i=0;i<lineCount;i++){
    const k=i*6,ax=coords[k],ay=coords[k+1],az=coords[k+2],bx=coords[k+3],by=coords[k+4],bz=coords[k+5];
    if(!Number.isFinite(ax)||!Number.isFinite(ay)||!Number.isFinite(az)||!Number.isFinite(bx)||
        !Number.isFinite(by)||!Number.isFinite(bz))return {...stamp,status:"failed"};
    curves.push({id:"",kind:"Line",closed:false,points:[{x:ax,y:ay,z:az},{x:bx,y:by,z:bz}]});
  }
  // #573 canonical point derivation. Curve IDs are not exported as receipts;
  // this private path only produces coordinate End/Mid captures.
  const candidates=buildSnapCandidates([],curves,new Set()),nodeWire=takePackedSnapIndex(candidates);
  if(!nodeWire)return {...stamp,status:"unsupported"};
  const xyz=new Float64Array(candidates.length*3),tags=new Uint8Array(candidates.length);
  for(let i=0;i<candidates.length;i++){
    const entry=candidates[i],tag=codes.indexOf(entry.kind as typeof codes[number]);
    if(tag<0)return {...stamp,status:"failed"};
    tags[i]=tag;xyz.set(entry.point,i*3);
  }
  return {...stamp,status:"ready",packet:{...nodeWire,xyz,tags}};
}
export function packedCadTransferList(reply:PackedCadReply):ArrayBuffer[] {
  if(reply.status!=="ready")return [];
  const {bounds,links,order,xyz,tags}=reply.packet;
  return [bounds.buffer,links.buffer,order.buffer,xyz.buffer,tags.buffer] as ArrayBuffer[];
}
