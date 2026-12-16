import type { CurveData } from "../../types/blueprint";

type LineLength =
  | { kind: "preselect" | "unavailable" | "unsupported" }
  | { kind: "measured"; name: string; metres: number };

/** Only the current ordinary selection supplies geometry. Short-circuit
 * unselected or mixed input rather than asking for any scene objects. */
export function readPreselectedLineLength(
  selectedCurveIds: readonly string[], otherSelection: boolean,
  resolveSelectedCurves: () => readonly CurveData[],
): LineLength {
  if (otherSelection || selectedCurveIds.length !== 1 || !selectedCurveIds[0]) return { kind: "preselect" };
  const curves = resolveSelectedCurves();
  if (curves.length !== 1 || curves[0]?.id !== selectedCurveIds[0]) return { kind: "unavailable" };
  const curve = curves[0];
  if (curve.kind !== "Line" || curve.closed || curve.points.length !== 2) return { kind: "unsupported" };
  const [a, b] = curve.points;
  if (!a || !b || ![a.x, a.y, a.z, b.x, b.y, b.z].every(Number.isFinite)) return { kind: "unsupported" };
  const metres = Math.hypot(b.x - a.x, b.y - a.y, b.z - a.z);
  // Match the ordinary Line authoring threshold. Avoid reading tiny invalid
  // imports or unrepresentable endpoints as a successful zero measurement.
  return Number.isFinite(metres) && metres > 1e-12
    ? { kind: "measured", name: curve.name || "Line", metres }
    : { kind: "unsupported" };
}
