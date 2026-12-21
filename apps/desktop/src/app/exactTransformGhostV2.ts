import type {KernelRenderCacheV2} from "./kernelReadProjectionV2";
import type {TriMeshData} from "../types/blueprint";

/** A detached viewport-only snapshot; never registered in the document. */
export function exactTransformGhostV2(cache:KernelRenderCacheV2):TriMeshData {
  const {origin,x_axis:x,y_axis:y,normal:z}=cache.placement;
  type P=[number,number,number];
  const world=(p:readonly number[],point:boolean):P=>
    (["x","y","z"] as const).map(k=>(point?origin[k]:0)+x[k]*p[0]+y[k]*p[1]+z[k]*p[2]) as P;
  return {id:"interactive-exact-source",name:"Exact preview",layer:"Preview",color:[94,234,212],
    positions:cache.positions.map(p=>world(p,true)),normals:cache.normals.map(p=>world(p,false)),
    indices:[...cache.indices],edges:cache.edges.map(p=>world(p,true))};
}


export function transformGhostCenter(ghost:TriMeshData|undefined):[number,number,number]|undefined {
  const points=ghost?.positions;
  if(!points?.length)return;
  const center=[0,1,2].map(i=>{
    let min=Infinity,max=-Infinity;
    for(const p of points){min=Math.min(min,p[i]!);max=Math.max(max,p[i]!);}
    return min/2+max/2;
  }) as [number,number,number];
  return center.every(Number.isFinite)?center:undefined;
}
