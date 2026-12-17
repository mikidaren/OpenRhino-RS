import { formatCoordinateTriple, formatMeasurement, parseModelLength } from "../core/measurement";
import type { RhinoUnitSystem } from "../types/blueprint";

type Point = [number,number,number];

export function distanceReport(from: Point, to: Point, length: number, units: RhinoUnitSystem): string {
  return `Distance: ${formatMeasurement(length, 1, units)} — ${formatCoordinateTriple(from, units)} → ${formatCoordinateTriple(to, units)}`;
}

/** Explicit XYZ use the same internal metres as command point input.
 * Unit suffixes are allowed, but all six coordinates must be present. */
export function explicitDistance(raw:string):{from:Point;to:Point;length:number}|null {
  const tokens=raw.trim().replace(/\s*([=,])\s*/g,"$1").split(/\s+/);
  if(tokens.length!==2) return null;
  const points=new Map<string,Point>();
  for(const token of tokens) {
    const match=/^(from|to)=(.*)$/i.exec(token);
    if(!match) return null;
    const key=match[1].toLowerCase(), xyz=match[2].split(",").map(s=>parseModelLength(s));
    if(points.has(key) || xyz.length!==3 || xyz.some(v=>v===null)) return null;
    points.set(key,xyz as Point);
  }
  const from=points.get("from"), to=points.get("to");
  if(!from || !to) return null;
  const length=Math.hypot(to[0]-from[0],to[1]-from[1],to[2]-from[2]);
  return Number.isFinite(length)?{from,to,length}:null;
}
