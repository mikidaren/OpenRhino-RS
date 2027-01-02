import * as THREE from "three";

/** Intersect the committed display primitive with the same world clipping
 * halfspaces used by the renderer. Bounds only accelerate true accept/reject;
 * partially clipped geometry is evaluated on its actual segments/triangles. */
type Primitive="triangle"|"segment"|"chain"|"point";
const EPS=1e-9;
const inside=(p:THREE.Vector3,planes:readonly THREE.Plane[])=>planes.every(h=>h.distanceToPoint(p)>=-EPS);
function visibleSegment(a:THREE.Vector3,b:THREE.Vector3,planes:readonly THREE.Plane[]):boolean{
  let lo=0,hi=1;
  for(const plane of planes){
    const x=plane.distanceToPoint(a)+EPS,y=plane.distanceToPoint(b)+EPS;
    if(x<0&&y<0)return false;
    if(x<0)lo=Math.max(lo,x/(x-y));
    if(y<0)hi=Math.min(hi,x/(x-y));
    if(lo>hi)return false;
  }
  return true;
}
function visibleTriangle(a:THREE.Vector3,b:THREE.Vector3,c:THREE.Vector3,planes:readonly THREE.Plane[]):boolean{
  let polygon=[a,b,c];
  for(const plane of planes){
    const next:THREE.Vector3[]=[];
    for(let i=0;i<polygon.length;i++){
      const p=polygon[i],q=polygon[(i+1)%polygon.length];
      const dp=plane.distanceToPoint(p)+EPS,dq=plane.distanceToPoint(q)+EPS;
      if(dp>=0)next.push(p);
      if((dp>=0)!==(dq>=0))next.push(p.clone().lerp(q,dp/(dp-dq)));
    }
    polygon=next;
    if(polygon.length<3)return false;
  }
  // A tangent collapsed polygon has no displayed face area.
  const p=polygon[0];
  for(let i=1;i+1<polygon.length;i++)if(polygon[i].clone().sub(p).cross(polygon[i+1].clone().sub(p)).lengthSq()>EPS*EPS*EPS*EPS)return true;
  return false;
}
export function visibleNativeClipPrimitiveV2(geometry:THREE.BufferGeometry,world:THREE.Matrix4,planes:readonly THREE.Plane[],kind:Primitive):boolean{
  const attr=geometry.getAttribute("position");if(!attr?.count)return false;
  if(!planes.length)return true;
  if(!geometry.boundingBox)geometry.computeBoundingBox();
  const box=geometry.boundingBox;if(!box||box.isEmpty())return false;
  const corners:THREE.Vector3[]=[];
  for(const x of [box.min.x,box.max.x])for(const y of [box.min.y,box.max.y])for(const z of [box.min.z,box.max.z])corners.push(new THREE.Vector3(x,y,z).applyMatrix4(world));
  let allInside=true;
  for(const plane of planes){
    const distances=corners.map(p=>plane.distanceToPoint(p));
    if(Math.max(...distances)<-EPS)return false;
    if(Math.min(...distances)<-EPS)allInside=false;
  }
  if(allInside)return true;
  const index=geometry.getIndex(),count=index?.count??attr.count;
  const at=(i:number)=>new THREE.Vector3().fromBufferAttribute(attr,index?index.getX(i):i).applyMatrix4(world);
  if(kind==="point"){for(let i=0;i<count;i++)if(inside(at(i),planes))return true;return false;}
  if(kind==="triangle"){for(let i=0;i+2<count;i+=3)if(visibleTriangle(at(i),at(i+1),at(i+2),planes))return true;return false;}
  for(let i=0;i+1<count;i+=kind==="chain"?1:2)if(visibleSegment(at(i),at(i+1),planes))return true;
  return false;
}
export const sameNativeClipPlanesV2=(a:readonly THREE.Plane[],b:readonly THREE.Plane[])=>a.length===b.length&&a.every((p,i)=>p.equals(b[i]));
