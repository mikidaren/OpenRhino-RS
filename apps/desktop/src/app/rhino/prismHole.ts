import type { CurveData } from "../../types/blueprint";
import type { PiercedPrismRequest, PiercedTopology } from "../../api/prismKernel";
import { profileRing } from "./prismProfile";

export const holeHelp = "ExactExtrude 0.2 Hole (m): select two closed XY polylines at Z=0 on one unlocked layer. One must lie strictly inside the other.";

/** Strict containment implies strict bounds, but the converse is false.
 * Use the bounds only to assign roles; Rust must certify both rings together. */
export function holeRings(profiles: readonly CurveData[], height: number) {
  if (profiles.length !== 2 || profiles[0]!.id === profiles[1]!.id) throw Error(holeHelp);
  const a = profileRing(profiles[0], height, holeHelp);
  const b = profileRing(profiles[1], height, holeHelp);
  function bounds(points: [number,number][]) {
    const x=points.map(p=>p[0]), y=points.map(p=>p[1]);
    return [Math.min(...x), Math.min(...y), -Math.max(...x), -Math.max(...y)];
  }
  const ba=bounds(a), bb=bounds(b);
  const aOuter=ba.every((v,i)=>v<bb[i]!);
  if (!aOuter && !bb.every((v,i)=>v<ba[i]!)) throw Error(holeHelp);
  return {outer:aOuter?a:b,inner:aOuter?b:a};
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
