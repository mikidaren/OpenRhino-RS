// Resolve which native endpoints the user intends to keep. Coordinates here
// are interaction hints only: Rust independently intersects the source lines,
// builds the tangent arc, and checks its endpoints before preview or commit.
import type {KernelLineRenderCacheV2} from "./kernelReadProjectionV2";

export type FilletPoint=[number,number,number];
type P=FilletPoint;
type XYZ=Readonly<{x:number;y:number;z:number}>;
export const tuple=(p:XYZ):P=>[p.x,p.y,p.z];
export const sub=(a:P,b:P):P=>[a[0]-b[0],a[1]-b[1],a[2]-b[2]];
export const add=(a:P,b:P):P=>[a[0]+b[0],a[1]+b[1],a[2]+b[2]];
export const scale=(a:P,t:number):P=>[a[0]*t,a[1]*t,a[2]*t];
export const dot=(a:P,b:P)=>a[0]*b[0]+a[1]*b[1]+a[2]*b[2];
const cross=(a:P,b:P):P=>[a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]];
const dist=(a:P,b:P)=>Math.hypot(...sub(a,b));
function endpoints(c:KernelLineRenderCacheV2):[P,P]{
  const f=c.placement;
  const lift=([x,y,z]:readonly number[]):P=>add(tuple(f.origin),
    add(scale(tuple(f.x_axis),x!),add(scale(tuple(f.y_axis),y!),scale(tuple(f.normal),z!))));
  return [lift(c.positions[0]),lift(c.positions[1])];
}
export function filletLinePair(a:KernelLineRenderCacheV2,b:KernelLineRenderCacheV2){
  if(a.entityId===b.entityId)return {error:"pick two distinct lines"} as const;
  const [a0,a1]=endpoints(a),[b0,b1]=endpoints(b);
  const la=dist(a0,a1),lb=dist(b0,b1);
  if(!(la>0&&lb>0&&Number.isFinite(la)&&Number.isFinite(lb)))return {error:"degenerate line; choose two straight lines with distinct endpoints"} as const;
  const u=scale(sub(a1,a0),1/la),v=scale(sub(b1,b0),1/lb);
  const uv=cross(u,v),s=Math.hypot(...uv);
  if(!(s>0))return {error:"parallel lines have no corner; choose intersecting supports"} as const;
  const n=scale(uv,1/s),d=sub(b0,a0);
  const ca=add(a0,scale(u,dot(cross(d,v),n)/s)),cb=add(b0,scale(v,dot(cross(d,u),n)/s));
  if(!(dist(ca,cb)<=1e-9))return {error:"line supports do not meet; choose two coplanar lines"} as const;
  const farA=dist(ca,a1)>dist(ca,a0)?a1:a0,farB=dist(cb,b1)>dist(cb,b0)?b1:b0;
  const rayA=sub(farA,ca),rayB=sub(farB,cb);
  const halfAngle=Math.atan2(Math.hypot(...cross(rayA,rayB)),dot(rayA,rayB))/2;
  const radiusLimit=Math.min(Math.hypot(...rayA),Math.hypot(...rayB))*Math.tan(halfAngle);
  return {corner:ca,farA,farB,u,v,halfAngle,radiusLimit};
}
