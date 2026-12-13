import {
  cplanePointToWorld, cplaneZAxis, crossPt, dotPt, isCPlaneState, normalizeCPlane, projectToCPlane,
  type CPlanePt as Pt, type CPlaneState,
} from "../viewport/cplane";

/** Rotate into a right-handed frame for the orthographic mesh solver.
 * Parallel lines depend only on the normal. Rebase near the first target
 * vertex, not a potentially distant drafting origin. */
export function projectFrame(plane: CPlaneState | null, origin: Pt | undefined) {
  if (!isCPlaneState(plane) || !origin?.every(Number.isFinite)) return null;
  const lx = Math.hypot(...plane.xAxis), ly = Math.hypot(...plane.yAxis);
  const normal = crossPt(plane.xAxis, plane.yAxis);
  const ln = Math.hypot(...normal);
  // Reject a singular or numerically unstable basis before normalizeCPlane's
  // display fallback can substitute an arbitrary axis.
  if (![lx, ly, ln].every(n => Number.isFinite(n) && n > 1e-12) ||
      ln / lx <= 1e-12 || ln / lx / ly < 1e-8) return null;
  const cp = normalizeCPlane({ ...plane, origin });
  const z = cplaneZAxis(cp);
  if (Math.abs(dotPt(cp.xAxis, cp.yAxis)) > 1e-10 || dotPt(z, normal) / ln < 1 - 1e-10) return null;
  function local(p: Pt): Pt {
    const {u,v} = projectToCPlane(cp, p);
    return [u,v,dotPt(z,[p[0]-cp.origin[0],p[1]-cp.origin[1],p[2]-cp.origin[2]])];
  }
  function world([u,v,h]: Pt): Pt {
    const a = cplanePointToWorld(cp,u,v);
    return [a[0]+h*z[0],a[1]+h*z[1],a[2]+h*z[2]];
  }
  return {local, world};
}
