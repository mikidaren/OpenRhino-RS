import {Vector3} from "three";
import type {KernelDisplayPickV2,KernelRenderCacheV2} from "./kernelReadProjectionV2";

type XYZ = readonly [number,number,number];
export interface ExactSubGripFrameV2 { center:[number,number,number]; normal:[number,number,number]; tangent?:[number,number,number] }
const vector=(p:XYZ)=>new Vector3(...p);
const at=(p:{x:number;y:number;z:number})=>new Vector3(p.x,p.y,p.z);

/** Compute a display-only grip, never an edit target. Curved faces and curved
 * edges cannot use the current planar/straight Rust direct-edit commands. */
export function exactSubGripFrameV2(cache:KernelRenderCacheV2,pick:KernelDisplayPickV2):ExactSubGripFrameV2|undefined {
  if(cache.bodyId!==pick.bodyId)return;
  const {placement:p}=cache, x=at(p.x_axis),y=at(p.y_axis),z=at(p.normal);
  const direction=(v:Vector3)=>x.clone().multiplyScalar(v.x).addScaledVector(y,v.y).addScaledVector(z,v.z);
  const center=new Vector3(), normal=new Vector3(); let weight=0;let edgeDirection:Vector3|undefined;
  if(pick.kind==="face"){
    for(let i=0;i<cache.triangleFaceIds.length;i++){
      if(cache.triangleFaceIds[i]!==pick.id)continue;
      const ids=cache.indices.slice(i*3,i*3+3);
      const [a,b,c]=ids.map(j=>vector(cache.positions[j]));
      const n=b.clone().sub(a).cross(c.clone().sub(a)),area=n.length();
      if(!(area>0))continue;
      n.divideScalar(area);
      // Use outward normals published by Rust, rather than assuming a particular winding.
      if(n.dot(vector(cache.normals[ids[0]]))<0)n.negate();
      if(weight&&n.dot(normal)<1-1e-9)return;
      if(!weight)normal.copy(n);
      center.addScaledVector(a.add(b).add(c),area/3);weight+=area;
    }
  }else{
    // MoveEdge is certified only on a straight segment. Do not assume a
    // tessellated chord is a durable editable curve.
    let a:Vector3|undefined,b:Vector3|undefined;
    for(let i=0;i<cache.edgeSegmentIds.length;i++)if(cache.edgeSegmentIds[i]===pick.id){
      if(a)return;
      a=vector(cache.edges[2*i]);b=vector(cache.edges[2*i+1]);
    }
    if(!a||!b||a.equals(b))return;
    center.copy(a).add(b).multiplyScalar(.5);weight=1;
    const tangent=b.clone().sub(a).normalize();edgeDirection=direction(tangent).normalize();
    // Seam vertices on different faces need not have the same buffer index.
    // Select a reproducible incident support, never an unrelated face normal.
    let support:string|undefined;
    for(let i=0;i<cache.triangleFaceIds.length;i++){
      const ids=cache.indices.slice(i*3,i*3+3),points=ids.map(j=>vector(cache.positions[j]));
      if(!points.some(v=>v.equals(a!))||!points.some(v=>v.equals(b!)))continue;
      const id=cache.triangleFaceIds[i]; if(support!==undefined&&id>=support)continue;
      const n=vector(cache.normals[ids[0]]).normalize();
      if(!n.lengthSq()||Math.abs(n.dot(tangent))>1e-6)continue;
      normal.copy(n);support=id;
    }
    if(!support)return;
  }
  if(!weight)return;
  const pos=direction(center.divideScalar(weight)).add(at(p.origin)),n=direction(normal).normalize();
  if(![...pos.toArray(),...n.toArray()].every(Number.isFinite)||n.lengthSq()<.99)return;
  return {center:pos.toArray(),normal:n.toArray(),...(edgeDirection?{tangent:edgeDirection.toArray()}:{})};
}
