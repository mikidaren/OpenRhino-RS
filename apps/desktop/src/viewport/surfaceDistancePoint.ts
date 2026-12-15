import type { Ray } from "three";
import type { Pt } from "../core/geometry/math";

/** Closest point on a unit model axis to a camera ray. Near end-on/behind-eye
 * conditions don't define a mouse distance; let callers keep typed input. */
export function surfaceDistancePoint(base: Pt, axis: Pt, ray: Ray, snap = 0): Pt | null {
  const direction = ray.direction;
  const along = direction.x*axis[0]+direction.y*axis[1]+direction.z*axis[2];
  const denom = 1 - along*along;
  if (!(denom>=1e-6)) return null;
  const x=ray.origin.x-base[0],y=ray.origin.y-base[1],z=ray.origin.z-base[2];
  const projection=x*direction.x+y*direction.y+z*direction.z;
  let height=(x*axis[0]+y*axis[1]+z*axis[2]-along*projection)/denom;
  if (!(height*along-projection>1e-8*Math.max(1,Math.hypot(x,y,z)))) return null;
  if(snap>0&&Number.isFinite(snap))height=Math.round(height/snap)*snap;
  const point: Pt=[base[0]+axis[0]*height,base[1]+axis[1]*height,base[2]+axis[2]*height];
  return point.every(Number.isFinite)?point:null;
}
