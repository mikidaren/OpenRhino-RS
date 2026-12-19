import type { CurveData, Vec3 } from "../../types/blueprint";

const finitePoint = ({x,y,z}: Vec3) => Number.isFinite(x) && Number.isFinite(y) && Number.isFinite(z);

const gap = (p: Vec3, q: Vec3) => Math.hypot(p.x - q.x, p.y - q.y, p.z - q.z);

function eligible(c: CurveData) {
  const p = c.points;
  return c.id && !c.closed && !c.bakeSource &&
    (c.kind === "Line" ? p.length === 2 : c.kind === "Polyline" && p.length >= 2) &&
    p.every((v, i) => finitePoint(v) && (!i || gap(v,p[i-1]) > 0)) &&
    gap(p[0],p[p.length-1]) > 0;
}

/** Only coincident endpoints. Keep the first selected curve's direction and identity. */
export function joinOpenLines(scene: CurveData[], selected: CurveData[], ids: string[]) {
  const a = selected.find(c => c.id === ids[0]), b = selected.find(c => c.id === ids[1]);
  if (!a || !b || ids.length !== 2 || selected.length !== 2 || !eligible(a) || !eligible(b) || a.id === b.id ||
      scene.filter(c => c.id === a.id || c.id === b.id).length !== 2 ||
      !scene.includes(a) || !scene.includes(b)) return { status:"unsupported" } as const;
  const left = a.points, right = b.points;
  const pairs = [0,left.length-1].flatMap(i =>
    [0,right.length-1].map(j => ({ i,j,d:gap(left[i],right[j]) })));
  const hits = pairs.filter(p => p.d === 0);
  if (!hits.length) return { status:"gap", distance:Math.min(...pairs.map(p => p.d)) } as const;
  if (hits.length !== 1) return { status:"unsupported" } as const;
  const {i,j} = hits[0];
  const oriented = (i === 0) === (j === 0) ? right.slice().reverse() : right;
  const points = i === 0 ? oriented.slice(0,-1).concat(left) : left.concat(oriented.slice(1));
  const joined: CurveData = { ...a, kind:"Polyline", points };
  return { status:"ok", id:a.id!, curves:scene.filter(c => c !== b).map(c => c === a ? joined : c) } as const;
}

type ExplodedSegment = CurveData & { id: string };
const isPolyline = (kind: CurveData["kind"]) =>
  kind === "Polyline" || kind === "Rectangle" || kind === "Polygon";
const same = (a: Vec3, b: Vec3) => a.x === b.x && a.y === b.y && a.z === b.z;

/** Stage an entire selection before assigning any line IDs or changing the document. */
export function stageExplodedCurves(
  curves: readonly CurveData[],
  usedIds: Iterable<string | undefined>,
  nextId: () => string,
  lineName: () => string,
  activeLayer: string,
): ExplodedSegment[] | null {
  if (!curves.length) return null;
  const plans = curves.map(curve => {
    if (!isPolyline(curve.kind)) return null;
    const src = curve.points;
    const points = curve.closed && src.length > 1 && same(src[0]!, src[src.length - 1]!)
      ? src.slice(0, -1) : src;
    if (points.length < (curve.closed ? 3 : 2) ||
        !points.every(finitePoint) ||
        new Set(points.map(p => JSON.stringify([p.x, p.y, p.z]))).size !== points.length) return null;
    return { curve, points };
  });
  if (!plans.every(plan => plan !== null)) return null;
  const used = new Set(usedIds);
  const segments: ExplodedSegment[] = [];
  for (const { curve, points } of plans) {
    const count = curve.closed ? points.length : points.length - 1;
    for (let i = 0; i < count; i += 1) {
      const base = nextId();
      let id = base;
      for (let suffix = 1; used.has(id); suffix += 1) id = `${base}_${suffix}`;
      used.add(id);
      segments.push({
        id, points: [{ ...points[i]! }, { ...points[(i + 1) % points.length]! }],
        closed: false, kind: "Line", name: lineName(),
        layer: curve.layer || activeLayer, color: curve.color || [61, 211, 245],
      });
    }
  }
  return segments;
}

/** A resolved leaf must match the single requested curve, not scene order. */
function soleCurveId(ids: readonly string[], otherSelected: boolean): string | undefined {
  return !otherSelected && ids.length === 1 ? ids[0] || undefined : undefined;
}
function resolveSoleCurve<T extends { id?: string }>(id: string, resolved: readonly T[]): T | undefined {
  return resolved.length === 1 && resolved[0]?.id === id ? resolved[0] : undefined;
}

// A single-profile manipulator must never silently extrude the first
// object in scene order. Check raw selection as well as eligible records.
export function singleExtrudeProfile<T extends { id?: string }>(
  curves: readonly string[], meshes: readonly string[], eligible: readonly T[],
): T | undefined {
  const id = soleCurveId(curves, meshes.length !== 0);
  return id === undefined ? undefined : resolveSoleCurve(id, eligible);
}

type LineLength =
  | { kind: "preselect" | "unavailable" | "unsupported" }
  | { kind: "measured"; name: string; metres: number };

/** Only the current ordinary selection supplies geometry. Short-circuit
 * unselected or mixed input rather than asking for any scene objects. */
export function readPreselectedLineLength(
  selectedCurveIds: readonly string[], otherSelection: boolean,
  resolveSelectedCurves: () => readonly CurveData[],
): LineLength {
  const id = soleCurveId(selectedCurveIds, otherSelection);
  if (id === undefined) return { kind: "preselect" };
  const curve = resolveSoleCurve(id, resolveSelectedCurves());
  if (!curve) return { kind: "unavailable" };
  if (curve.kind !== "Line" || curve.closed || curve.points.length !== 2) return { kind: "unsupported" };
  const [a, b] = curve.points;
  if (!a || !b || !finitePoint(a) || !finitePoint(b)) return { kind: "unsupported" };
  const metres = Math.hypot(b.x - a.x, b.y - a.y, b.z - a.z);
  // Match the ordinary Line authoring threshold. Avoid reading tiny invalid
  // imports or unrepresentable endpoints as a successful zero measurement.
  return Number.isFinite(metres) && metres > 1e-12
    ? { kind: "measured", name: curve.name || "Line", metres }
    : { kind: "unsupported" };
}
