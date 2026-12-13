import { parseModelLength } from "../core/measurement";
import type { Pt } from "../core/geometry/math";
import { cplaneZAxis, type CPlaneState } from "../viewport/cplane";

/** Opt-in compatibility bridge. This is NOT Rhino's two-point Axis picker. */
export function parsePolarAxis(options:Record<string,string>, plane:CPlaneState) {
  const extra = Object.keys(options).find(k=>!["Count","Angle","Center"].includes(k) && !/^axis$/i.test(k));
  if (extra) return {error:"ArrayPolar: "+extra+" is unsupported. Copies rotate with the array; use Count, Center, Angle, Axis=CPlane or Axis=WorldZ."};
  const keys = Object.keys(options).filter(k=>/^axis$/i.test(k));
  if (keys.length>1) return {error:"Specify one polar axis."};
  const axis = keys.length ? options[keys[0]].toLowerCase() : "worldz";
  if (axis==="worldz") return {normal:undefined};
  if (axis!=="cplane") return {error:"ArrayPolar: use Axis=CPlane or Axis=WorldZ. Two-point Axis is unsupported."};
  const normal = cplaneZAxis(plane);
  return Math.abs(Math.hypot(...normal)-1)<1e-8 ? {normal} : {error:"ArrayPolar: invalid construction plane."};
}

/** Existing explicit world coordinates are metres. Suffixes override this per component. */
export function polarCenter(text:string):Pt|null {
  const parts=text.split(",").map(v=>parseModelLength(v,"m"));
  return parts.length===3 && parts.every(v=>v!==null) ? parts as Pt : null;
}

/** Rodrigues' orthonormal matrix; localOps applies this linear map about pivot. */
export function polarMatrix([x,y,z]:Pt,degrees:number):number[] {
  const r=degrees*Math.PI/180, c=Math.cos(r), s=Math.sin(r), t=1-c;
  return [
    c+x*x*t, x*y*t-z*s, x*z*t+y*s,
    y*x*t+z*s, c+y*y*t, y*z*t-x*s,
    z*x*t-y*s, z*y*t+x*s, c+z*z*t,
  ];
}
