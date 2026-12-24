import type { ExactAuthoringLeaseV2 } from "./exactAuthoringV2";
import { cplaneZAxis, dotPt, projectToCPlane, type CPlaneState } from "../viewport/cplane";

type World = readonly [number, number, number];
export type ExactContourViewportFrameV2 = Readonly<{origin:World; xAxis:World; yAxis:World; normal:World}>;
const PLANE_TOLERANCE_METRES = 1e-6;
const BASIS_TOLERANCE = 1e-12;

const finite = (v:World) => Number.isFinite(v[0]) && Number.isFinite(v[1]) && Number.isFinite(v[2]);
const sameCoordinates = (a:World, b:World) => a[0]===b[0] && a[1]===b[1] && a[2]===b[2];

/**
 * Convert a frozen-CPlane ray result only after verifying the live renderer
 * chart and both world witnesses. The caller owns the supported viewport and
 * perspective-ray policy. A snap from another plane must never become an
 * on-plane profile segment by flattening its world coordinates here.
 */
export function exactContourViewportHitV2(
  lease:ExactAuthoringLeaseV2, frame:ExactContourViewportFrameV2,
  rendererFrame:CPlaneState|null|undefined, point:World, snap?:Readonly<{point:World}>|null,
) {
  if (!rendererFrame || !lease.documentId.trim() || !Number.isSafeInteger(lease.revision) || lease.revision<0) return;
  const {origin,xAxis,yAxis}=rendererFrame;
  if (!finite(origin)||!finite(xAxis)||!finite(yAxis)||
      Math.abs(Math.hypot(...xAxis)-1)>BASIS_TOLERANCE || Math.abs(Math.hypot(...yAxis)-1)>BASIS_TOLERANCE ||
      Math.abs(dotPt(xAxis,yAxis))>BASIS_TOLERANCE) return;
  const normal=cplaneZAxis(rendererFrame);
  if (!sameCoordinates(frame.origin,origin)||!sameCoordinates(frame.xAxis,xAxis)||
      !sameCoordinates(frame.yAxis,yAxis)||!sameCoordinates(frame.normal,normal)) return;

  const onPlane = (p:World) => finite(p) &&
    Math.abs(dotPt([p[0]-origin[0],p[1]-origin[1],p[2]-origin[2]],normal))<=PLANE_TOLERANCE_METRES;
  if (!onPlane(point)||(snap && !onPlane(snap.point))) return;
  const {u,v}=projectToCPlane(rendererFrame,[...point]);
  if (!Number.isFinite(u)||!Number.isFinite(v)) return;
  return {lease,frame,uv:[u,v] as const};
}
