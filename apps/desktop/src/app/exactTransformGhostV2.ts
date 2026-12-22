import type {ExactBatchSelectionV2} from "./exactBatchTargetsV2";
import type {KernelDisplayPlacementV2,KernelRenderCacheV2} from "./kernelReadProjectionV2";
import type {TriMeshData} from "../types/blueprint";

type P=[number,number,number];
function worldPoint({origin,x_axis:x,y_axis:y,normal:z}:KernelDisplayPlacementV2,p:readonly number[],point:boolean):P {
  return (["x","y","z"] as const).map(k=>(point?origin[k]:0)+x[k]*p[0]+y[k]*p[1]+z[k]*p[2]) as P;
}

/** A detached viewport-only snapshot; triangles come only from body display
 * caches, and curve samples remain line segments. It is never authored. */
export function exactSelectionTransformGhostV2({bodies,curves,points}:Pick<ExactBatchSelectionV2,"bodies"|"curves"|"points">):TriMeshData {
  const ghost:TriMeshData={id:"interactive-exact-source",name:"Exact preview",layer:"Preview",color:[94,234,212],
    positions:[],normals:[],indices:[],edges:[]};
  for(const cache of bodies){
    const offset=ghost.positions.length;
    for(const i of cache.indices)ghost.indices.push(i+offset);
    for(const p of cache.positions)ghost.positions.push(worldPoint(cache.placement,p,true));
    for(const p of cache.normals)ghost.normals.push(worldPoint(cache.placement,p,false));
    for(const p of cache.edges)ghost.edges.push(worldPoint(cache.placement,p,true));
  }
  // Bounds/reference points also include isolated geometry (no fake triangles).
  if(points?.length)ghost.previewPointCount=points.length;
  for(const {point:{x,y,z}} of points??[]){ghost.positions.push([x,y,z]);ghost.normals.push([0,0,0]);}
  for(const cache of curves){
    let previous: P | undefined;
    for(const sample of cache.positions){
      const point=worldPoint(cache.placement,sample,true);
      if(previous)ghost.edges.push(previous,point);
      previous=point;
    }
  }
  return ghost;
}

export function exactTransformGhostV2(cache:KernelRenderCacheV2):TriMeshData {
  return exactSelectionTransformGhostV2({bodies:[cache],curves:[]});
}

export function transformGhostCenter(ghost:TriMeshData|undefined):P|undefined {
  if(!ghost)return;
  const center=[0,1,2].map(i=>{
    let min=Infinity,max=-Infinity;
    for(const points of [ghost.positions,ghost.edges])for(const p of points){
      min=Math.min(min,p[i]!);max=Math.max(max,p[i]!);
    }
    return min/2+max/2;
  }) as P;
  return center.every(Number.isFinite)?center:undefined;
}
