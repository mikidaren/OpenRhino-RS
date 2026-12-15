import {Plane,Ray,Vector3} from "three";
import type {Vec3} from "../types/blueprint";
/** Signed in-plane movement from the click, along the nearest edge's inward normal. */
export function sketchRectangleOffsetProjection(corners:readonly Vec3[],ray:Ray) {
  if(corners.length!==4)return;
  const p=corners.map(({x,y,z})=>new Vector3(x,y,z));
  const n=p[1].clone().sub(p[0]).cross(p[3].clone().sub(p[0])).normalize();
  if(n.lengthSq()<.99)return;
  const plane=new Plane().setFromNormalAndCoplanarPoint(n,p[0]),anchor=ray.intersectPlane(plane,new Vector3());
  if(!anchor)return;
  const center=p.reduce((s,v)=>s.add(v),new Vector3()).multiplyScalar(.25);
  let inward:Vector3|undefined,min=Infinity;
  for(let i=0;i<4;i++){
    const side=p[(i+1)%4].clone().sub(p[i]);
    if(side.lengthSq()<1e-18)return;
    const v=n.clone().cross(side).normalize();
    if(v.dot(center.clone().sub(p[i]))<0)v.negate();
    const d=v.dot(anchor.clone().sub(p[i]));
    if(d < -1e-7)return;
    if(d<min){min=d;inward=v;}
  }
  if(!inward)return;
  const direction=inward;
  return(next:Ray)=>{
    const d=next.intersectPlane(plane,new Vector3())?.sub(anchor).dot(direction);
    return typeof d==="number"&&Number.isFinite(d)?d:null;
  };
}
