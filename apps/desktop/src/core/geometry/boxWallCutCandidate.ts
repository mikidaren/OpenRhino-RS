import type { CurveData, TriMeshData } from "../../types/blueprint";
import { boxWallOpening } from "./boxWallOpening";
import { type Pt, toPt } from "./math";

export interface BoxWallCutRequest {
  action: "cut";
  /** Signed world-space displacement from the original curve, in model metres. */
  displacement: Pt;
  outline: CurveData;
  outlineEditable: boolean;
  /** All possible swept targets, BEFORE excluding locked/unsupported objects. */
  targets: readonly { wall: TriMeshData; editable: boolean }[];
}

/**
 * Dedicated subtractive handle only. Host must establish a complete target set
 * and recheck committed identity, visibility, locks and selection on release.
 * No implicit conversion of ordinary translations or extrusions into cuts.
 */
export function boxWallCutCandidate(request: BoxWallCutRequest): TriMeshData | null {
  const { action, displacement: delta, outline, outlineEditable, targets } = request;
  if (action !== "cut" || outlineEditable !== true || targets.length !== 1 ||
      targets[0].editable !== true || delta.length !== 3 || !delta.every(Number.isFinite) ||
      delta[2] !== 0 || (delta[0] === 0) === (delta[1] === 0)) return null;

  const axis = delta[0] === 0 ? 1 : 0;
  if (outline.points.length !== 4 && outline.points.length !== 5) return null;
  const side = toPt(outline.points[0])[axis];
  if (outline.points.some(p => toPt(p)[axis] !== side)) return null;

  // Require every wall vertex in the signed sweep, including the back face.
  // Compare local differences, not a rounded world-space endpoint.
  const { wall } = targets[0];
  const distance = delta[axis];
  if (wall.positions.length > 36 || !wall.positions.every(p => {
    const depth = p[axis] - side;
    return distance > 0 ? depth >= 0 && depth <= distance : depth <= 0 && depth >= distance;
  })) return null;
  return boxWallOpening(wall, outline);
}
