import { formatCoordinateTriple, formatMeasurement, parseModelLength } from "../core/measurement";
import type { RhinoUnitSystem } from "../types/blueprint";

type Point = [number,number,number];

export function distanceReport(from: Point, to: Point, length: number, units: RhinoUnitSystem): string {
  return `Distance: ${formatMeasurement(length, 1, units)} — ${formatCoordinateTriple(from, units)} → ${formatCoordinateTriple(to, units)}`;
}

/** Named Distance endpoints are absolute world XYZ. The caller may provide document units for native named input; legacy defaults to metres. */
function explicitWorldEndpoints(raw:string,units:RhinoUnitSystem="m"):{from:Point;to:Point}|null {
  if (typeof raw !== "string") return null;
  const tokens=raw.trim().replace(/\s*([=,])\s*/g,"$1").split(/\s+/);
  if(tokens.length!==2) return null;
  const points=new Map<string,Point>();
  for(const token of tokens) {
    const match=/^(from|to)=(.*)$/i.exec(token);
    if(!match) return null;
    const key=match[1].toLowerCase(), xyz=match[2].split(",").map(s=>parseModelLength(s,units));
    if(points.has(key) || xyz.length!==3 || xyz.some(v=>v===null)) return null;
    points.set(key,xyz as Point);
  }
  const from=points.get("from"), to=points.get("to");
  return from&&to?{from,to}:null;
}

/** Exact documents forward authored points to the current Rust session.
 * Not a CPlane mapper, viewport pick interpreter, or distance calculation. */
export function exactDistanceInputV2(raw:string,units:RhinoUnitSystem="m") {
  const points=explicitWorldEndpoints(raw,units);
  if(!points)return null;
  const world=([x,y,z]:Point)=>Object.freeze({x,y,z});
  return Object.freeze({kind:"distance" as const,start:world(points.from),end:world(points.to)});
}

export function explicitDistance(raw:string,units:RhinoUnitSystem="m"): {from:Point;to:Point;length:number}|null {
  const points=explicitWorldEndpoints(raw,units);
  if(!points)return null;
  const {from,to}=points;
  const length=Math.hypot(to[0]-from[0],to[1]-from[1],to[2]-from[2]);
  return Number.isFinite(length)?{from,to,length}:null;
}
