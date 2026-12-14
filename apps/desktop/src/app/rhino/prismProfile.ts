import type { CurveData } from "../../types/blueprint";
import type { ProfilePrismRequest } from "../../api/prismKernel";

export const profileHelp = "ExactExtrude 3 (m): select one unlocked, closed XY polyline at Z=0 in an otherwise empty model.";

/** Read only authored vertices. Closure may be explicit or conveyed by the
 * closed flag. No arc sampling, Z projection, welding or polygon repairs. */
export function profileRing(curve: CurveData | undefined, height: number, help = profileHelp) {
  if (!curve?.id || curve.bakeSource || curve.kind !== "Polyline" || !curve.closed ||
      !(height > 0) || !Number.isFinite(height) || curve.points.length < 3 || curve.points.length > 129)
    throw Error(help);
  const ring = curve.points.map(({x,y,z}): [number,number] => {
    if (z !== 0 || !Number.isFinite(x) || !Number.isFinite(y)) throw Error(help);
    return [x,y];
  });
  const last = ring[ring.length - 1]!;
  if (ring[0]![0] === last[0] && ring[0]![1] === last[1]) ring.pop();
  if (ring.length < 3 || ring.length > 128) throw Error(help);
  return ring;
}

export function profileRequest(curve: CurveData | undefined, height: number, shellId: string): ProfilePrismRequest {
  const ring=profileRing(curve,height);
  return { version:3, unit:"m", op:"createProfile", shellId, ring, height };
}

/** The v3 contract is a single ring with two triangulated caps and N quads. */
export function checkProfileMap(shell: string, faces: {faceId: string}[], ids: string[]) {
  const sides = faces.length - 2;
  const counts = new Map<string, number>();
  for (const id of ids) counts.set(id, (counts.get(id) ?? 0) + 1);
  const expected = ["z+", "z-", ...Array.from({length:sides}, (_, i) => "wall/" + i)];
  const declared = new Set(faces.map(f => f.faceId));
  if (sides < 3 || sides > 128 || counts.size !== faces.length ||
      !expected.every((role, i) => {
        const id = shell + "/face/" + role;
        return declared.has(id) && counts.get(id) === (i < 2 ? sides - 2 : 2);
      })) throw Error("Invalid profile face map.");
}
