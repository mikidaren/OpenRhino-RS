import type { CurveData } from "../../types/blueprint";
import { crossPt, dotPt, scalePt, subPt, toPt, type Pt } from "../../core/geometry/math";
import { fitCircularSamples } from "../../rhino/circularSamples";

type Diameter =
  | { kind: "preselect" | "unavailable" | "unsupported" }
  | { kind: "measured"; name: string; metres: number };

/** Closed and concyclic alone are insufficient: a partial arc or a star can
 * be tagged Circle. Require one winding with ordered nearby samples. */
function oneCircularLoop(rays: Pt[], normal: Pt): boolean {
  const angularTolerance = 1e-7;
  let total = 0;
  let direction = 0;
  for (let i = 0; i < rays.length; i += 1) {
    const a = rays[i]!, b = rays[(i + 1) % rays.length]!;
    const delta = Math.atan2(dotPt(normal, crossPt(a, b)), dotPt(a, b));
    if (!(Math.abs(delta) > angularTolerance && Math.abs(delta) <= Math.PI / 2 + angularTolerance)) return false;
    const step = Math.sign(delta);
    if (direction !== 0 && direction !== step) return false;
    direction = step;
    total += delta;
  }
  return Math.abs(Math.abs(total) - 2 * Math.PI) <= angularTolerance;
}

/** A report from a fit of the current model samples, not source-native curve
 * provenance. Neither a last curve nor a bounding mesh is a substitute. */
export function readPreselectedCircleDiameter(
  selectedCurveIds: readonly string[], otherSelection: boolean,
  resolveSelectedCurves: () => readonly CurveData[],
): Diameter {
  if (otherSelection || selectedCurveIds.length !== 1 || !selectedCurveIds[0]) return { kind: "preselect" };
  const curves = resolveSelectedCurves();
  if (curves.length !== 1 || curves[0]?.id !== selectedCurveIds[0]) return { kind: "unavailable" };
  const curve = curves[0];
  if (curve.kind !== "Circle" || !curve.closed || curve.points.length > 2049) return { kind: "unsupported" };
  const points = curve.points.map(toPt);
  if (points.length > 1 && points[points.length - 1]!.every((v, axis) => v === points[0]![axis])) points.pop();
  if (points.length < 4) return { kind: "unsupported" };
  const fit = fitCircularSamples(points);
  if (!fit) return { kind: "unsupported" };
  const rays = points.map(p => subPt(scalePt(subPt(p, fit.origin), 1 / fit.scale), fit.center));
  if (!oneCircularLoop(rays, fit.normal)) return { kind: "unsupported" };
  const metres = fit.radius * fit.scale * 2;
  return Number.isFinite(metres) && metres > 0
    ? { kind: "measured", name: curve.name || "Circle", metres }
    : { kind: "unsupported" };
}
