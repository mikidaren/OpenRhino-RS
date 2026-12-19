/*
 * Interactive CAD local ops (transform / stats / primitives) for the
 * browser-preview fallback. Extracted verbatim from
 * `apps/desktop/src/api/bridge.ts` (Sprint 6 modularization). The public
 * local-op exports are re-exported unchanged from `apps/desktop/src/api/bridge.ts`.
 */
import { placeMeshBuffers, rotatePointAroundAxis, type MeshPlacementOptions } from "./meshPlacement";
export { affinePointTransform } from "./meshPlacement";
export { computeMeshStats } from "./meshReadMetrics";
import type { CurveData, TriMeshData, Vec3 } from "../../types/blueprint";
import {
  clampInt,
  copyPt,
  positiveOr,
  toVec3,
} from "./math";
import type { Pt } from "./math";
import {
  circlePoints,
  extrudeCurveMesh,
  makeBox,
  makeCone,
  makeCylinder,
  makePlaneSurface,
  makeSphere,
  makeTorus,
  nurbsWaveCurve,
  pipeCurveMesh,
} from "./meshBuilders";

export interface TransformMeshLocalOptions extends MeshPlacementOptions { twistDeg?: number; }

export function transformMeshLocal(mesh: TriMeshData, opts: TransformMeshLocalOptions): TriMeshData {
  if (!opts.twistDeg) return placeMeshBuffers(mesh, opts);
  const pivot: Pt = opts.pivot ? copyPt(opts.pivot) : [0, 0, 0];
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
  return placeMeshBuffers(mesh, opts, twistPoint);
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
