import { Vector3, type Camera, type Intersection } from "three";

/** A strict Pencil push/pull pick consumes only the unique front rendered
 * surface. A tie across objects must not let raycast order choose what edits.
 * Within a mesh, two triangles meeting on a diagonal are the same object. */
export function sketchPullFrontHit(hits:readonly Intersection[],camera:Camera):Intersection|undefined {
  const point=new Vector3();
  let first:Intersection|undefined;
  for(const hit of hits){
    // Three supplies distance-sorted hits. Beyond the first layer, no
    // remaining hit can make it ambiguous.
    if(first){
      const tolerance=Math.min(1e-3,Math.max(1e-6,Math.abs(first.distance)*1e-8));
      if(hit.distance-first.distance>tolerance)break;
    }
    const depth=point.copy(hit.point).project(camera).z;
    if(!Number.isFinite(depth)||Math.abs(depth)>1+64*Number.EPSILON)continue;
    if(!first)first=hit;
    else if(first.object!==hit.object)return;
  }
  return first;
}
