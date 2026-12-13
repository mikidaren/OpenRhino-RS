import { cloneSubDCage, type SubDCage } from "./subd";
import { planarFillDomain } from "./subdFillTriangulated";

type XY = [number,number];
type Edge = readonly [number,number];
type Result = {ok:true; cage:SubDCage; faceIds:number[]; centerId:number} | {ok:false;error:string};
const turn=(a:XY,b:XY,p:XY)=>(b[0]-a[0])*(p[1]-a[1])-(b[1]-a[1])*(p[0]-a[0]);
const margin = 1e-12; // on normalized planar coordinates
const seesAll = (rim:XY[],p:XY) => rim.every((a,i)=>turn(a,rim[(i+1)%rim.length]!,p)>margin);

/** The visibility kernel of a simple CCW polygon is the intersection of
 * the inward half-planes of all directed boundary edges. A generic center
 * (even the polygon's area centroid) may be outside this intersection. */
function visibleCenter(rim:XY[]):XY | null {
  const average = (points:XY[]):XY => [
    points.reduce((sum,p)=>sum+p[0],0)/points.length,
    points.reduce((sum,p)=>sum+p[1],0)/points.length,
  ];
  const mean=average(rim);
  if (seesAll(rim,mean)) return mean;
  // The normalized projected rim fits in [-1,1]^2.
  let kernel:XY[]=[[-2,-2],[2,-2],[2,2],[-2,2]];
  for (let i=0;i<rim.length;i++) {
    const a=rim[i]!, b=rim[(i+1)%rim.length]!;
    const next:XY[]=[];
    for (let j=0;j<kernel.length;j++) {
      const p=kernel[j]!, q=kernel[(j+1)%kernel.length]!;
      const u=turn(a,b,p),v=turn(a,b,q);
      if (u>=0) next.push(p);
      if ((u<0 && v>0) || (u>0 && v<0)) {
        const t=u/(u-v);
        next.push([p[0]+t*(q[0]-p[0]),p[1]+t*(q[1]-p[1])]);
      }
    }
    if (next.length<3) return null;
    kernel=next;
  }
  const center=average(kernel);
  return seesAll(rim,center)?center:null;
}

/** Rhino 9 Fill / TriangleFan: one shared added control point; never fall
 * back to Triangulated or omit an edge when no safe common point exists.
 * https://docs.mcneel.com/rhino/9/help/en-us/commands/fill.htm */
export function fillSubDTriangleFan(cage:SubDCage, edges:readonly Edge[]):Result {
  const domain=planarFillDomain(cage,edges);
  if (!domain.ok) return domain;
  const {rim,points,lift,flatten}=domain;
  const candidate=visibleCenter(points);
  const center=candidate && lift(candidate);
  // Recheck after rounding into model coordinates at the actual model scale.
  if (!center || !center.every(Number.isFinite) || !seesAll(points,flatten(center))) {
    return {ok:false,error:"TriangleFan needs a point with a clear view of every boundary edge. Use Triangulated instead."};
  }
  const out=cloneSubDCage(cage);
  const centerId=out.vertices.push(center)-1;
  const faceIds=rim.map((a,i)=>out.faces.push([a,rim[(i+1)%rim.length]!,centerId])-1);
  return {ok:true,cage:out,faceIds,centerId};
}
