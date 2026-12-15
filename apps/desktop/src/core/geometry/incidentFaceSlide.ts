import { crossPt, dotPt, lengthPt, scalePt, subPt, type Pt } from "./math";

/**
 * For an incident triangle with one moving corner (or a moving opposite
 * edge, expressed as opposite apex motion), a planar slide changes its
 * signed altitude linearly. Return the first unsafe signed distance. This
 * certifies only that local collapse/fold, not general mesh intersections.
 */
export function incidentFaceSlideLimit(apex: Pt, a: Pt, b: Pt, motion: Pt): number | undefined {
  const eps = 64 * Number.EPSILON * Math.max(1, ...[apex,a,b].flat().map(Math.abs));
  const base = subPt(b,a), length = lengthPt(base);
  if (!(length > eps) || !Number.isFinite(length)) throw new Error("Cannot extend an adjoining face with a degenerate edge.");
  const along = scalePt(base, 1/length);
  const area = crossPt(along, subPt(apex,a)), height = lengthPt(area);
  if (!(height > eps) || !Number.isFinite(height)) throw new Error("Cannot extend an adjoining face with a degenerate triangle.");

  const normal = scalePt(area, 1/height);
  // A reliably out-of-plane apex cannot hit this fixed opposite edge.
  if (Math.abs(dotPt(normal,motion)) > eps/Math.min(height,length)) return;
  const slope = dotPt(normal,crossPt(along,motion));
  // Do not create a zero or near-zero triangle even at the exact limit.
  if (slope !== 0) return -(height-eps)/slope;
}
