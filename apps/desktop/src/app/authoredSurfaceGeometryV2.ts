// Translate only the existing typed profile/loft wire DTOs. Native Rust
// validates and constructs geometry; no BRep archives are created here.
import type {ExactPlanarProfileV2,ExactProfileInputV2,ExactProfileSegmentV2} from "./exactProfileV2";
type Cmd=Readonly<Record<string,unknown>>;
const xyz=([x,y,z]:readonly number[])=>({x:x===0?0:x,y:y===0?0:y,z:z===0?0:z});
function segment(s:ExactProfileSegmentV2){
  return s.type==="line"?{kind:"line",start:s.start,end:s.end}:
    {kind:"arc",center:s.center,radius:s.radius,start_angle:s.startAngle,sweep_angle:s.sweepAngle};
}
function profile(p:ExactPlanarProfileV2){
  return {frame:{origin:xyz(p.frame.origin),x_axis:xyz(p.frame.xAxis),y_axis:xyz(p.frame.yAxis),normal:xyz(p.frame.normal)},
    outer:p.outer.map(segment),holes:p.holes.map(h=>h.map(segment))};
}
export function authoredSurfaceGeometryV2(c:Cmd):Cmd{
  if(c.type==="planar_srf_profile"){
    const p=c.profile as ExactPlanarProfileV2;
    return {type:"planar_srf",id:p.bodyId,profile:profile(p)};
  }
  if(c.type==="extrude_profile"){
    const p=c.profile as ExactProfileInputV2;
    return {type:"extrude_profile",id:p.bodyId,profile:profile(p),displacement:xyz(p.displacement)};
  }
  if(c.type==="loft_sections_payload"){
    const l=c.loft as {bodyId:string;sections:{degree:number;knots:number[];controlPoints:{position:number[];weight:number}[]}[]};
    return {type:"loft_sections",id:l.bodyId,sections:l.sections.map(s=>({
      degree:s.degree,knots:s.knots,controls:s.controlPoints.map(cp=>[...cp.position,cp.weight]),
    }))};
  }
  return c;
}
