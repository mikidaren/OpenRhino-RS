import type {CanonicalPlane} from "../../api/canonicalKernel";
import type {CurveData} from "../../types/blueprint";
import {crossPt,type CPlanePt,type CPlaneState} from "../../viewport/cplane";

export const cplaneHelp="ExactExtrude 0.2 CPlane [Hole|Holes] (m): select only 1–3 closed polylines on the current construction plane. Thickness follows its positive normal.";

// World XYZ stays untouched. A containing ring must enclose the others'
// world bounds, including a possible constant axis. Only Rust certifies
// the frame, coplanarity, topology, actual containment and clearance.
export function cplaneProfile(profiles:readonly CurveData[],height:number,plane?:CPlaneState) {
  if(!plane || !(height>0) || !Number.isFinite(height) || profiles.length<1 || profiles.length>3 ||
      new Set(profiles.map(c=>c.id)).size!==profiles.length) throw Error(cplaneHelp);
  const vector=([x,y,z]:CPlanePt)=>{
    if(![x,y,z].every(Number.isFinite)) throw Error(cplaneHelp);
    return {x,y,z};
  };
  const placement:CanonicalPlane={origin:vector(plane.origin),x_axis:vector(plane.xAxis),
    y_axis:vector(plane.yAxis),normal:vector(crossPt(plane.xAxis,plane.yAxis))};
  const rings=profiles.map(curve=>{
    if(!curve.id || curve.bakeSource || curve.kind!=="Polyline" || curve.closed!==true ||
        curve.points.length<3 || curve.points.length>129) throw Error(cplaneHelp);
    const points=curve.points.map(({x,y,z}):CPlanePt=>{
      if(![x,y,z].every(Number.isFinite)) throw Error(cplaneHelp);
      return [x,y,z];
    });
    const first=points[0]!,last=points[points.length-1]!;
    if(first.some((n,i)=>n!==last[i])) points.push(first);
    if(points.length<4 || points.length>129) throw Error(cplaneHelp);
    return points;
  });
  const bounds=rings.map(ring=>[0,1,2].flatMap(i=>{
    const values=ring.map(p=>p[i]!);
    return [Math.min(...values),-Math.max(...values)];
  }));
  const candidates=bounds.filter(b=>bounds.every(other=>b.every((v,i)=>v<=other[i]!)));
  if(candidates.length!==1) throw Error(cplaneHelp);
  const index=bounds.indexOf(candidates[0]!);
  return {placement,outer:rings[index]!,innerRings:rings.filter((_,i)=>i!==index)};
}
