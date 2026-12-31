import {readBlueprintMeshVisual} from "./blueprintMeshVisualReceipt";
import {readBlueprintTopologyVisual} from "./blueprintTopologyVisualReceipt";
import type {BlueprintCurvePreview,BlueprintPreviewPayload,PreviewXYZ} from "../../types/blueprintPreviewVisual";
const record=(v:unknown):v is Record<string,unknown>=>!!v&&typeof v==="object"&&!Array.isArray(v);
const exact=(v:unknown,keys:readonly string[]):v is Record<string,unknown>=>record(v)&&Object.keys(v).length===keys.length&&keys.every(k=>Object.prototype.hasOwnProperty.call(v,k));
function xyz(raw:unknown):PreviewXYZ|undefined{
  if(!exact(raw,["x","y","z"])||typeof raw.x!=="number"||typeof raw.y!=="number"||typeof raw.z!=="number"||![raw.x,raw.y,raw.z].every(Number.isFinite))return;
  return Object.freeze({x:raw.x,y:raw.y,z:raw.z});
}
/** Rust-native curves/points reuse the exact model display validators; only
 * the distinct list/arrow receipt is decoded here. No document ID or lease. */
export function readBlueprintVisualPayload(raw:unknown,native:(raw:unknown,id?:string)=>BlueprintPreviewPayload|undefined,requestId?:string):BlueprintPreviewPayload|undefined{
  if(!record(raw)||raw.status!=="ready")return;
  if(raw.kind==="point"||raw.kind==="curve")return native(raw);
  if(raw.kind==="blueprint_topology")return readBlueprintTopologyVisual(raw);
  if(raw.kind==="blueprint_curves"){
    if(!requestId||!exact(raw,["kind","status","curves"])||!Array.isArray(raw.curves)||raw.curves.length>256)return;
    const curves:BlueprintCurvePreview[]=[];let count=0;
    for(const [i,row] of raw.curves.entries()){
      if(!exact(row,["entityId","display"])||row.entityId!==requestId+":curve:"+i)return;
      const item=native(row.display,row.entityId);
      if(item?.kind!=="curve")return;
      count+=item.positions.length;if(count>350000)return;
      curves.push(Object.freeze({origin:item.origin,positions:item.positions}));
    }
    return Object.freeze({kind:"curves",curves:Object.freeze(curves)});
  }
  if(raw.kind==="blueprint_mesh")return readBlueprintMeshVisual(raw);
  if(raw.kind==="blueprint_points"){
    if(!exact(raw,["kind","status","points"])||!Array.isArray(raw.points)||raw.points.length>350000)return;
    const points=raw.points.map(xyz);if(points.some(p=>!p))return;
    return Object.freeze({kind:"points",points:Object.freeze(points as PreviewXYZ[])});
  }
  if(raw.kind==="blueprint_vectors"){
    if(!exact(raw,["kind","status","arrows"])||!Array.isArray(raw.arrows)||raw.arrows.length>175000)return;
    const arrows: {base:PreviewXYZ;vector:PreviewXYZ}[]=[];
    for(const a of raw.arrows){
      if(!exact(a,["base","vector"]))return;
      const base=xyz(a.base),vector=xyz(a.vector);
      if(!base||!vector||![base.x+vector.x,base.y+vector.y,base.z+vector.z].every(Number.isFinite))return;
      arrows.push(Object.freeze({base,vector}));
    }
    return Object.freeze({kind:"vectors",arrows:Object.freeze(arrows)});
  }
}
export function blueprintVisualPositionCount(payload:BlueprintPreviewPayload):number{
  switch(payload.kind){case "points":return payload.points.length;case "curve":return payload.positions.length;case "curves":return payload.curves.reduce((n,c)=>n+c.positions.length,0);case "vectors":return payload.arrows.length*2;case "mesh":return payload.points.length+payload.triangles.length+payload.edges.length;case "topology":return payload.members.reduce((n,m)=>n+m.items.reduce((c,i)=>c+i.positions.length,0),0);}
}
