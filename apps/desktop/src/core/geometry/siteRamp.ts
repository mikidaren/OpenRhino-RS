import type { CurveData } from "../../types/blueprint";
import { emptyMeshData, type Pt } from "./math";
import { addEdge, addQuad } from "./meshBuilders";
import { cleanSiteRing } from "./siteGrading";

/** Index of the picked segment in the original, unsorted landing polyline. */
export type LandingEdge = { boundary: Pick<CurveData,"kind" | "closed" | "points">; edge: number };
const TOL = 1e-8; // metres; retain the supplied coordinates, never snap the landings

function endpoints({ boundary, edge }: LandingEdge) {
  if (!boundary.closed || boundary.kind !== "Polyline") throw new Error("Pick a closed landing polyline");
  const points = boundary.points.map(({x,y,z}): Pt => [x,y,z]);
  // Validate with the same site rules. The normalized ring may reverse winding,
  // so keep the chosen segment, but orient it in the normalized direction.
  const ring = cleanSiteRing(points,"Landing");
  const count = ring.length;
  if (!Number.isInteger(edge) || edge < 0 || edge >= count) throw new Error("Invalid landing edge index");
  const reversed = ring[0][0] !== points[0][0] || ring[0][1] !== points[0][1];
  const i = reversed ? (2*count - 2 - edge) % count : edge;
  return [ring[i], ring[(i + 1) % count]];
}

/**
 * A straight, constant-width walking surface between two landing edges.
 * Input XYZ in model metres. Slopes are signed rise/run ratios; cross slope
 * reads left to right facing the destination. No curb cutting, earthworks,
 * clearance or regulatory checks. The caller owns the resulting mesh ID.
 */
export function buildSiteRamp(start: LandingEdge, end: LandingEdge) {
  const [p,q] = endpoints(start), [r,s] = endpoints(end);
  const dx = ((r[0]-p[0]) + (s[0]-q[0])) / 2;
  const dy = ((r[1]-p[1]) + (s[1]-q[1])) / 2;
  const run = Math.hypot(dx,dy);
  if (!(run > TOL) || !Number.isFinite(run)) throw new Error("A ramp requires a nonzero plan run");
  const ux = dx/run, uy = dy/run;
  function orient(a: Pt, b: Pt, startEdge: boolean): [Pt,Pt] {
    const x = b[0]-a[0], y = b[1]-a[1];
    if (Math.abs(x*ux+y*uy) > TOL) throw new Error("Landing edges must be square to the ramp run");
    // CCW boundaries have their landing interior on the left.
    if ((x*uy-y*ux > 0) === startEdge) throw new Error("Pick facing landing edges");
    return startEdge ? [b,a] : [a,b];
  }
  const width = Math.hypot(q[0]-p[0],q[1]-p[1]);
  if (width <= TOL || Math.abs(Math.hypot(s[0]-r[0],s[1]-r[1])-width) > TOL) {
    throw new Error("Landing edges must have the same nonzero width");
  }
  const [a,b] = orient(p,q,true), [d,c] = orient(r,s,false);
  const rise = d[2]-a[2], crossFall = b[2]-a[2];
  if (Math.abs((c[2]-d[2])-crossFall) > TOL) throw new Error("Landing cross slopes conflict");
  const mesh = emptyMeshData("Site ramp");
  mesh.layer = "Site";
  addQuad(mesh,a,b,c,d);
  if (mesh.indices.length !== 6) throw new Error("Degenerate ramp surface");
  addEdge(mesh,a,b); addEdge(mesh,b,c); addEdge(mesh,c,d); addEdge(mesh,d,a);
  return { mesh, width, run, rise, slope:rise/run, crossSlope:crossFall/width };
}
