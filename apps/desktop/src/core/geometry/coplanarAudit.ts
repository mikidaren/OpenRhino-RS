/**
 * Offline diagnostic for visible, axis-aligned mesh surfaces (including near
 * planes within explicit metre tolerances). Does not mutate or repair meshes.
 * Area sums triangle-pair intersections; duplicate triangles can count twice.
 * A match is a rendering-risk lead, not proof of an invalid solid or a reason
 * to remove a surface. Boundary contact and untested oblique faces are separate.
 */
type Axis = 0 | 1 | 2;
type XY = [number, number];

export interface AuditMesh {
  readonly id: string;
  readonly layer?: string;
  readonly positions: ReadonlyArray<readonly number[]>;
  readonly indices: readonly number[];
}

export interface CoplanarAuditOptions {
  readonly hiddenMeshIds?: ReadonlySet<string>;
  readonly crossLayerOnly?: boolean;
  readonly planeToleranceM?: number;
  readonly minAreaM2?: number;
  readonly maxComparisons?: number;
}

export interface CoplanarMeshOverlap {
  readonly meshA: string;
  readonly meshB: string;
  readonly axis: Axis;
  readonly depthRangeM: readonly [number, number];
  readonly maxPlaneSeparationM: number;
  readonly trianglePairs: number;
  readonly areaM2: number;
}

export interface CoplanarMeshAudit {
  readonly completed: boolean;
  readonly comparisons: number;
  readonly hiddenMeshes: number;
  readonly examinedTriangles: number;
  readonly unsupportedTriangles: number;
  readonly invalidTriangles: number;
  readonly overlaps: readonly CoplanarMeshOverlap[];
}

interface Triangle {
  owner: AuditMesh;
  depth: number;
  points: XY[];
  lo: XY;
  hi: XY;
}

const span = (a: XY, b: XY, p: XY) =>
  (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);

// Both polygons use a nearby common origin. This avoids cancellation from
// large survey coordinates and keeps vertex order independent of winding.
function intersectionArea(a: Triangle, b: Triangle): number {
  const offset = a.points[0];
  const local = ([x, y]: XY): XY => [x - offset[0], y - offset[1]];
  const mask = b.points.map(local);
  const winding = Math.sign(span(mask[0], mask[1], mask[2]));
  let polygon = a.points.map(local);
  for (let i = 0; i < 3 && polygon.length; i++) {
    const start = mask[i], end = mask[(i + 1) % 3];
    const next: XY[] = [];
    let last = polygon[polygon.length - 1], lastDepth = winding * span(start, end, last);
    for (const point of polygon) {
      const depth = winding * span(start, end, point);
      if ((depth >= 0) !== (lastDepth >= 0)) {
        const t = lastDepth / (lastDepth - depth);
        next.push([last[0] + t * (point[0] - last[0]), last[1] + t * (point[1] - last[1])]);
      }
      if (depth >= 0) next.push(point);
      last = point;
      lastDepth = depth;
    }
    polygon = next;
  }
  let area = 0;
  for (let i = 1; i + 1 < polygon.length; i++) area += span(polygon[0], polygon[i], polygon[i + 1]);
  return Math.abs(area) / 2;
}

const nonnegative = (value: number | undefined, fallback: number) =>
  typeof value === "number" && Number.isFinite(value) && value >= 0 ? value : fallback;

export function auditCoplanarMeshOverlap(
  visibleWorldMeshes: readonly AuditMesh[],
  options: CoplanarAuditOptions = {},
): CoplanarMeshAudit {
  const tolerance = nonnegative(options.planeToleranceM, 1e-6);
  const planarity = Math.min(1e-7, tolerance / 8);
  const minArea = nonnegative(options.minAreaM2, 1e-6);
  const budget = Math.floor(nonnegative(options.maxComparisons, 250_000));
  const axes: Triangle[][] = [[], [], []];
  let examinedTriangles = 0, invalidTriangles = 0, unsupportedTriangles = 0, hiddenMeshes = 0;

  for (const owner of visibleWorldMeshes) {
    if (options.hiddenMeshIds?.has(owner.id)) {
      hiddenMeshes++;
      continue;
    }
    for (let i = 0; i < owner.indices.length; i += 3) {
      examinedTriangles++;
      const points = [0, 1, 2].map((k) => owner.positions[owner.indices[i + k]]);
      if (points.some((p) => !p || p.length < 3 || [0, 1, 2].some((axis) => !Number.isFinite(p[axis])))) {
        invalidTriangles++;
        continue;
      }
      const range = ([0, 1, 2] as const).map((k) => {
        const values = points.map((p) => p[k]);
        return [Math.min(...values), Math.max(...values)];
      });
      const axis = ([0, 1, 2] as const).find((k) => range[k][1] - range[k][0] <= planarity);
      if (axis === undefined) {
        unsupportedTriangles++;
        continue;
      }
      const uv = ([0, 1, 2] as const).filter((k) => k !== axis);
      const projected: XY[] = points.map((p) => [p[uv[0]], p[uv[1]]]);
      const area = span(projected[0], projected[1], projected[2]);
      if (!Number.isFinite(area) || Math.abs(area) <= 1e-16) {
        invalidTriangles++;
        continue;
      }
      axes[axis].push({
        owner,
        depth: range[axis][0] + (range[axis][1] - range[axis][0]) / 2,
        points: projected,
        lo: [range[uv[0]][0], range[uv[1]][0]],
        hi: [range[uv[0]][1], range[uv[1]][1]],
      });
    }
  }

  const groups = new Map<string, {meshA: string; meshB: string; axis: Axis; depthRangeM: [number, number]; maxPlaneSeparationM: number; trianglePairs: number; areaM2: number}>();
  let comparisons = 0, completed = true;
  audit: for (const axis of [0, 1, 2] as const) {
    const faces = axes[axis].sort((a, b) => a.depth - b.depth);
    for (let i = 0; i < faces.length; i++) {
      const a = faces[i];
      for (let j = i + 1; j < faces.length && faces[j].depth - a.depth <= tolerance; j++) {
        if (comparisons >= budget) {
          completed = false;
          break audit;
        }
        comparisons++;
        const b = faces[j];
        if (a.owner.id === b.owner.id || (options.crossLayerOnly && a.owner.layer === b.owner.layer)) continue;
        if (a.lo[0] >= b.hi[0] || b.lo[0] >= a.hi[0] || a.lo[1] >= b.hi[1] || b.lo[1] >= a.hi[1]) continue;
        const area = intersectionArea(a, b);
        if (!Number.isFinite(area) || area <= 1e-15) continue;
        const [meshA, meshB] = a.owner.id < b.owner.id ? [a.owner.id, b.owner.id] : [b.owner.id, a.owner.id];
        const key = JSON.stringify([meshA, meshB, axis]);
        const group = groups.get(key) ?? {meshA, meshB, axis, depthRangeM: [a.depth, b.depth], maxPlaneSeparationM: 0, trianglePairs: 0, areaM2: 0};
        group.depthRangeM[0] = Math.min(group.depthRangeM[0], a.depth);
        group.depthRangeM[1] = Math.max(group.depthRangeM[1], b.depth);
        group.maxPlaneSeparationM = Math.max(group.maxPlaneSeparationM, b.depth - a.depth);
        group.trianglePairs++;
        group.areaM2 += area;
        groups.set(key, group);
      }
    }
  }
  const overlaps = [...groups.values()].filter((q) => q.areaM2 > minArea)
    .sort((a, b) => b.areaM2 - a.areaM2 || a.meshA.localeCompare(b.meshA) || a.meshB.localeCompare(b.meshB) || a.axis - b.axis);
  return {completed, comparisons, hiddenMeshes, examinedTriangles, invalidTriangles, unsupportedTriangles, overlaps};
}
