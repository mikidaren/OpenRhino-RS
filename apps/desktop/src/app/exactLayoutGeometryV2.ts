import type { CurveData, TriMeshData } from "../types/blueprint";
import type { KernelDisplayPlacementV2, KernelReadProjectionV2 } from "./kernelReadProjectionV2";

type P3 = [number, number, number];
type Mat4Rows = readonly (readonly [number, number, number, number])[];

function applyPlacement(p: readonly [number, number, number], frame: KernelDisplayPlacementV2): P3 {
  const { origin, x_axis, y_axis, normal } = frame;
  return [
    origin.x + p[0] * x_axis.x + p[1] * y_axis.x + p[2] * normal.x,
    origin.y + p[0] * x_axis.y + p[1] * y_axis.y + p[2] * normal.y,
    origin.z + p[0] * x_axis.z + p[1] * y_axis.z + p[2] * normal.z,
  ];
}

function rotateNormal(n: readonly [number, number, number], frame: KernelDisplayPlacementV2): P3 {
  const { x_axis, y_axis, normal } = frame;
  const x = n[0] * x_axis.x + n[1] * y_axis.x + n[2] * normal.x;
  const y = n[0] * x_axis.y + n[1] * y_axis.y + n[2] * normal.y;
  const z = n[0] * x_axis.z + n[1] * y_axis.z + n[2] * normal.z;
  const len = Math.hypot(x, y, z) || 1;
  return [x / len, y / len, z / len];
}

function applyMat4(p: P3, m: Mat4Rows): P3 {
  return [
    m[0][0] * p[0] + m[0][1] * p[1] + m[0][2] * p[2] + m[0][3],
    m[1][0] * p[0] + m[1][1] * p[1] + m[1][2] * p[2] + m[1][3],
    m[2][0] * p[0] + m[2][1] * p[1] + m[2][2] * p[2] + m[2][3],
  ];
}

function det3(m: Mat4Rows): number {
  return (
    m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) -
    m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0]) +
    m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
  );
}

function rotateMat4(n: P3, m: Mat4Rows): P3 {
  const a = m[0][0], b = m[0][1], c = m[0][2];
  const d = m[1][0], e = m[1][1], f = m[1][2];
  const g = m[2][0], h = m[2][1], k = m[2][2];
  const c00 = e * k - f * h, c01 = f * g - d * k, c02 = d * h - e * g;
  const c10 = c * h - b * k, c11 = a * k - c * g, c12 = b * g - a * h;
  const c20 = b * f - c * e, c21 = c * d - a * f, c22 = a * e - b * d;
  const det = a * c00 + b * c01 + c * c02;
  if (Math.abs(det) < 1e-18) {
    const x = a * n[0] + b * n[1] + c * n[2];
    const y = d * n[0] + e * n[1] + f * n[2];
    const z = g * n[0] + h * n[1] + k * n[2];
    const len = Math.hypot(x, y, z) || 1;
    return [x / len, y / len, z / len];
  }
  const s = det < 0 ? -1 : 1;
  const x = s * (c00 * n[0] + c01 * n[1] + c02 * n[2]);
  const y = s * (c10 * n[0] + c11 * n[1] + c12 * n[2]);
  const z = s * (c20 * n[0] + c21 * n[1] + c22 * n[2]);
  const len = Math.hypot(x, y, z) || 1;
  return [x / len, y / len, z / len];
}

function cacheToMesh(
  id: string,
  name: string,
  layer: string,
  cache: {
    placement: KernelDisplayPlacementV2;
    positions: readonly (readonly [number, number, number])[];
    normals: readonly (readonly [number, number, number])[];
    indices: readonly number[];
    edges: readonly (readonly [number, number, number])[];
  },
  extraMatrix?: Mat4Rows,
  scale = 1,
): TriMeshData {
  const mapPt = (raw: readonly [number, number, number]): P3 => {
    const p = applyPlacement(raw, cache.placement);
    const w = extraMatrix ? applyMat4(p, extraMatrix) : p;
    return scale === 1 ? w : [w[0] * scale, w[1] * scale, w[2] * scale];
  };
  const mapNrm = (raw: readonly [number, number, number]): P3 => {
    const n = rotateNormal(raw, cache.placement);
    return extraMatrix ? rotateMat4(n, extraMatrix) : n;
  };
  const flip = !!extraMatrix && det3(extraMatrix) < 0;
  const indices = [...cache.indices];
  if (flip) {
    for (let i = 0; i + 2 < indices.length; i += 3) {
      const tmp = indices[i + 1]!;
      indices[i + 1] = indices[i + 2]!;
      indices[i + 2] = tmp;
    }
  }
  return {
    id,
    name,
    layer,
    color: [185, 190, 198],
    positions: cache.positions.map(mapPt),
    normals: cache.normals.map(mapNrm),
    indices,
    edges: cache.edges.map(mapPt),
  };
}

function cacheToCurve(
  id: string,
  name: string,
  layer: string,
  cache: {
    representation?: string;
    placement: KernelDisplayPlacementV2;
    positions: readonly (readonly [number, number, number])[];
  },
  extraMatrix?: Mat4Rows,
  scale = 1,
): CurveData | null {
  if (cache.positions.length < 2) return null;
  const unscaled = cache.positions.map((raw) => {
    const p = applyPlacement(raw, cache.placement);
    return extraMatrix ? applyMat4(p, extraMatrix) : p;
  });
  const f0 = unscaled[0]!;
  const l0 = unscaled[unscaled.length - 1]!;
  const closed =
    unscaled.length > 2 &&
    Math.hypot(f0[0] - l0[0], f0[1] - l0[1], f0[2] - l0[2]) <= 1e-9;
  const pts = unscaled.map((w) => ({ x: w[0] * scale, y: w[1] * scale, z: w[2] * scale }));
  return {
    id,
    name,
    layer,
    kind: cache.representation === "line" ? "Line" : "Polyline",
    points: pts,
    closed,
  };
}

/** Project visible Exact V2 bodies, curves, and native block instances into
 * ordinary TriMeshData / CurveData for Layout, PrintPreview, and mesh exports. */
export function exactLayoutGeometryV2(
  view: KernelReadProjectionV2 | undefined,
  hiddenMeshIds: readonly string[],
  hiddenCurveIds: readonly string[],
  opts?: { onlyIds?: ReadonlySet<string>; scale?: number },
): { meshes: TriMeshData[]; curves: CurveData[] } {
  if (!view) return { meshes: [], curves: [] };
  const scale = opts?.scale ?? 1;
  const only = opts?.onlyIds;
  const hiddenM = new Set(hiddenMeshIds);
  const hiddenC = new Set(hiddenCurveIds);
  const graph = view.documentGraph?.status === "ready" ? view.documentGraph : undefined;

  const layerMap = new Map((graph?.layers ?? []).map((l) => [l.id, l]));
  const layerVisible = (layerId: string | undefined): boolean => {
    if (!layerId) return true;
    let cur = layerMap.get(layerId);
    for (let depth = 0; cur && depth < 64; depth++) {
      if (!cur.visible) return false;
      cur = cur.parent ? layerMap.get(cur.parent) : undefined;
    }
    return true;
  };
  const layerName = (layerId: string | undefined) =>
    (layerId && layerMap.get(layerId)?.name) || "Default";

  const objByEntity = new Map(
    (graph?.objects ?? []).filter((o) => o.owner.kind === "model").map((o) => [o.entityId, o]),
  );

  const meshes: TriMeshData[] = [];
  const curves: CurveData[] = [];

  for (const cache of view.caches) {
    if (hiddenM.has(cache.bodyId)) continue;
    if (only && !only.has(cache.bodyId)) continue;
    const obj = objByEntity.get(cache.bodyId);
    if (obj && (obj.mode === "hidden" || !layerVisible(obj.layer))) continue;
    meshes.push(
      cacheToMesh(cache.bodyId, obj?.name || cache.bodyId, layerName(obj?.layer), cache, undefined, scale),
    );
  }

  for (const curve of view.curveCaches ?? []) {
    if (hiddenC.has(curve.entityId)) continue;
    if (only && !only.has(curve.entityId)) continue;
    const obj = objByEntity.get(curve.entityId);
    if (obj && (obj.mode === "hidden" || !layerVisible(obj.layer))) continue;
    const out = cacheToCurve(curve.entityId, obj?.name || curve.entityId, layerName(obj?.layer), curve, undefined, scale);
    if (out) curves.push(out);
  }

  if (graph && graph.instances.length && graph.definitionViews.length) {
    const defMap = new Map(graph.definitions.map((d) => [d.id, d]));
    const viewByObj = new Map(graph.definitionViews.map((v) => [v.objectId, v.cache]));
    for (const inst of graph.instances) {
      if (inst.owner.kind !== "model" || inst.mode === "hidden" || !layerVisible(inst.layer)) continue;
      if (only && !only.has(inst.id)) continue;
      const def = defMap.get(inst.definition);
      if (!def) continue;
      const lName = layerName(inst.layer);
      for (const memberId of def.members) {
        const entry = viewByObj.get(memberId);
        if (!entry || "point" in entry) continue;
        if ("entityId" in entry) {
          const out = cacheToCurve(`${inst.id}:${entry.entityId}`, inst.name || entry.entityId, lName, entry, inst.metre_transform, scale);
          if (out) curves.push(out);
        } else if ("bodyId" in entry) {
          meshes.push(cacheToMesh(`${inst.id}:${entry.bodyId}`, inst.name || entry.bodyId, lName, entry, inst.metre_transform, scale));
        }
      }
    }
  }

  return { meshes, curves };
}
