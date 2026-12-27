import { parseModelLength } from "../core/measurement";
import { cplaneZAxis } from "../viewport/cplane";
import type { ExactPointContextV2 } from "./exactPointCommandV2";
import type { ExactInterpolationOptionsV2, ExactInterpolationTangentV2 } from "./exactSurfacePickToolV2";

const knots = [undefined,"uniform","chord","sqrt_chord"] as const;
const knotLabels = {uniform:"Uniform",chord:"Chord",sqrt_chord:"SqrtChrd"} as const;
const tangentLabel = (t?:ExactInterpolationTangentV2) => !t?"None":t.type==="chord"?"Chord":"Direction";

export const hasInterpCurveOptionsV2=(s:ExactInterpolationOptionsV2) => !!(s.knotStyle||s.startTangent||s.endTangent);

export function interpCurveLabelsV2(s:ExactInterpolationOptionsV2) {
  return {Knots:s.knotStyle?knotLabels[s.knotStyle]:"Default",
    StartTangent:tangentLabel(s.startTangent),EndTangent:tangentLabel(s.endTangent)};
}

/** Shared open InterpCrv launch/live options. Direction is a vector, so
 * the active plane's origin never enters its frame conversion. */
export function readInterpCurveOptionV2(raw:string, prior:ExactInterpolationOptionsV2, {plane,units}:ExactPointContextV2)
  :ExactInterpolationOptionsV2|null|undefined {
  const match=/^_?(knots|knotstyle|starttangent|endtangent)(?:\s*=\s*(.+))?$/i.exec(raw.trim());
  if(!match)return;
  const name=match[1].toLowerCase(), value=match[2]?.trim().replace(/^_/,"").toLowerCase();
  const next={...prior};
  if(name==="knots"||name==="knotstyle"){
    if(value===undefined)next.knotStyle=knots[(knots.indexOf(prior.knotStyle)+1)%knots.length];
    else if(value==="default")delete next.knotStyle;
    else if(value==="uniform"||value==="chord")next.knotStyle=value;
    else if(["sqrtchord","sqrtchrd","sqrt_chord"].includes(value))next.knotStyle="sqrt_chord";
    else return null;
    if(next.knotStyle===undefined)delete next.knotStyle;
    return next;
  }
  const key=name==="starttangent"?"startTangent":"endTangent";
  if(value==="none"||(value===undefined&&prior[key]?.type==="chord"))delete next[key];
  else if(value===undefined||value==="chord")next[key]={type:"chord"};
  else {
    const world=value.startsWith("w");
    const parts=value.slice(world?1:0).split(",");
    if(parts.length!==2&&parts.length!==3)return null;
    const [x,y,z=0]=parts.map(v=>parseModelLength(v,units));
    if(x===null||y===null||z===null)return null;
    const normal=cplaneZAxis(plane);
    const dir=world?[x,y,z]:plane.xAxis.map((a,i)=>a*x+plane.yAxis[i]*y+normal[i]*z);
    if(dir.some(v=>!Number.isFinite(v))||dir.every(v=>v===0))return null;
    next[key]={type:"direction",vector:{x:dir[0],y:dir[1],z:dir[2]}};
  }
  return next;
}
