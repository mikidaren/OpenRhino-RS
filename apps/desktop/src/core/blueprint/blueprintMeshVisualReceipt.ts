import type {BlueprintPreviewPayload,PreviewXYZ} from "../../types/blueprintPreviewVisual";
const record=(v:unknown):v is Record<string,unknown>=>!!v&&typeof v==="object"&&!Array.isArray(v);
const exact=(v:unknown,keys:readonly string[]):v is Record<string,unknown>=>record(v)&&Object.keys(v).length===keys.length&&keys.every(k=>Object.prototype.hasOwnProperty.call(v,k));
function point(raw:unknown):PreviewXYZ|undefined{
  if(!exact(raw,["x","y","z"])||typeof raw.x!=="number"||typeof raw.y!=="number"||typeof raw.z!=="number"||![raw.x,raw.y,raw.z].every(Number.isFinite))return;
  return Object.freeze({x:raw.x,y:raw.y,z:raw.z});
}
function indices(raw:unknown,max:number,stride:number):readonly number[]|undefined{
  if(!Array.isArray(raw)||raw.length*stride>350000)return;
  const result:number[]=[];
  for(const tuple of raw){
    if(!Array.isArray(tuple)||tuple.length!==stride||tuple.some(i=>typeof i!=="number"||!Number.isSafeInteger(i)||i<0||i>=max)||new Set(tuple).size!==stride)return;
    result.push(...tuple);
  }
  return Object.freeze(result);
}
export function readBlueprintMeshVisual(raw:unknown):BlueprintPreviewPayload|undefined{
  if(!exact(raw,["kind","status","points","triangles","edges"])||raw.kind!=="blueprint_mesh"||raw.status!=="ready"||!Array.isArray(raw.points)||raw.points.length>350000)return;
  const parsed=raw.points.map(point);if(parsed.some(p=>!p))return;
  const points=parsed as PreviewXYZ[];
  const triangles=indices(raw.triangles,points.length,3),edges=indices(raw.edges,points.length,2);
  if(!triangles||!edges||points.length+triangles.length+edges.length>350000)return;
  const origin=points[0];
  if(origin&&points.some(p=>![p.x-origin.x,p.y-origin.y,p.z-origin.z].every(v=>Number.isFinite(Math.fround(v)))))return;
  return Object.freeze({kind:"mesh",points:Object.freeze(points),triangles,edges});
}
