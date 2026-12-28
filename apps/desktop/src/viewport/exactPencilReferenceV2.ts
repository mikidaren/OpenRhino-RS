import {Vector3} from "three";
import {projectedNearSegment,type SnapSegment} from "./osnap";
import type {PencilReferenceEdge} from "./sketchPencilReference";

type Pointer = {
  camera: Parameters<typeof projectedNearSegment>[1];
  cursor:{x:number;y:number};
  size:{width:number;height:number};
};
type Reference = {id:string;edge:PencilReferenceEdge};
const pools=new WeakMap<SnapSegment[],Map<string,PencilReferenceEdge>>();

// Scope the donor identity to a particular committed read and visibility pass.
// Rebuilding the snap buffer retires even a geometrically identical old edge.
export function registerPencilReference(pool:SnapSegment[],id:string,a:SnapSegment["a"],b:SnapSegment["b"]){
  let rows=pools.get(pool);
  if(!rows){rows=new Map();pools.set(pool,rows);}
  rows.set(id,{source:{},a,b});
}
export function copyPencilReferences(from:SnapSegment[],to:SnapSegment[]){
  pools.get(from)?.forEach(({a,b},id)=>registerPencilReference(to,id,a,b));
}
export function resolvePencilReference(pool:SnapSegment[],id:string,source:object){
  const edge=pools.get(pool)?.get(id);
  return edge?.source===source?edge:null;
}
export function pickPencilReferences(pool:SnapSegment[],pointer:Pointer,visible:(p:SnapSegment["a"])=>boolean):Reference[]{
  const rows=pools.get(pool);
  if(!rows)return [];
  const {camera,cursor,size:{width,height}}=pointer;
  const viewport={left:0,top:0,width,height};
  const pixel={x:(1+cursor.x)*width/2,y:(1-cursor.y)*height/2};
  const hits:{id:string;edge:PencilReferenceEdge;distance:number;depth:number}[]=[];
  for(const [id,edge] of rows){
    const hit=projectedNearSegment({a:edge.a,b:edge.b,closedCurve:false},camera,pixel,viewport);
    if(!hit)continue;
    const p=new Vector3(...hit.point).project(camera);
    const distance=Math.hypot((p.x-cursor.x)*width/2,(p.y-cursor.y)*height/2);
    if(distance<=6 && visible(hit.point))hits.push({id,edge,distance,depth:p.z});
  }
  return hits.sort((a,b)=>a.distance-b.distance||a.depth-b.depth);
}
export function nextPencilReference(rows:Reference[],source?:object){
  if(!rows.length)return;
  const index=rows.findIndex(r=>r.edge.source===source);
  return rows[(index+1)%rows.length];
}
