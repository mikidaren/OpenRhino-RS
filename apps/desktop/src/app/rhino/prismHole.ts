import type { CurveData } from "../../types/blueprint";
import type { PiercedPrismRequest, PiercedTopology } from "../../api/prismKernel";
import { profileRing } from "./prismProfile";

export const holeHelp = "ExactExtrude 0.2 Hole (m): select two closed XY polylines at Z=0 on one unlocked layer. One must lie strictly inside the other.";

export const holesHelp = "ExactExtrude 0.2 Holes (m): select three closed XY polylines at Z=0 on one unlocked layer. Two disjoint holes must lie strictly inside the outer ring.";

/** Strict containment implies strict bounds, but the converse is false.
 * The request owns layer and selection checks. Preserve ring order/winding;
 * only Rust can certify containment, mutual exclusion, and topology. */
function assignRings(profiles: readonly CurveData[], height: number, count:2|3, help:string) {
  if(profiles.length!==count || new Set(profiles.map(c=>c.id)).size!==count) throw Error(help);
  const rings=profiles.map(curve=>profileRing(curve,height,help));
  const bounds=rings.map(points=>{
    const x=points.map(p=>p[0]),y=points.map(p=>p[1]);
    return [Math.min(...x),Math.min(...y),-Math.max(...x),-Math.max(...y)];
  });
  const index=bounds.findIndex((box,i)=>bounds.every((other,j)=>
    i===j || box.every((v,k)=>v<other[k]!)));
  if(index<0) throw Error(help);
  return {outer:rings[index]!,innerRings:rings.filter((_,i)=>i!==index)};
}

export function holeRings(profiles: readonly CurveData[], height:number, help=holeHelp) {
  const {outer,innerRings}=assignRings(profiles,height,2,help);
  return {outer,inner:innerRings[0]!};
}

export function twoHoleRings(profiles: readonly CurveData[], height:number) {
  return assignRings(profiles,height,3,holesHelp);
}

export function holeRequest(profiles: readonly CurveData[], height: number, shellId: string): PiercedPrismRequest {
  return {version:4,unit:"m",op:"createPiercedProfile",shellId,height,...holeRings(profiles,height)};
}

/** Two single-hole caps each use N triangles; N quad walls use two each. */
export function checkHoleMap({shellId,faces}:PiercedTopology, ids:string[]) {
  const caps = [shellId+"/face/z+",shellId+"/face/z-"];
  const map = new Map(faces.map(f=>[f.faceId,f.loops]));
  const sizes = map.get(caps[0]!)?.map(l=>l.edgeIds.length);
  if (!sizes || sizes.length!==2 || sizes.some(n=>n<3 || n>128)) throw Error("Invalid cap loops.");
  const [outer, inner] = sizes as [number,number];
  const expected = new Map(caps.map(id=>[id,outer+inner]));
  for (let i=0;i<outer;i++) expected.set(shellId+"/face/wall/"+i,2);
  for (let i=0;i<inner;i++) expected.set(shellId+"/hole/face/wall/"+i,2);
  const invalid = () => { throw Error("Invalid pierced face map."); };
  if (map.size!==faces.length || map.size!==expected.size) invalid();
  for (const [id,loops] of map) {
    const lengths=caps.includes(id) ? sizes : [4];
    if (loops.length!==lengths.length || loops.some((l,i)=>l.edgeIds.length!==lengths[i])) invalid();
  }
  for (const id of ids) {
    const left=expected.get(id);
    if (!left || !map.has(id)) throw Error("Invalid pierced triangle ID.");
    expected.set(id,left-1);
  }
  if ([...expected.values()].some(Boolean)) invalid();
}
