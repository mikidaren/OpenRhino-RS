/*
 * Interactive CAD local ops (transform / stats / primitives) for the
 * browser-preview fallback. Extracted verbatim from
 * `apps/desktop/src/api/bridge.ts` (Sprint 6 modularization). The public
 * local-op exports are re-exported unchanged from `apps/desktop/src/api/bridge.ts`.
 */
import { triangleMetrics } from "./triangleMetrics";
import type { CurveData, TriMeshData, Vec3 } from "../../types/blueprint";
import {
  addPt,
  clampInt,
  cloneMesh,
  copyPt,
  crossPt,
  dotPt,
  normalizePt,
  positiveOr,
  scalePt,
  subPt,
  toVec3,
} from "./math";
import type { Pt } from "./math";
import {
  circlePoints,
  extrudeCurveMesh,
  linearArrayMesh,
  makeBox,
  makeCone,
  makeCylinder,
  makePlaneSurface,
  makeSphere,
  makeTorus,
  nurbsWaveCurve,
  pipeCurveMesh,
  meshTriangles,
  polarArrayMesh,
} from "./meshBuilders";

/* ===================================================================== */
/* Pure local geometry helpers (Rhino commands, browser + Tauri)          */
/* ===================================================================== */

function rotatePointAroundAxis(p: Pt, pivot: Pt, axis: Pt, angleRad: number): Pt {
  const rel = subPt(p, pivot);
  const a = normalizePt(axis, [0, 0, 1]);
  const cos = Math.cos(angleRad);
  const sin = Math.sin(angleRad);
  const term1 = scalePt(rel, cos);
  const term2 = scalePt(crossPt(a, rel), sin);
  const term3 = scalePt(a, dotPt(a, rel) * (1 - cos));
  return addPt(pivot, addPt(addPt(term1, term2), term3));
}

function triangleList(mesh: TriMeshData): [number, number, number][] {
  return meshTriangles(mesh);
}

function recomputeNormals(mesh: TriMeshData): void {
  const tris = triangleList(mesh);
  if (mesh.positions.length === 0) {
    mesh.normals = [];
    return;
  }
  if (mesh.indices.length === 0 && mesh.positions.length % 3 === 0) {
    const normals: Pt[] = [];
    for (let i = 0; i < mesh.positions.length; i += 3) {
      const a = mesh.positions[i] as Pt;
      const b = mesh.positions[i + 1] as Pt;
      const c = mesh.positions[i + 2] as Pt;
      const n = normalizePt(crossPt(subPt(b, a), subPt(c, a)), [0, 0, 1]);
      normals.push(copyPt(n), copyPt(n), copyPt(n));
    }
    mesh.normals = normals;
    return;
  }
  const accum: Pt[] = mesh.positions.map((): Pt => [0, 0, 0]);
  tris.forEach(([a, b, c]) => {
    const pa = mesh.positions[a];
    const pb = mesh.positions[b];
    const pc = mesh.positions[c];
    if (!pa || !pb || !pc) return;
    const n = crossPt(subPt(pb, pa), subPt(pc, pa));
    if (accum[a]) accum[a] = addPt(accum[a] as Pt, n);
    if (accum[b]) accum[b] = addPt(accum[b] as Pt, n);
    if (accum[c]) accum[c] = addPt(accum[c] as Pt, n);
  });
  mesh.normals = accum.map((n) => normalizePt(n, [0, 0, 1]));
}

export interface TransformMeshLocalOptions {
  translate?: [number, number, number];
  rotateDeg?: [number, number, number];
  scale?: [number, number, number];
  scaleMatrix?: number[];
  pivot?: [number, number, number];
  mirrorNormal?: [number, number, number];
  twistDeg?: number;
}

export function affinePointTransform(opts: Omit<TransformMeshLocalOptions, "twistDeg">) {
  const pivot: Pt = opts.pivot ? copyPt(opts.pivot) : [0, 0, 0];
  // A commanded world-Z quarter turn should not introduce off-axis
  // coordinates via cos(π/2). Never round near-right angles or mixed axes.
  const z = opts.rotateDeg?.[0] === 0 && opts.rotateDeg[1] === 0 ? opts.rotateDeg[2] : 0;
  const quarter = z === 90 || z === -270 ? 1 : z === -90 || z === 270 ? -1 : 0;
  const applyToPoint = (p: Pt): Pt => {
    let q = copyPt(p);
    if (opts.scaleMatrix && opts.scaleMatrix.length >= 9) {
      const m = opts.scaleMatrix;
      const dx = q[0] - pivot[0];
      const dy = q[1] - pivot[1];
      const dz = q[2] - pivot[2];
      q = [
        pivot[0] + m[0]! * dx + m[1]! * dy + m[2]! * dz,
        pivot[1] + m[3]! * dx + m[4]! * dy + m[5]! * dz,
        pivot[2] + m[6]! * dx + m[7]! * dy + m[8]! * dz,
      ];
    } else if (opts.scale) {
      q = [
        pivot[0] + (q[0] - pivot[0]) * opts.scale[0],
        pivot[1] + (q[1] - pivot[1]) * opts.scale[1],
        pivot[2] + (q[2] - pivot[2]) * opts.scale[2],
      ];
    }
    if (opts.mirrorNormal) {
      const n = normalizePt(copyPt(opts.mirrorNormal), [1, 0, 0]);
      const d = dotPt(subPt(q, pivot), n);
      q = subPt(q, scalePt(n, 2 * d));
    }
    // Twist is applied before this via twistPoint (bbox-relative z angle).
    if (quarter || Math.abs(z) === 180) {
      const dx = q[0] - pivot[0], dy = q[1] - pivot[1];
      q = quarter
        ? [pivot[0] - quarter * dy, pivot[1] + quarter * dx, q[2]]
        : [pivot[0] - dx, pivot[1] - dy, q[2]];
    } else if (opts.rotateDeg) {
      q = rotatePointAroundAxis(q, pivot, [1, 0, 0], (opts.rotateDeg[0] * Math.PI) / 180);
      q = rotatePointAroundAxis(q, pivot, [0, 1, 0], (opts.rotateDeg[1] * Math.PI) / 180);
      q = rotatePointAroundAxis(q, pivot, [0, 0, 1], (opts.rotateDeg[2] * Math.PI) / 180);
    }
    if (opts.translate) q = addPt(q, copyPt(opts.translate));
    return q;
  };
  return applyToPoint;
}

export function transformMeshLocal(
  mesh: TriMeshData,
  opts: TransformMeshLocalOptions,
): TriMeshData {
  const result = cloneMesh(mesh);
  const pivot: Pt = opts.pivot ? copyPt(opts.pivot) : [0, 0, 0];
  const applyToPoint = affinePointTransform(opts);
  // Twist needs the pre-transform z range; compute from original positions.
  let zMin = Infinity;
  let zMax = -Infinity;
  mesh.positions.forEach((p) => {
    zMin = Math.min(zMin, p[2]);
    zMax = Math.max(zMax, p[2]);
  });
  const zRange = zMax - zMin;
  const twistPoint = (p: Pt): Pt => {
    if (!opts.twistDeg || !Number.isFinite(zRange) || zRange < 1e-12) return p;
    const t = (p[2] - zMin) / zRange;
    return rotatePointAroundAxis(p, [pivot[0], pivot[1], p[2]], [0, 0, 1], (t * opts.twistDeg * Math.PI) / 180);
  };
  result.positions = result.positions.map((p) => applyToPoint(twistPoint(p)));
  result.edges = result.edges.map((p) => applyToPoint(twistPoint(p)));
  if (opts.mirrorNormal) {
    if (result.indices.length >= 3) {
      for (let i = 0; i + 2 < result.indices.length; i += 3) {
        const tmp = result.indices[i + 1];
        result.indices[i + 1] = result.indices[i + 2] as number;
        result.indices[i + 2] = tmp as number;
      }
    } else {
      for (let i = 0; i + 2 < result.positions.length; i += 3) {
        const tmp = result.positions[i + 1] as Pt;
        result.positions[i + 1] = result.positions[i + 2] as Pt;
        result.positions[i + 2] = tmp;
      }
    }
  }
  recomputeNormals(result);
  return result;
}

export function computeMeshStats(mesh: TriMeshData): {
  vertices: number;
  triangles: number;
  volume: number;
  area: number;
  min: [number, number, number];
  max: [number, number, number];
  center: [number, number, number];
} {
  // Match meshTriangles: incomplete index buffers use sequential triples.
  const { triangles, signedVolume, surfaceArea } = triangleMetrics(
    mesh.positions, mesh.indices.length >= 3 ? mesh.indices : null,
  );
  let min: Pt = [0, 0, 0];
  let max: Pt = [0, 0, 0];
  if (mesh.positions.length > 0) {
    min = [Infinity, Infinity, Infinity];
    max = [-Infinity, -Infinity, -Infinity];
    mesh.positions.forEach((p) => {
      for (let axis = 0; axis < 3; axis += 1) {
        const v = p[axis] as number;
        if (v < (min[axis] as number)) min[axis] = v;
        if (v > (max[axis] as number)) max[axis] = v;
      }
    });
  }
  const center: Pt = [(min[0] + max[0]) / 2, (min[1] + max[1]) / 2, (min[2] + max[2]) / 2];
  return {
    vertices: mesh.positions.length,
    triangles,
    volume: signedVolume,
    area: surfaceArea,
    min: copyPt(min),
    max: copyPt(max),
    center: copyPt(center),
  };
}

type OptValue = number | [number, number, number] | string;

function optNumber(opts: Record<string, OptValue>, keys: string[], fallback: number): number {
  for (const key of keys) {
    const v = opts[key];
    if (typeof v === "number" && Number.isFinite(v)) return v;
    if (typeof v === "string" && v.trim() !== "") {
      const parsed = Number.parseFloat(v);
      if (Number.isFinite(parsed)) return parsed;
    }
    if (Array.isArray(v) && typeof v[0] === "number") return v[0];
  }
  return fallback;
}

function optVec(
  opts: Record<string, OptValue>, keys: string[], fallback: Pt,
): Pt {
  for (const key of keys) {
    const v = opts[key];
    if (Array.isArray(v) && v.length >= 3 && v.every((n) => typeof n === "number")) {
      return [v[0] as number, v[1] as number, v[2] as number];
    }
    if (typeof v === "string") {
      const parts = v.split(",").map((s) => Number.parseFloat(s.trim()));
      if (parts.length >= 3 && parts.every(Number.isFinite)) {
        return [parts[0] as number, parts[1] as number, parts[2] as number];
      }
    }
  }
  return copyPt(fallback);
}

function optPoints(opts: Record<string, OptValue>): Pt[] {
  const raw: unknown = opts.points ?? opts.Points;
  if (Array.isArray(raw)) {
    const pts: Pt[] = [];
    raw.forEach((item) => {
      if (Array.isArray(item) && item.length >= 3) {
        pts.push([Number(item[0]), Number(item[1]), Number(item[2])]);
      } else if (typeof item === "string") {
        const parts = item.split(",").map((s) => Number.parseFloat(s));
        if (parts.length >= 3) pts.push([parts[0] as number, parts[1] as number, parts[2] as number]);
      }
    });
    if (pts.length > 0) return pts;
  }
  if (typeof raw === "string") {
    const pts: Pt[] = [];
    raw.split(";").forEach((chunk) => {
      const parts = chunk.split(",").map((s) => Number.parseFloat(s.trim()));
      if (parts.length >= 3 && parts.every(Number.isFinite)) {
        pts.push([parts[0] as number, parts[1] as number, parts[2] as number]);
      }
    });
    if (pts.length > 0) return pts;
  }
  return [];
}

export function createPrimitiveMesh(
  kind: "box" | "cylinder" | "sphere" | "cone" | "torus" | "plane",
  opts: Record<string, number | [number, number, number] | string>,
): TriMeshData {
  const o = opts as Record<string, OptValue>;
  const center = optVec(o, ["center", "Center"], [0, 0, 0]);
  const centerVec: Vec3 = toVec3(center);
  switch (kind) {
    case "box": {
      const mesh = makeBox(
        positiveOr(optNumber(o, ["width", "Width", "x"], 10), 10),
        positiveOr(optNumber(o, ["depth", "Depth", "y"], 10), 10),
        positiveOr(optNumber(o, ["height", "Height", "z"], 10), 10),
        centerVec,
      );
      mesh.name = "Box";
      return mesh;
    }
    case "cylinder": {
      const height = positiveOr(optNumber(o, ["height", "Height"], 10), 10);
      const explicitBase = o.base !== undefined || o.Base !== undefined;
      const basePt = explicitBase
        ? optVec(o, ["base", "Base"], center)
        : [center[0], center[1], center[2] - height / 2] as Pt;
      const mesh = makeCylinder(
        positiveOr(optNumber(o, ["radius", "Radius", "r"], 5), 5),
        height,
        clampInt(Math.round(optNumber(o, ["segments", "Segments"], 32)), 3, 128),
        toVec3(basePt),
      );
      mesh.name = "Cylinder";
      return mesh;
    }
    case "sphere": {
      const u = clampInt(Math.round(optNumber(o, ["segments", "Segments"], 24)), 3, 128);
      const mesh = makeSphere(
        positiveOr(optNumber(o, ["radius", "Radius", "r"], 5), 5),
        u,
        Math.max(3, Math.floor(u / 2)),
        centerVec,
      );
      mesh.name = "Sphere";
      return mesh;
    }
    case "cone": {
      const height = positiveOr(optNumber(o, ["height", "Height"], 10), 10);
      const basePt = (o.base !== undefined || o.Base !== undefined)
        ? optVec(o, ["base", "Base"], center)
        : [center[0], center[1], center[2] - height / 2] as Pt;
      const mesh = makeCone(
        positiveOr(optNumber(o, ["radius", "Radius", "r"], 5), 5),
        height,
        clampInt(Math.round(optNumber(o, ["segments", "Segments"], 32)), 3, 128),
        toVec3(basePt),
      );
      mesh.name = "Cone";
      return mesh;
    }
    case "torus": {
      const mesh = makeTorus(
        positiveOr(optNumber(o, ["majorRadius", "MajorRadius", "major_radius", "major", "R"], 10), 10),
        positiveOr(optNumber(o, ["minorRadius", "MinorRadius", "minor_radius", "minor", "r"], 3), 3),
        clampInt(Math.round(optNumber(o, ["uSegments", "u_segments", "segments", "Segments"], 32)), 3, 128),
        clampInt(Math.round(optNumber(o, ["vSegments", "v_segments"], 16)), 3, 128),
        centerVec,
      );
      mesh.name = "Torus";
      return mesh;
    }
    case "plane": {
      const mesh = makePlaneSurface(
        positiveOr(optNumber(o, ["width", "Width"], 10), 10),
        positiveOr(optNumber(o, ["depth", "Depth", "height", "Height"], 10), 10),
        centerVec,
      );
      mesh.name = "Plane";
      return mesh;
    }
  }
}

export function createCurvePrimitive(
  kind: "line" | "polyline" | "circle" | "arc" | "rectangle" | "polygon" | "helix" | "nurbs",
  opts: Record<string, number | [number, number, number] | string>,
): CurveData {
  const o = opts as Record<string, OptValue>;
  const center = optVec(o, ["center", "Center"], [0, 0, 0]);
  const centerVec = toVec3(center);
  const segments = clampInt(Math.round(optNumber(o, ["segments", "Segments"], 64)), 3, 512);
  switch (kind) {
    case "line": {
      const from = optVec(o, ["from", "From", "start", "Start"], [0, 0, 0]);
      const to = optVec(o, ["to", "To", "end", "End"], [10, 0, 0]);
      return { points: [toVec3(from), toVec3(to)], closed: false, kind: "Line" };
    }
    case "polyline": {
      const pts = optPoints(o);
      const points = (pts.length >= 2 ? pts : [[0, 0, 0], [10, 0, 0], [10, 10, 0]] as Pt[]).map(toVec3);
      return { points, closed: false, kind: "Polyline" };
    }
    case "circle":
      return {
        points: circlePoints(centerVec, positiveOr(optNumber(o, ["radius", "Radius", "r"], 5), 5), segments),
        closed: true,
        kind: "Circle",
      };
    case "arc": {
      const radius = positiveOr(optNumber(o, ["radius", "Radius", "r"], 5), 5);
      const startDeg = optNumber(o, ["startDeg", "start_deg", "StartAngle"], 0);
      const endDeg = optNumber(o, ["endDeg", "end_deg", "Angle"], startDeg + 180);
      const points: Vec3[] = [];
      for (let i = 0; i <= segments; i += 1) {
        const angle = ((startDeg + ((endDeg - startDeg) * i) / segments) * Math.PI) / 180;
        points.push({
          x: center[0] + radius * Math.cos(angle),
          y: center[1] + radius * Math.sin(angle),
          z: center[2],
        });
      }
      return { points, closed: false, kind: "Arc" };
    }
    case "rectangle": {
      const w = positiveOr(optNumber(o, ["width", "Width"], 10), 10) / 2;
      const d = positiveOr(optNumber(o, ["depth", "Depth", "height", "Height"], 10), 10) / 2;
      return {
        points: [
          { x: center[0] - w, y: center[1] - d, z: center[2] },
          { x: center[0] + w, y: center[1] - d, z: center[2] },
          { x: center[0] + w, y: center[1] + d, z: center[2] },
          { x: center[0] - w, y: center[1] + d, z: center[2] },
        ],
        closed: true,
        kind: "Rectangle",
      };
    }
    case "polygon":
      return {
        points: circlePoints(
          centerVec,
          positiveOr(optNumber(o, ["radius", "Radius", "r"], 5), 5),
          clampInt(Math.round(optNumber(o, ["sides", "Sides"], 6)), 3, 128),
        ),
        closed: true,
        kind: "Polygon",
      };
    case "helix": {
      const radius = positiveOr(optNumber(o, ["radius", "Radius", "r"], 5), 5);
      const height = optNumber(o, ["height", "Height"], 20);
      const turns = optNumber(o, ["turns", "Turns"], 3);
      const points: Vec3[] = [];
      for (let i = 0; i <= segments; i += 1) {
        const t = i / segments;
        const angle = t * turns * Math.PI * 2;
        points.push({
          x: center[0] + radius * Math.cos(angle),
          y: center[1] + radius * Math.sin(angle),
          z: center[2] + height * t,
        });
      }
      return { points, closed: false, kind: "Helix" };
    }
    case "nurbs": {
      const curve = nurbsWaveCurve(
        positiveOr(optNumber(o, ["span", "Span", "width", "Width"], 12), 12),
        optNumber(o, ["height", "Height"], 4),
        optNumber(o, ["amplitude", "Amplitude"], 0.5),
        segments,
      );
      if (center[0] === 0 && center[1] === 0 && center[2] === 0) return curve;
      return {
        points: curve.points.map((p) => ({ x: p.x + center[0], y: p.y + center[1], z: p.z + center[2] })),
        closed: curve.closed,
        kind: curve.kind,
      };
    }
  }
}

export function extrudeCurveLocal(curve: CurveData, height: number, cap = true): TriMeshData {
  const mesh = extrudeCurveMesh(curve, { x: 0, y: 0, z: height }, cap);
  mesh.name = "ExtrudeCrv";
  return mesh;
}

export function pipeCurveLocal(curve: CurveData, radius: number): TriMeshData {
  const mesh = pipeCurveMesh(curve, positiveOr(radius, 1), 16);
  mesh.name = "Pipe";
  return mesh;
}

export function arrayMeshLinearLocal(
  mesh: TriMeshData, count: number, step: [number, number, number],
): TriMeshData {
  const result = linearArrayMesh(mesh, clampInt(Math.round(count), 1, 128), {
    x: step[0],
    y: step[1],
    z: step[2],
  });
  result.name = mesh.name;
  return result;
}

export function arrayMeshPolarLocal(
  mesh: TriMeshData,
  count: number,
  center: [number, number, number],
  totalAngleDeg: number,
): TriMeshData {
  const result = polarArrayMesh(mesh, clampInt(Math.round(count), 1, 128), toVec3(center), totalAngleDeg);
  result.name = mesh.name;
  return result;
}
