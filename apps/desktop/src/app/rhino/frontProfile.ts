import type {CurveData} from "../../types/blueprint";
import type {CanonicalPlane} from "../../api/canonicalKernel";
import {WORLD_FRONT_CPLANE,cplaneZAxis,cplanePointToWorld,projectToCPlane,type CPlanePt} from "../../viewport/cplane";
import {holeRings} from "./prismHole";

export const frontHelp="ExactExtrude 0.2 Front Hole (m): select two closed polylines on one layer at constant world Y. Thickness extends toward −Y.";

// Coordinate adapter only. No camera-derived frame, snapping or plane fitting.
// Both contours share one origin and must round-trip without dropping a coordinate.
export function frontProfile(curves:readonly CurveData[],height:number){
  const y=curves[0]?.points[0]?.y;
  if(height!==0.2 || curves.length!==2 || y===undefined || !Number.isFinite(y) ||
     curves.some(c=>c.points.length<3 || c.points.length>129)) throw Error(frontHelp);
  const points=curves.flatMap(c=>c.points);
  const origin:CPlanePt=[Math.min(...points.map(p=>p.x)),y,Math.min(...points.map(p=>p.z))];
  const frame={...WORLD_FRONT_CPLANE,origin};
  const local=curves.map(c=>({...c,points:c.points.map(p=>{
    if(p.y!==y) throw Error(frontHelp);
    const world:CPlanePt=[p.x,p.y,p.z];
    const {u,v}=projectToCPlane(frame,world);
    if(cplanePointToWorld(frame,u,v).some((n,i)=>n!==world[i])) throw Error(frontHelp);
    return {x:u,y:v,z:0};
  })}));
  const vec=([x,y,z]:CPlanePt)=>({x,y,z});
  const placement:CanonicalPlane={origin:vec(origin),x_axis:vec(frame.xAxis),y_axis:vec(frame.yAxis),normal:vec(cplaneZAxis(frame))};
  return {...holeRings(local,height,frontHelp),placement};
}
