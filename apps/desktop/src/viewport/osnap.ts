import {closedSegments,visitSegmentAperture,hasSnapSegments} from "./snapSegmentIndex";
import {dotPt} from "./cplane";
import { surfaceDistancePoint } from "./surfaceDistancePoint";
import {
  cplaneZAxis, cplanePointToWorld, crossPt, normalizeCPlane, projectToCPlane, isDefaultWorldTopCPlane,
  WORLD_TOP_CPLANE, WORLD_FRONT_CPLANE, WORLD_RIGHT_CPLANE, type CPlanePt, type CPlaneState,
} from "./cplane";
import * as THREE from "three";
import type {
  CameraPreset,
  CurveData,
  InteractiveSessionState,
  ModelingAids,
  OsnapKind,
  RhinoOptionsState,
  SnapHit,
  PencilEdgeReceipt,
  TriMeshData,
  ViewportLayout,
} from "../types/blueprint";
import { FOUR_POS, finiteOr } from "./constants";
import { prepareSnapPointIndex, visitSnapPointAperture } from "./snapPointIndex";
import {
  canonicalizeDirection, resolvePrecisionGuard, snapNearSegmentParam, stabilizePickedPoint,
} from "./precisionGuard";


export interface PaneRect {
  left: number;
  top: number;
  width: number;
  height: number;
}

export function paneRectForLayout(
  layout: ViewportLayout,
  preset: CameraPreset,
  w: number,
  h: number,
): PaneRect {
  if (layout !== "4view") return { left: 0, top: 0, width: w, height: h };
  const pos = FOUR_POS[preset];
  return { left: (pos.col * w) / 2, top: (pos.row * h) / 2, width: w / 2, height: h / 2 };
}

export function projectToContainer(
  point: THREE.Vector3,
  camera: THREE.Camera,
  rect: PaneRect,
): { x: number; y: number } | null {
  /* Reject points behind a perspective camera (project() would flip them). */
  if (camera instanceof THREE.PerspectiveCamera) {
    const dir = camera.getWorldDirection(new THREE.Vector3());
    const toPoint = point.clone().sub(camera.position);
    if (dir.dot(toPoint) <= 0) return null;
  }
  const p = point.clone().project(camera);
  if (!Number.isFinite(p.x) || !Number.isFinite(p.y)) return null;
  return {
    x: rect.left + ((p.x + 1) / 2) * rect.width,
    y: rect.top + ((1 - p.y) / 2) * rect.height,
  };
}

export interface SnapCandidate {
  point: [number, number, number];
  kind: Exclude<OsnapKind, "Grid">;
  /** Read-only native topology; resolve current sightline before ranking. */
  nativeTopology?: true;
}

const recentCutoff=new WeakMap<SnapSegment[],number>();

/** A flat curve segment (polyline edge, circle chord, ...) used by Near/Int/Perp/Tan. */
export interface SnapSegment {
  a: [number, number, number];
  b: [number, number, number];
  closedCurve: boolean;
  /** Index of the owning curve in the array passed to buildCurveSegments (groups closed loops for Tan). */
  curveIndex?: number;
  /** Original segment index and exact source, independent of tessellation/render order. */
  curve?: CurveData;
  segmentIndex?: number;
}

/** Rhino defaults per kind, used when a filter key is missing (backwards-compatible old 4-key states). */
export const OSNAP_DEFAULT_ENABLED: Record<OsnapKind, boolean> = {
  End: true,
  Near: true,
  Point: true,
  Mid: true,
  Cen: true,
  Int: false,
  Perp: false,
  Tan: false,
  Quad: false,
  Node: false,
  Vertex: false,
  Grid: true,
};

export const OSNAP_ORDER: Exclude<OsnapKind, "Grid">[] = [
  "End",
  "Point",
  "Mid",
  "Int",
  "Cen",
  "Perp",
  "Tan",
  "Quad",
  "Node",
  "Vertex",
  "Near",
];

export type OsnapFilterKey = "end" | "near" | "point" | "mid" | "cen" | "int" | "perp" | "tan" | "quad" | "node" | "vertex" | "grid";

export const OSNAP_KIND_TO_FILTER: Record<OsnapKind, OsnapFilterKey> = {
  End: "end",
  Near: "near",
  Point: "point",
  Mid: "mid",
  Cen: "cen",
  Int: "int",
  Perp: "perp",
  Tan: "tan",
  Quad: "quad",
  Node: "node",
  Vertex: "vertex",
  Grid: "grid",
};

export function osnapFilterEnabled(filters: ModelingAids["osnapFilters"], kind: OsnapKind): boolean {
  if (!filters) return OSNAP_DEFAULT_ENABLED[kind];
  return filters[OSNAP_KIND_TO_FILTER[kind]] ?? OSNAP_DEFAULT_ENABLED[kind];
}

/** Segment list for the curves a snapping pass may consider (hidden ones skipped). */
export function buildCurveSegments(
  curves: CurveData[],
  hiddenCurveIds: ReadonlySet<string> = new Set<string>(),
): SnapSegment[] {
  const segments: SnapSegment[] = [];
  for (let curveIndex = 0; curveIndex < curves.length; curveIndex++) {
    const curve = curves[curveIndex];
    const curveId = curve.id || "curve_" + curveIndex;
    if (hiddenCurveIds.has(curveId)) continue;
    if (!curve.points || curve.points.length < 2) continue;
    const pts: [number, number, number][] = curve.points.map((p) => [p.x, p.y, p.z]);
    const segCount = curve.closed ? pts.length : pts.length - 1;
    for (let i = 0; i < segCount; i++) {
      segments.push({
        a: pts[i % pts.length],
        b: pts[(i + 1) % pts.length],
        closedCurve: curve.closed,
        curveIndex,
        curve, segmentIndex:i,
      });
    }
  }
  return segments;
}

export interface BuildSnapCandidatesOptions {
  /** CPlane grid spacing; when > 0 the grid origin is emitted as a Grid candidate. */
  gridStep?: number;
  /** CPlane origin (grid anchor); defaults to world origin. */
  gridOrigin?: [number, number, number];
  /** Authored SubD control vertices; smooth tessellation samples are not vertices. */
  subdControlPoints?: Readonly<Record<string, [number, number, number][]>>;
}

/** Object snap candidates. Parameters after hiddenCurveIds are optional so older callers keep working. */
export function buildSnapCandidates(
  meshes: TriMeshData[],
  curves: CurveData[],
  hiddenIds: ReadonlySet<string>,
  hiddenCurveIds: ReadonlySet<string> = new Set<string>(),
  _opts: BuildSnapCandidatesOptions = {},
): SnapCandidate[] {
  const ends: SnapCandidate[] = [];
  const points: SnapCandidate[] = [];
  const mids: SnapCandidate[] = [];
  const cens: SnapCandidate[] = [];
  const quads: SnapCandidate[] = [];
  const nodes: SnapCandidate[] = [];
  const vertices: SnapCandidate[] = [];
  const seen: Partial<Record<SnapCandidate["kind"], Set<string>>> = {
    End: new Set(),
    Point: new Set(),
    Mid: new Set(),
    Cen: new Set(),
    Quad: new Set(),
    Node: new Set(),
    Vertex: new Set(),
  };
  const lists: Partial<Record<SnapCandidate["kind"], SnapCandidate[]>> = {
    End: ends,
    Point: points,
    Mid: mids,
    Cen: cens,
    Quad: quads,
    Node: nodes,
    Vertex: vertices,
  };
  // Keep distinct sub-millimetre details when zoomed in; dedupe only identical positions.
  const keyOf = (p: [number, number, number]) => `${p[0]},${p[1]},${p[2]}`;
  const add = (kind: SnapCandidate["kind"], p: [number, number, number]) => {
    const list = lists[kind];
    const seenSet = seen[kind];
    if (!list || !seenSet) return;
    if (!Number.isFinite(p[0]) || !Number.isFinite(p[1]) || !Number.isFinite(p[2])) return;
    const key = keyOf(p);
    if (seenSet.has(key)) return;
    seenSet.add(key);
    list.push({ point: [p[0], p[1], p[2]], kind });
  };
  const midOf = (
    a: [number, number, number],
    b: [number, number, number],
  ): [number, number, number] => [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2, (a[2] + b[2]) / 2];

  for (let curveIndex = 0; curveIndex < curves.length; curveIndex++) {
    const curve = curves[curveIndex];
    const curveId = curve.id || "curve_" + curveIndex;
    if (hiddenCurveIds.has(curveId)) continue;
    if (!curve.points || curve.points.length === 0) continue;
    const pts: [number, number, number][] = curve.points.map((p) => [p.x, p.y, p.z]);
    add("End", pts[0]);
    if (!curve.closed && pts.length > 1) {
      add("End", pts[pts.length - 1]);
    }
    for (const p of pts) add("Point", p);
    // Degree-one piecewise curves have true knots at their segment joins.
    // Do not reinterpret sampled Circle/Arc/Nurbs/Helix points as knots.
    if (curve.kind === "Polyline" || curve.kind === "Rectangle" || curve.kind === "Polygon") {
      for (let i = curve.closed ? 0 : 1; i < pts.length - (curve.closed ? 0 : 1); i++) add("Node", pts[i]);
    }
    const segCount = curve.closed ? pts.length : pts.length - 1;
    for (let i = 0; i < segCount; i++) {
      const a = pts[i % pts.length];
      const b = pts[(i + 1) % pts.length];
      add("Mid", midOf(a, b));
    }
    const arcLike = !curve.closed && !curve.cadNonCircularArc && (curve.kind === "Arc" || curve.kind === "Circle");
    if ((curve.closed || arcLike) && pts.length >= 3) {
      if (curve.closed) {
        /* Circle centre = circumcenter (exact for non-uniform sampling); other closed curves use the vertex average. */
        const cc = curve.kind === "Circle" ? arcCircumcenter(pts) : null;
        if (cc) {
          add("Cen", cc);
        } else {
          const c: [number, number, number] = [0, 0, 0];
          for (const p of pts) {
            c[0] += p[0];
            c[1] += p[1];
            c[2] += p[2];
          }
          add("Cen", [c[0] / pts.length, c[1] / pts.length, c[2] / pts.length]);
        }
      } else {
        /* Arc centre = circumcenter of its sampled points; bounding-box centre as fallback. */
        const cc = arcCircumcenter(pts);
        if (cc) {
          add("Cen", cc);
        } else {
          let minX = Infinity, minY = Infinity, minZ = Infinity;
          let maxX = -Infinity, maxY = -Infinity, maxZ = -Infinity;
          for (const p of pts) {
            if (p[0] < minX) minX = p[0];
            if (p[1] < minY) minY = p[1];
            if (p[2] < minZ) minZ = p[2];
            if (p[0] > maxX) maxX = p[0];
            if (p[1] > maxY) maxY = p[1];
            if (p[2] > maxZ) maxZ = p[2];
          }
          if (Number.isFinite(minX)) {
            add("Cen", [(minX + maxX) / 2, (minY + maxY) / 2, (minZ + maxZ) / 2]);
          }
        }
      }
      /* Quadrant points: extremes along each CPlane-ish axis. */
      for (let axis = 0; axis < 3; axis++) {
        let minP = pts[0];
        let maxP = pts[0];
        for (const p of pts) {
          if (p[axis] < minP[axis]) minP = p;
          if (p[axis] > maxP[axis]) maxP = p;
        }
        add("Quad", minP);
        add("Quad", maxP);
      }
    }
  }

  for (const mesh of meshes) {
    if (hiddenIds.has(mesh.id)) continue;
    for (const p of _opts.subdControlPoints?.[mesh.id] ?? mesh.positions ?? []) add("Vertex", p);
    if (mesh.positions && mesh.positions.length > 0) {
      let minX = Infinity, minY = Infinity, minZ = Infinity;
      let maxX = -Infinity, maxY = -Infinity, maxZ = -Infinity;
      for (const p of mesh.positions) {
        add("End", p);
        if (p[0] < minX) minX = p[0];
        if (p[1] < minY) minY = p[1];
        if (p[2] < minZ) minZ = p[2];
        if (p[0] > maxX) maxX = p[0];
        if (p[1] > maxY) maxY = p[1];
        if (p[2] > maxZ) maxZ = p[2];
      }
      if (Number.isFinite(minX)) {
        const cen: [number, number, number] = [
          (minX + maxX) / 2,
          (minY + maxY) / 2,
          (minZ + maxZ) / 2,
        ];
        add("Cen", cen);
        add("Quad", [maxX, cen[1], cen[2]]);
        add("Quad", [minX, cen[1], cen[2]]);
        add("Quad", [cen[0], maxY, cen[2]]);
        add("Quad", [cen[0], minY, cen[2]]);
        add("Quad", [cen[0], cen[1], maxZ]);
        add("Quad", [cen[0], cen[1], minZ]);
      }
    }
    if (mesh.edges && mesh.edges.length >= 2) {
      for (let i = 0; i + 1 < mesh.edges.length; i += 2) {
        const a = mesh.edges[i];
        const b = mesh.edges[i + 1];
        add("End", a);
        add("End", b);
        add("Mid", midOf(a, b));
      }
    } else if (mesh.indices && mesh.indices.length >= 3 && mesh.positions) {
      for (let i = 0; i + 2 < mesh.indices.length; i += 3) {
        const a = mesh.positions[mesh.indices[i]];
        const b = mesh.positions[mesh.indices[i + 1]];
        const c = mesh.positions[mesh.indices[i + 2]];
        if (!a || !b || !c) continue;
        const pairs: Array<[[number, number, number], [number, number, number]]> = [
          [a, b],
          [b, c],
          [c, a],
        ];
        for (const [p, q] of pairs) {
          add("End", p);
          add("End", q);
          add("Mid", midOf(p, q));
        }
      }
    }
  }
  const candidates = [...ends, ...points, ...mids, ...cens, ...quads, ...nodes, ...vertices];
  // Build on geometry changes, never in the pointer hot path. Small ad hoc
  // candidate arrays, such as face-local points, still use a linear pass.
  prepareSnapPointIndex(candidates);
  return candidates;
}

export interface OsnapPaneLike {
  camera: THREE.PerspectiveCamera | THREE.OrthographicCamera;
  target: THREE.Vector3;
}

export interface FindOsnapHitContext {
  aids: ModelingAids;
  options: RhinoOptionsState | undefined;
  layout: ViewportLayout;
  panes: Map<CameraPreset, OsnapPaneLike>;
  canvasWrapEl: HTMLDivElement | null;
  paneRectForPreset?: (preset:CameraPreset,w:number,h:number)=>PaneRect;
  snapCandidates: SnapCandidate[];
  acceptCandidate?: (candidate:SnapCandidate)=>boolean;
  /** Command-owned world points, not part of the document index. */
  transientCandidates?: readonly SnapCandidate[];
  transientSegments?: SnapSegment[];
  transientPointVisitor?: NonNullable<import("./stagedCopySnaps").StagedCopySnapQuery["visitPoints"]>;
  transientSegmentVisitor?: NonNullable<import("./stagedCopySnaps").StagedCopySnapQuery["visitSegments"]>;
  /** Private End/Mid packed prototype. Default callers still use snapCandidates. */
  experimentalPackedDiscrete?:(
    camera:OsnapPaneLike["camera"],pane:PaneRect,x:number,y:number,radius:number,
    visit:(candidate:SnapCandidate)=>void,
  )=>void;
  /** Curve segments for Near/Int/Perp/Tan; built from visible curves when omitted. */
  snapSegments?: SnapSegment[];
  /** Last picked point; enables Perp/Tan. */
  prevPoint?: [number, number, number] | null;
  /** Only supplied by a confirmed Pencil click. Never runs for hover or other kinds. */
  certifyNear?: (segment:SnapSegment, point:[number,number,number], t:number) => PencilEdgeReceipt | undefined;
}

/** Pixel-nearest world point on the visible part of a 3D segment.
 * Under perspective the pixel interpolation factor is not a world parameter. */
export function projectedNearSegment(
    segment:SnapSegment, camera:OsnapPaneLike["camera"],
    cursor:{x:number;y:number}, viewport:{left:number;top:number;width:number;height:number}): {point:[number,number,number];t:number} | null {
  const a=new THREE.Vector3(...segment.a), b=new THREE.Vector3(...segment.b);
  const offset=b.clone().sub(a);
  const depth0=-a.clone().applyMatrix4(camera.matrixWorldInverse).z;
  const depth1=-b.clone().applyMatrix4(camera.matrixWorldInverse).z;
  if (!Number.isFinite(depth0) || !Number.isFinite(depth1)) return null;
  const delta=depth1-depth0;
  let lo=0, hi=1;
  if (delta === 0) {
    if (depth0<camera.near || depth0>camera.far) return null;
  } else {
    const enter=(camera.near-depth0)/delta, exit=(camera.far-depth0)/delta;
    lo=Math.max(0,Math.min(enter,exit));
    hi=Math.min(1,Math.max(enter,exit));
  }
  if (!(lo<hi)) return null;
  const from=a.clone().addScaledVector(offset,lo).project(camera);
  const to=a.clone().addScaledVector(offset,hi).project(camera);
  const dx=(to.x-from.x)*viewport.width*.5,dy=(from.y-to.y)*viewport.height*.5;
  const x=viewport.left+(from.x+1)*viewport.width*.5;
  const y=viewport.top+(1-from.y)*viewport.height*.5;
  const denom=dx*dx+dy*dy;
  if (!(denom>1e-12 && Number.isFinite(denom))) return null;
  const screenT=THREE.MathUtils.clamp(((cursor.x-x)*dx+(cursor.y-y)*dy)/denom,0,1);
  const w0=camera instanceof THREE.PerspectiveCamera ? depth0+delta*lo : 1;
  const w1=camera instanceof THREE.PerspectiveCamera ? depth0+delta*hi : 1;
  const fraction=(screenT/w1)/((1-screenT)/w0+screenT/w1);
  const t=lo+(hi-lo)*fraction;
  const point=a.addScaledVector(offset,t).toArray();
  return Number.isFinite(t) && point.every(Number.isFinite) ? {point,t} : null;
}

const TOL_EPS = 1e-7;

function closestOnSegment(
  p: [number, number, number],
  a: [number, number, number],
  b: [number, number, number],
): [number, number, number] {
  const abx = b[0] - a[0];
  const aby = b[1] - a[1];
  const abz = b[2] - a[2];
  const len2 = abx * abx + aby * aby + abz * abz;
  if (len2 < TOL_EPS) return [a[0], a[1], a[2]];
  let t = ((p[0] - a[0]) * abx + (p[1] - a[1]) * aby + (p[2] - a[2]) * abz) / len2;
  t = Math.max(0, Math.min(1, t));
  return [a[0] + abx * t, a[1] + aby * t, a[2] + abz * t];
}

/** A finite, non-parallel crossing in model space. Use a local origin so
 * large survey coordinates cannot round a 3D miss into a fake intersection. */
function trueSegmentIntersection(a:SnapSegment,b:SnapSegment): [number,number,number] | null {
  const origin = new THREE.Vector3(...a.a);
  const u = new THREE.Vector3(...a.b).sub(origin);
  const v = new THREE.Vector3(...b.b).sub(new THREE.Vector3(...b.a));
  const offset = new THREE.Vector3(...b.a).sub(origin);
  const al = Math.hypot(u.x,u.y,u.z), bl = Math.hypot(v.x,v.y,v.z);
  if (!(al > 0 && bl > 0 && Number.isFinite(al) && Number.isFinite(bl))) return null;
  u.multiplyScalar(1/al);
  v.multiplyScalar(1/bl);
  const normal = new THREE.Vector3().crossVectors(u,v);
  const sin2 = normal.lengthSq();
  if (!(sin2 >= 1e-12)) return null;
  const cross = new THREE.Vector3();
  const s = cross.crossVectors(offset,v).dot(normal)/sin2;
  const t = cross.crossVectors(offset,u).dot(normal)/sin2;
  if (!Number.isFinite(s) || !Number.isFinite(t)) return null;
  // Roundoff allowance is dimensional, not the pixel aperture or camera size.
  const epsilon = Math.min(1e-6,Math.max(1e-9,Math.max(al,bl,Math.hypot(offset.x,offset.y,offset.z))*Number.EPSILON*32));
  if (s < -epsilon || s > al+epsilon || t < -epsilon || t > bl+epsilon) return null;
  const pa = u.multiplyScalar(THREE.MathUtils.clamp(s,0,al));
  const pb = offset.addScaledVector(v,THREE.MathUtils.clamp(t,0,bl));
  const miss = Math.hypot(pa.x-pb.x,pa.y-pb.y,pa.z-pb.z);
  if (!(miss <= epsilon)) return null;
  // Keep a point on the first segment, never the midpoint of a gap.
  const hit=origin.add(pa).toArray();
  return hit.every(Number.isFinite) ? hit : null;
}

/** Tangent points from an external point onto a circle (in the curve's plane). */
function tangentPointsOnCircle(
  from: [number, number, number],
  center: [number, number, number],
  radius: number,
  normal: THREE.Vector3,
): [number, number, number][] {
  const f = new THREE.Vector3(from[0] - center[0], from[1] - center[1], from[2] - center[2]);
  /* Tangent points lie in the curve plane: project the offset onto it first. */
  const inPlane = f.clone().addScaledVector(normal, -f.dot(normal));
  const d2 = inPlane.lengthSq();
  if (d2 <= radius * radius + TOL_EPS) return [];
  const d = Math.sqrt(d2);
  const angle = Math.acos(Math.max(-1, Math.min(1, radius / d)));
  const base = inPlane.normalize();
  const out: [number, number, number][] = [];
  for (const sign of [1, -1]) {
    const dir = base.clone().applyAxisAngle(normal, sign * angle);
    const p: [number, number, number] = [
      center[0] + dir.x * radius,
      center[1] + dir.y * radius,
      center[2] + dir.z * radius,
    ];
    out.push(p);
  }
  return out;
}

/** Circumcenter of sampled arc points (first/mid/last), validated against every point; null when they are not concyclic. */
function arcCircumcenter(pts: [number, number, number][]): [number, number, number] | null {
  if (pts.length < 3) return null;
  const a = pts[0];
  const b = pts[Math.floor(pts.length / 2)];
  const c = pts[pts.length - 1];
  const B = new THREE.Vector3(b[0] - a[0], b[1] - a[1], b[2] - a[2]);
  const C = new THREE.Vector3(c[0] - a[0], c[1] - a[1], c[2] - a[2]);
  const n = new THREE.Vector3().crossVectors(B, C);
  if (n.lengthSq() < TOL_EPS) return null;
  n.normalize();
  const e1 = B.clone().normalize();
  const e2 = new THREE.Vector3().crossVectors(n, e1);
  const alpha = B.length() / 2;
  const e2c = e2.dot(C);
  if (Math.abs(e2c) < TOL_EPS) return null;
  const beta = (C.lengthSq() / 2 - alpha * e1.dot(C)) / e2c;
  const center = new THREE.Vector3(a[0], a[1], a[2]).addScaledVector(e1, alpha).addScaledVector(e2, beta);
  const radius = center.distanceTo(new THREE.Vector3(a[0], a[1], a[2]));
  if (!(radius > TOL_EPS)) return null;
  const tol = Math.max(1e-3, radius * 0.02);
  for (const p of pts) {
    if (Math.abs(Math.hypot(p[0] - center.x, p[1] - center.y, p[2] - center.z) - radius) > tol) return null;
  }
  return [center.x, center.y, center.z];
}

function circleOfPoints(pts: [number, number, number][]):
  | { center: [number, number, number]; radius: number; normal: THREE.Vector3 }
  | null {
  if (pts.length < 3) return null;
  const center: [number, number, number] = [0, 0, 0];
  for (const p of pts) {
    center[0] += p[0];
    center[1] += p[1];
    center[2] += p[2];
  }
  center[0] /= pts.length;
  center[1] /= pts.length;
  center[2] /= pts.length;
  let radius = 0;
  for (const p of pts) {
    radius += Math.hypot(p[0] - center[0], p[1] - center[1], p[2] - center[2]);
  }
  radius /= pts.length;
  if (radius < TOL_EPS) return null;
  const tol = Math.max(1e-3, radius * 0.02);
  for (const p of pts) {
    if (Math.abs(Math.hypot(p[0] - center[0], p[1] - center[1], p[2] - center[2]) - radius) > tol) return null;
  }
  const normal = new THREE.Vector3()
    .subVectors(
      new THREE.Vector3(pts[1][0], pts[1][1], pts[1][2]),
      new THREE.Vector3(pts[0][0], pts[0][1], pts[0][2]),
    )
    .cross(
      new THREE.Vector3(
        pts[pts.length - 1][0] - pts[0][0],
        pts[pts.length - 1][1] - pts[0][1],
        pts[pts.length - 1][2] - pts[0][2],
      ),
    );
  if (normal.lengthSq() < TOL_EPS) return null;
  normal.normalize();
  return { center, radius, normal };
}

export function findOsnapHit(
  clientX: number,
  clientY: number,
  preset: CameraPreset,
  ctx: FindOsnapHitContext,
): SnapHit | null {
  const a = ctx.aids;
  if (!a.osnap) return null;
  const filters = a.osnapFilters;
  const enabled = (kind: OsnapKind): boolean => osnapFilterEnabled(filters, kind);
  if (OSNAP_ORDER.every((k) => !enabled(k))) return null;
  const pane = ctx.panes.get(preset);
  const el = ctx.canvasWrapEl;
  if (!pane || !el) return null;
  pane.camera.updateMatrixWorld();
  pane.camera.updateProjectionMatrix();
  const rect = el.getBoundingClientRect();
  if (rect.width === 0 || rect.height === 0) return null;
  const paneRect = (ctx.paneRectForPreset?.(preset,rect.width,rect.height)??paneRectForLayout(ctx.layout,preset,rect.width,rect.height));
  if(paneRect.width<=0||paneRect.height<=0)return null;
  const pointerX = clientX - rect.left;
  const pointerY = clientY - rect.top;
  // Keep the pointer and its aperture in the same pane. The candidate
  // may be on the border, but must not be in an adjacent view.
  if (!(pointerX >= paneRect.left && pointerX <= paneRect.left + paneRect.width &&
        pointerY >= paneRect.top && pointerY <= paneRect.top + paneRect.height)) return null;
  const isPerspective = pane.camera instanceof THREE.PerspectiveCamera;
  const camDir = pane.camera.getWorldDirection(new THREE.Vector3());
  const v = new THREE.Vector3();
  const toPoint = new THREE.Vector3();
  const osnapRadiusPx = finiteOr(ctx.options?.modelingAids.osnapRadiusPx, 14) > 0 ? finiteOr(ctx.options?.modelingAids.osnapRadiusPx, 14) : 14;
  const guard = resolvePrecisionGuard(ctx.options);
  type OsnapCandidateHit = {
    point: [number, number, number];
    screenX: number;
    screenY: number;
    dist2: number;
    camDepth: number;
    near?: {segment:SnapSegment;t:number};
  };
  const projectHit = (point: [number, number, number]): OsnapCandidateHit | null => {
    v.set(point[0], point[1], point[2]);
    // Depth is along the viewing direction, not radial distance to the eye.
    // Coplanar details in Top/Front/Right must compete on pixels alone.
    const camDepth = camDir.dot(toPoint.copy(v).sub(pane.camera.position));
    if (isPerspective && camDepth <= 0) return null;
    const p = v.project(pane.camera);
    if (!(Math.abs(p.x) <= 1 && Math.abs(p.y) <= 1 && p.z >= -1 && p.z <= 1)) return null;
    const sx = paneRect.left + ((p.x + 1) / 2) * paneRect.width;
    const sy = paneRect.top + ((1 - p.y) / 2) * paneRect.height;
    const dx = sx - pointerX;
    const dy = sy - pointerY;
    const dist2 = dx * dx + dy * dy;
    if (dist2 > osnapRadiusPx * osnapRadiusPx) return null;
    return { point: [point[0], point[1], point[2]], screenX: sx, screenY: sy, dist2, camDepth };
  };
  const byKind = new Map<Exclude<OsnapKind, "Grid">, OsnapCandidateHit[]>();
  let nearestDiscrete2 = Infinity;
  const pushHit = (kind: Exclude<OsnapKind, "Grid">, hit: OsnapCandidateHit) => {
    if (kind !== "Near") nearestDiscrete2 = Math.min(nearestDiscrete2, hit.dist2);
    const list = byKind.get(kind);
    if (list) list.push(hit);
    else byKind.set(kind, [hit]);
  };
  const acceptDiscrete=(cand:SnapCandidate)=>{
    if (!enabled(cand.kind)) return;
    const hit=projectHit(cand.point);
    if (hit && (!ctx.acceptCandidate||ctx.acceptCandidate(cand))) pushHit(cand.kind,hit);
  };
  if(ctx.experimentalPackedDiscrete)
    ctx.experimentalPackedDiscrete(pane.camera,paneRect,pointerX,pointerY,osnapRadiusPx,acceptDiscrete);
  else visitSnapPointAperture(ctx.snapCandidates,pane.camera,paneRect,pointerX,pointerY,osnapRadiusPx,acceptDiscrete);

  if(ctx.transientCandidates)visitSnapPointAperture(ctx.transientCandidates,pane.camera,paneRect,pointerX,pointerY,osnapRadiusPx,acceptDiscrete);
  ctx.transientPointVisitor?.(pane.camera,paneRect,pointerX,pointerY,osnapRadiusPx,acceptDiscrete);

  const prev = ctx.prevPoint ?? null;

  /* Near/Int/Perp/Tan are solved on curve segments near the cursor. */
  const segments = ctx.snapSegments ?? [];
  // Near is last in OSNAP_ORDER and does not affect the discrete slack
  // budget. Any admitted discrete point guarantees a discrete winner,
  // even if a subsequent segment-derived Int/Perp/Tan beats that point.
  const solveNear = enabled("Near") && nearestDiscrete2 === Infinity;
  const wantSolve = solveNear || enabled("Int") || (enabled("Perp") && prev !== null);
  if (wantSolve && (hasSnapSegments(segments)||hasSnapSegments(ctx.transientSegments)||ctx.transientSegmentVisitor)) {
    /* 3D ray-to-segment cone filter so elevated edges (Z != 0) are never
       dropped by a flat construction-plane intersection at grazing angles. */
    const ndc = new THREE.Vector2(
      ((pointerX - paneRect.left) / paneRect.width) * 2 - 1,
      -(((pointerY - paneRect.top) / paneRect.height) * 2 - 1),
    );
    const ray = new THREE.Raycaster();
    ray.setFromCamera(ndc, pane.camera);
    const safeH = Math.max(1, paneRect.height * (pane.camera.zoom || 1));
    const perspScale = isPerspective
      ? (2 * Math.tan(THREE.MathUtils.degToRad((pane.camera as THREE.PerspectiveCamera).fov) * 0.5)) / safeH
      : 0;
    const orthoPxWorld = !isPerspective
      ? Math.abs((pane.camera as THREE.OrthographicCamera).top - (pane.camera as THREE.OrthographicCamera).bottom) / safeH
      : 0;
    const segA = new THREE.Vector3();
    const segB = new THREE.Vector3();
    const ptOnRay = new THREE.Vector3();
    const ptOnSeg = new THREE.Vector3();

    interface SegDist { seg: SnapSegment; dist: number }
    // Keep the same stable nearest 64 without sorting every visible CAD segment.
    const window: SegDist[] = [];
    const limit = 64;
    const search=(radius:number)=>{
      const pixels=()=>window.length===limit?window[limit-1].dist:radius;
      const accept=(seg:SnapSegment)=>{
        const d2 = ray.ray.distanceSqToSegment(
          segA.set(seg.a[0], seg.a[1], seg.a[2]),
          segB.set(seg.b[0], seg.b[1], seg.b[2]),
          ptOnRay,
          ptOnSeg,
        );
        const depth = ptOnRay.sub(ray.ray.origin).dot(ray.ray.direction);
        if (isPerspective && !(depth > pane.camera.near * 0.5)) return;
        const pxWorld = isPerspective ? Math.max(1e-6, depth * perspScale) : Math.max(1e-6, orthoPxWorld);
        const maxWorld = radius * pxWorld;
        if (!(d2 <= maxWorld * maxWorld)) return;
        const dist = Math.sqrt(d2) / pxWorld;
        if (window.length === limit && dist >= window[limit - 1].dist) return;
        // Upper bound preserves drawing order on ties, including at the cutoff.
        let lo = 0, hi = window.length;
        while (lo < hi) {
          const mid = (lo + hi) >>> 1;
          if (window[mid].dist <= dist) lo = mid + 1;
          else hi = mid;
        }
        if (window.length === limit) window.pop();
        window.splice(lo, 0, { seg, dist });
      };
      visitSegmentAperture(segments,ray.ray,pixels,perspScale,orthoPxWorld,accept);
      if(ctx.transientSegments)visitSegmentAperture(ctx.transientSegments,ray.ray,pixels,perspScale,orthoPxWorld,accept);
      ctx.transientSegmentVisitor?.(ray.ray,pixels,perspScale,orthoPxWorld,accept);
    };

    // The previous cutoff predicts a starting radius only. A complete
    // window proves all outside segments rank lower. On leaving dense
    // geometry, restart in drawing order with the full aperture.
    const full=osnapRadiusPx*4;
    const prior=recentCutoff.get(segments);
    const radius=prior===undefined?full:Math.min(full,prior+1);
    search(radius);
    if(radius<full&&window.length<limit){
      window.length=0;
      search(full);
    }
    if(window.length===limit)recentCutoff.set(segments,window[limit-1].dist);
    else recentCutoff.delete(segments);

    if (solveNear) {
      for (const r of window) {
        const nearest=projectedNearSegment(r.seg,pane.camera,{x:pointerX,y:pointerY},paneRect);
        if (nearest) {
          const snappedT = guard.enabled ? snapNearSegmentParam(nearest.t, enabled("End"), enabled("Mid")) : nearest.t;
          const pt: [number, number, number] = snappedT !== nearest.t
            ? [
                r.seg.a[0] + (r.seg.b[0] - r.seg.a[0]) * snappedT,
                r.seg.a[1] + (r.seg.b[1] - r.seg.a[1]) * snappedT,
                r.seg.a[2] + (r.seg.b[2] - r.seg.a[2]) * snappedT,
              ]
            : nearest.point;
          const hit=projectHit(pt);
          if (hit) {
            if (ctx.certifyNear) hit.near={segment:r.seg,t:snappedT};
            pushHit("Near", hit);
          }
        }
      }
    }
    if (enabled("Perp") && prev) {
      const prevVec = new THREE.Vector3(prev[0], prev[1], prev[2]);
      for (const r of window.slice(0, 16)) {
        const ab = new THREE.Vector3(r.seg.b[0] - r.seg.a[0], r.seg.b[1] - r.seg.a[1], r.seg.b[2] - r.seg.a[2]);
        const len2 = ab.lengthSq();
        if (!(len2 > 0 && Number.isFinite(len2))) continue;
        const ap = prevVec.clone().sub(new THREE.Vector3(r.seg.a[0], r.seg.a[1], r.seg.a[2]));
        const t = ap.dot(ab) / len2;
        // A clamped endpoint is not a perpendicular foot. Let End/Near
        // handle an out-of-segment projection under their own filters.
        if (!(t >= 0 && t <= 1)) continue;
        const foot: [number, number, number] = [r.seg.a[0] + ab.x * t, r.seg.a[1] + ab.y * t, r.seg.a[2] + ab.z * t];
        const hit = projectHit(foot);
        if (hit) pushHit("Perp", hit);
      }
    }
    if (enabled("Int")) {
      for (let i = 0; i < window.length; i++) {
        for (let j = i + 1; j < window.length; j++) {
          const s1 = window[i].seg;
          const s2 = window[j].seg;
          /* Segments sharing a joint meet at an End/Point, not an Int. */
          const touch = (p: [number, number, number], q: [number, number, number]) =>
            Math.hypot(p[0] - q[0], p[1] - q[1], p[2] - q[2]) < 1e-9;
          if (touch(s1.a, s2.a) || touch(s1.a, s2.b) || touch(s1.b, s2.a) || touch(s1.b, s2.b)) continue;
          const intersection = trueSegmentIntersection(s1,s2);
          const hit = intersection && projectHit(intersection);
          if (hit) pushHit("Int", hit);
        }
      }
    }
  }
  if (enabled("Tan") && prev) {
    /* Tangent points from prevPoint onto closed circular/elliptical loops
       and open circular arcs. Segments are grouped by owning curve. */
    const loops = new Map<number, [number, number, number][]>();
    const openArcs = new Map<number, [number, number, number][]>();
    for (const seg of segments) {
      if (seg.curveIndex == null || seg.curveIndex < 0) continue;
      const key = seg.curveIndex;
      if (seg.closedCurve) {
        const loop = loops.get(key);
        if (loop) loop.push(seg.a);
        else loops.set(key, [seg.a]);
      } else if (seg.curve && !seg.curve.cadNonCircularArc && (seg.curve.kind === "Arc" || seg.curve.kind === "Circle")) {
        const pts = openArcs.get(key);
        if (pts) pts.push(seg.b);
        else openArcs.set(key, [seg.a, seg.b]);
      }
    }
    for (const loop of [...loops.values(), ...openArcs.values()]) {
      if (loop.length < 3) continue;
      const circle = circleOfPoints(loop);
      if (!circle) continue;
      for (const tp of tangentPointsOnCircle(prev, circle.center, circle.radius, circle.normal)) {
        const hit = projectHit(tp);
        if (hit) pushHit("Tan", hit);
      }
    }
  }

  // TOMO3D policy: retain the existing kind order only within 2 CSS px
  // of the nearest discrete snap. Near is a continuous fallback, never
  // the reference that would suppress a preferred discrete candidate.
  const kindSlackPx = guard.enabled ? Math.min(osnapRadiusPx * 0.6, 6) : 2;
  const discreteLimit2 = (Math.sqrt(nearestDiscrete2) + kindSlackPx) ** 2;
  // Within one kind, choose the nearest
  // CSS-pixel location, then the frontmost indistinguishable detail. A
  // remote third depth must not rescale the contest. Anchor the cluster
  // once: a chain of half-pixel neighbours must not pull the result away.
  const overlapPx = 0.5;
  const screenOrder = (a: OsnapCandidateHit, b: OsnapCandidateHit) =>
    a.dist2 - b.dist2 || a.screenX - b.screenX || a.screenY - b.screenY;
  for (const kind of OSNAP_ORDER) {
    const candidates = byKind.get(kind);
    if (!candidates?.length) continue;
    let anchor = candidates[0];
    for (const c of candidates) {
      if (screenOrder(c, anchor) < 0) anchor = c;
    }
    if (kind !== "Near" && anchor.dist2 > discreteLimit2) continue;
    let best = anchor;
    for (const c of candidates) {
      if (kind !== "Near" && c.dist2 > discreteLimit2) continue;
      const dx = c.screenX - anchor.screenX, dy = c.screenY - anchor.screenY;
      if (dx * dx + dy * dy > overlapPx * overlapPx) continue;
      if (c.camDepth < best.camDepth ||
          (c.camDepth === best.camDepth && screenOrder(c, best) < 0)) best = c;
    }
    const {point,near,screenX,screenY} = best;
    const pencilEdge = near && ctx.certifyNear?.(near.segment,point,near.t);
    return {point,kind,screenX,screenY,...(pencilEdge ? {pencilEdge} : {})};
  }
  return null;
}

export interface ComputeInteractivePointContext {
  cplane?: CPlaneState;
  /** Fixed normal-axis coordinate of the sheet currently being traced. */
  referenceFixedCoordinate?: number;
  session: InteractiveSessionState | null;
  panes: Map<CameraPreset, OsnapPaneLike>;
  aids: ModelingAids;
  options: RhinoOptionsState | undefined;
  layout: ViewportLayout;
  canvasWrapEl: HTMLDivElement | null;
  paneRectForPreset?: (preset:CameraPreset,w:number,h:number)=>PaneRect;
  ndcForClient: (clientX: number, clientY: number, preset: CameraPreset) => THREE.Vector2 | null;
  findOsnapHit: (clientX: number, clientY: number, preset: CameraPreset) => SnapHit | null;
  findSurfaceHit?: (clientX: number, clientY: number, preset: CameraPreset) => [number, number, number] | null;
}

/** Ordinary lines only. Named views, sheet traces and face drawings own their constraints. */
export function usesLineCPlane(preset: CameraPreset, session: InteractiveSessionState, cp?: CPlaneState) {
  return preset === "perspective" && !!cp && session.pickConstraint.kind === "cplane" &&
    (session.commandName === "Line" || session.commandName === "Polyline") &&
    !session.facePlane && !session.unitCell && !session.componentTransform &&
    !isDefaultWorldTopCPlane(cp);
}

export function commandDrawingFrame(preset: CameraPreset, session: InteractiveSessionState, cp?: CPlaneState) {
  if(session.exactBoxPlane)return session.exactBoxPlane;
  const pf = session.viewportPointFrame;
  if (pf?.anyPane) {
    const base = pf.basePlane ?? pf.plane;
    if ((preset === "front" || preset === "back" || preset === "right" || preset === "left") && isDefaultWorldTopCPlane(base)) {
      return undefined;
    }
    return pf.plane;
  }
  return pf?.plane ?? session.centerArcPlane ?? session.rectanglePlane ?? (usesLineCPlane(preset,session,cp) ? cp : undefined);
}

/** Shift temporarily inverts Ortho without changing the saved modeling aid. */
export function pointerOrtho(ortho: boolean, shift: boolean) {
  return Boolean(ortho) !== Boolean(shift);
}

export function computeInteractivePoint(
  clientX: number,
  clientY: number,
  preset: CameraPreset,
  shiftKey: boolean,
  ctx: ComputeInteractivePointContext,
): { point: [number, number, number]; snap: SnapHit | null; gridAdjusted?: true } | null {
  const session = ctx.session;
  const pane = ctx.panes.get(preset);
  if (!session || !pane) return null;
  const ndc = ctx.ndcForClient(clientX, clientY, preset);
  if (!ndc) return null;
  const ray = new THREE.Raycaster();
  ray.setFromCamera(ndc, pane.camera);
  const a = ctx.aids;
  const guard = resolvePrecisionGuard(ctx.options);
  const step = a.gridSnapStep;

  if (session.pickConstraint.kind === "surface-distance") {
    const {basePoint,axis} = session.pickConstraint;
    if(session.exactBoxPlane&&a.osnap){
      const snap=ctx.findOsnapHit(clientX,clientY,preset);
      if(snap){
        const h=dotPt([snap.point[0]-basePoint[0],snap.point[1]-basePoint[1],snap.point[2]-basePoint[2]],axis);
        if(session.commandName!=="Box"||Math.abs(h)>1e-6){
          const point:[number,number,number]=[basePoint[0]+h*axis[0],basePoint[1]+h*axis[1],basePoint[2]+h*axis[2]];
          return point.every(Number.isFinite)?{point,snap}:null;
        }
      }
    }
    const point=surfaceDistancePoint(basePoint,axis,ray.ray,a.gridSnap?step:0);
    if(point)return {point,snap:null};
    if(session.exactBoxPlane&&session.commandName==="Box"){
      const axisVec=new THREE.Vector3(...axis);
      if(Math.abs(ray.ray.direction.dot(axisVec))>0.999){
        const baseVec=new THREE.Vector3(...basePoint);
        const hit=new THREE.Vector3();
        if(ray.ray.intersectPlane(new THREE.Plane().setFromNormalAndCoplanarPoint(axisVec,baseVec),hit)!==null&&
           hit.clone().sub(ray.ray.origin).dot(ray.ray.direction)>0){
          let h=hit.distanceTo(baseVec);
          if(a.gridSnap&&step>0)h=Math.round(h/step)*step;
          if(h>1e-9)return {point:[basePoint[0]+axis[0]*h,basePoint[1]+axis[1]*h,basePoint[2]+axis[2]*h],snap:null};
        }
      }
    }
    return null;
  }

  /* Osnap FIRST — before any plane intersection, in every constraint.
     A snapped 3D point keeps its true height instead of being flattened
     onto the construction plane (the old cplane bug). */
  let snap = ctx.findOsnapHit(clientX, clientY, preset);
  if (
    !snap &&
    a.osnap &&
    !pointerOrtho(a.ortho, shiftKey) &&
    !a.gridSnap &&
    osnapFilterEnabled(a.osnapFilters, "Near") &&
    session.pickConstraint.kind === "cplane" &&
    !(session.commandName === "Scale1D" && session.pickedPoints.length === 2) &&
    !(session.commandName === "Rotate3D" && session.pickedPoints.length === 3) &&
    (session.exactPencilReset || ((preset === "perspective" || preset === "isometric") &&
    (!session.viewportPointFrame || isDefaultWorldTopCPlane(session.viewportPointFrame.plane)))) &&
    !session.centerArcPlane &&
    !session.rectanglePlane
  ) {
    const surfacePoint = ctx.findSurfaceHit?.(clientX, clientY, preset) ?? null;
    if (surfacePoint) {
      const rect = ctx.canvasWrapEl?.getBoundingClientRect();
      const screen = rect
        ? projectToContainer(
            new THREE.Vector3(surfacePoint[0], surfacePoint[1], surfacePoint[2]),
            pane.camera,
            (ctx.paneRectForPreset?.(preset,rect.width,rect.height)??paneRectForLayout(ctx.layout,preset,rect.width,rect.height)),
          )
        : null;
      snap = { kind: "Near", point: surfacePoint, screenX: screen?.x, screenY: screen?.y };
    }
  }
  const isFrontBack = preset === "front" || preset === "back";
  const isRightLeft = preset === "right" || preset === "left";
  const applyGuard = (
    pt: [number, number, number],
    hitSnap: SnapHit | null,
    orthoFlag: boolean,
  ): { point: [number, number, number]; snap: SnapHit | null } => {
    if (!guard.enabled) return { point: pt, snap: hitSnap };
    const radialStep2 = session.pickedPoints.length === 2 &&
      (session.commandName === "Rotate" || session.commandName === "Scale" ||
       session.commandName === "Scale1D" || session.commandName === "Scale2D");
    const anchor = session.commandName === "Rotate3D" && session.pickedPoints.length >= 2
      ? null
      : radialStep2
        ? session.pickedPoints[0]!
        : session.pickedPoints.length > 0 ? session.pickedPoints[session.pickedPoints.length - 1]! : null;
    const effectiveFrame = frame ?? (isFrontBack ? WORLD_FRONT_CPLANE : isRightLeft ? WORLD_RIGHT_CPLANE : ctx.cplane);
    const res = stabilizePickedPoint({
      point: pt,
      snap: hitSnap,
      anchor,
      cplane: effectiveFrame,
      commandName: session.commandName,
      pickedCount: session.pickedPoints.length,
      guard,
      orthoActive: orthoFlag,
    });
    if (res.adjusted && res.snap && ctx.canvasWrapEl) {
      const elRect = ctx.canvasWrapEl.getBoundingClientRect();
      const pr = ctx.paneRectForPreset?.(preset, elRect.width, elRect.height)
        ?? paneRectForLayout(ctx.layout, preset, elRect.width, elRect.height);
      const projected = projectToContainer(new THREE.Vector3(...res.point), pane.camera, pr);
      if (projected) {
        return { point: res.point, snap: { ...res.snap, screenX: projected.x, screenY: projected.y } };
      }
    }
    return { point: res.point, snap: res.snap };
  };

  /* Planar: lock the normal coordinate to the previous point.
     Box base corners must stay coplanar with corner 1 even when Planar is off,
     because exact v2 rejects non-coplanar base corners after previewing them. */
  const cellHeight = session.stepIndex===5 ? session.unitCell : undefined;
  const boxBaseCorner = session.commandName === "Box" && session.pickedPoints.length === 1 &&
    session.pickConstraint.kind === "cplane";
  const planarPrev = !cellHeight && (a.planar || boxBaseCorner) && session.pickedPoints.length > 0
    ? session.pickedPoints[session.pickedPoints.length - 1]
    : null;
  let frame: CPlaneState | undefined;
  const drawingFrame = ctx.referenceFixedCoordinate === undefined ? commandDrawingFrame(preset,session,ctx.cplane) : undefined;
  if (drawingFrame) {
    const { xAxis, yAxis, origin } = drawingFrame;
    const area = Math.hypot(...crossPt(xAxis, yAxis));
    const scale = Math.hypot(...xAxis) * Math.hypot(...yAxis);
    if (!origin.every(Number.isFinite) || !Number.isFinite(area) || area < Math.max(1e-9, scale * 1e-12)) return null;
    frame = normalizeCPlane(drawingFrame);
    const fixedPoint = session.centerArcPlane ? undefined : session.rectanglePlane ? session.pickedPoints[0] : planarPrev;
    if (fixedPoint) {
      // Move only along the normal; do not shift the local grid origin in U/V.
      const normal = new THREE.Vector3(...cplaneZAxis(frame));
      const offset = new THREE.Vector3(...fixedPoint).sub(new THREE.Vector3(...origin)).dot(normal);
      frame.origin = new THREE.Vector3(...origin).addScaledVector(normal, offset).toArray();
      if (snap && !a.osnapProject && !session.exactBoxPlane) {
        const {u,v} = projectToCPlane(frame, snap.point);
        snap = { ...snap, point: cplanePointToWorld(frame, u, v) };
      }
    }
  } else if (snap && !a.osnapProject && planarPrev) {
    const axis=isFrontBack?1:isRightLeft?0:2;
    if(snap.point[axis]!==planarPrev[axis]) {
      const point:[number,number,number]=[...snap.point];point[axis]=planarPrev[axis];
      snap={...snap,point};
    }
  }

  if (snap && a.osnap && a.osnapProject && snap.kind !== "Grid") {
    const panePlane = isFrontBack ? WORLD_FRONT_CPLANE : isRightLeft ? WORLD_RIGHT_CPLANE : WORLD_TOP_CPLANE;
    const useConfigured = ctx.cplane && (!isDefaultWorldTopCPlane(ctx.cplane) || preset === "perspective");
    let targetFrame = frame ?? normalizeCPlane(useConfigured ? ctx.cplane! : panePlane);
    if (!frame && (planarPrev || ctx.referenceFixedCoordinate !== undefined)) {
      const normal = new THREE.Vector3(...cplaneZAxis(targetFrame));
      const origin = new THREE.Vector3(...targetFrame.origin);
      const traceAxis = isFrontBack ? 1 : isRightLeft ? 0 : 2;
      const reference = planarPrev ? new THREE.Vector3(...planarPrev) : origin.clone().setComponent(traceAxis,ctx.referenceFixedCoordinate!);
      targetFrame = {...targetFrame,origin:origin.addScaledVector(normal, reference.sub(origin).dot(normal)).toArray()};
    }
    const sourcePoint = snap.point;
    const {u,v} = projectToCPlane(targetFrame, sourcePoint);
    let point = cplanePointToWorld(targetFrame, u, v);
    if (session.pickConstraint.kind === "height") {
      const [x,y] = session.pickConstraint.basePoint;
      point = [x,y,point[2]];
    }
    const {screenX,screenY}=snap;
    const rect=ctx.canvasWrapEl?.getBoundingClientRect();
    const screen=rect && projectToContainer(new THREE.Vector3(...point),pane.camera,
      (ctx.paneRectForPreset?.(preset,rect.width,rect.height)??paneRectForLayout(ctx.layout,preset,rect.width,rect.height)));
    // A certificate at the source edge is not valid for this projected result.
    snap = {kind:snap.kind,point,sourcePoint,screenX:screen?.x,screenY:screen?.y,
      ...(screenX!==undefined&&screenY!==undefined?{sourceScreen:{x:screenX,y:screenY}}:{})};
  }

  if (session.pickConstraint.kind === "height") {
    const base = session.pickConstraint.basePoint;
    if (snap && (session.commandName !== "Box" || Math.abs(snap.point[2] - base[2]) > 1e-6)) {
      /* Roof-corner Z wins: keep base X/Y, snap height straight to it. */
      return { point: [base[0], base[1], snap.point[2]], snap };
    }
    const camDir = pane.camera.getWorldDirection(new THREE.Vector3());
    /* Vertical plane through basePoint, normal = horizontal camera forward. */
    const normal = new THREE.Vector3(camDir.x, camDir.y, 0);
    if (normal.lengthSq() < 1e-8) {
      /* Top/Bottom view looks along Z: map radial drag distance to positive height for Box. */
      if (session.commandName === "Box") {
        const xyHit = new THREE.Vector3();
        if (ray.ray.intersectPlane(new THREE.Plane(new THREE.Vector3(0, 0, 1), -base[2]), xyHit) !== null &&
            xyHit.clone().sub(ray.ray.origin).dot(ray.ray.direction) > 0) {
          let h = Math.hypot(xyHit.x - base[0], xyHit.y - base[1]);
          if (a.gridSnap && step > 0) h = Math.round(h / step) * step;
          if (h > 1e-9) return { point: [base[0], base[1], base[2] + h], snap: null };
        }
      }
      return { point: [base[0], base[1], base[2]], snap: null };
    }
    normal.normalize();
    const baseVec = new THREE.Vector3(base[0], base[1], base[2]);
    const plane = new THREE.Plane(normal, -normal.dot(baseVec));
    const hit = new THREE.Vector3();
    const heightHitOk =
      ray.ray.intersectPlane(plane, hit) !== null &&
      hit.clone().sub(ray.ray.origin).dot(ray.ray.direction) > 0;
    if (!heightHitOk) {
      return { point: [base[0], base[1], base[2]], snap: null };
    }
    let z = hit.z;
    if (a.gridSnap && step > 0) z = Math.round(z / step) * step;
    return { point: [base[0], base[1], z], snap: null };
  }

  if (snap) return applyGuard([snap.point[0], snap.point[1], snap.point[2]], snap, pointerOrtho(a.ortho, shiftKey));

  const picked = session.pickedPoints;
  const rotateStep2 = session.commandName === "Rotate" && picked.length === 2;
  const last = picked.length > 0 ? (rotateStep2 ? picked[0]! : picked[picked.length - 1]!) : null;
  if (session.commandName === "Scale1D" && picked.length === 2) {
    const [base, reference] = picked;
    const dir = new THREE.Vector3(...reference!).sub(new THREE.Vector3(...base!));
    if (dir.lengthSq() > 1e-24) {
      let axis = dir.normalize().toArray();
      if (guard.enabled) axis = canonicalizeDirection(axis, guard.angleDeg, frame ?? ctx.cplane);
      const point = surfaceDistancePoint(base!, axis, ray.ray, a.gridSnap ? step : 0);
      if (point) return { point, snap: null };
      if (session.componentTransform) return null;
    }
  }
  if (session.commandName === "Rotate3D" && picked.length >= 2) {
    const p0 = new THREE.Vector3(...picked[0]!);
    const p1 = new THREE.Vector3(...picked[1]!);
    const axisVec = p1.clone().sub(p0);
    if (axisVec.lengthSq() > 1e-24) {
      const u = axisVec.normalize();
      const hasRef = picked.length >= 3;
      const p2 = hasRef ? new THREE.Vector3(...picked[2]!) : null;
      const axisFoot = p2 ? p0.clone().addScaledVector(u, p2.clone().sub(p0).dot(u)) : p0.clone();
      const planePoint = p2 ?? p0;
      const rotPlane = new THREE.Plane().setFromNormalAndCoplanarPoint(u, planePoint);
      if (Math.abs(ray.ray.direction.dot(u)) > 1e-6) {
        const rotHit = new THREE.Vector3();
        const hitOk = ray.ray.intersectPlane(rotPlane, rotHit) !== null &&
          rotHit.clone().sub(pane.camera.position).dot(ray.ray.direction) > 0 &&
          rotHit.distanceTo(pane.camera.position) < 4000;
        if (hitOk) {
          if (hasRef && p2 && pointerOrtho(a.ortho, shiftKey)) {
            const refVec = p2.clone().sub(axisFoot);
            const curVec = rotHit.clone().sub(axisFoot);
            const refLen = refVec.length();
            const curLen = curVec.length();
            const orthoDegRaw = finiteOr(ctx.options?.modelingAids.orthoAngleDeg, 90);
            const orthoDeg = orthoDegRaw > 0 ? orthoDegRaw : 90;
            if (refLen > 1e-9 && curLen > 1e-9) {
              const e1 = refVec.clone().divideScalar(refLen);
              const e2 = new THREE.Vector3().crossVectors(u, e1).normalize();
              const ang = Math.atan2(curVec.dot(e2), curVec.dot(e1));
              const snappedDeg = Math.round(THREE.MathUtils.radToDeg(ang) / orthoDeg) * orthoDeg;
              const rad = THREE.MathUtils.degToRad(snappedDeg);
              rotHit.copy(axisFoot)
                .addScaledVector(e1, Math.cos(rad) * curLen)
                .addScaledVector(e2, Math.sin(rad) * curLen);
            }
          }
          return { point: [rotHit.x, rotHit.y, rotHit.z], snap: null };
        }
      }
    }
  }
  // Resolve the rectangular array height along its actual 3D cell normal.
  if (cellHeight && picked.length === 2) {
    const base = new THREE.Vector3(...picked[0]!);
    const axis = new THREE.Vector3(...cplaneZAxis(cellHeight.plane));
    const { origin, direction } = ray.ray;
    const cos = direction.dot(axis);
    const denom = 1 - cos * cos;
    if (denom < 1e-10) return null; // End-on view: use another pane or type length.
    const offset = origin.clone().sub(base);
    let distance = (offset.dot(axis) - cos * offset.dot(direction)) / denom;
    if (a.gridSnap && step > 0) distance = Math.round(distance / step) * step;
    const end = base.addScaledVector(axis, distance);
    if (end.clone().sub(origin).dot(direction) <= 0) return null;
    return { point: [end.x, end.y, end.z], snap: null };
  }
  const fixedReference = ctx.referenceFixedCoordinate;
  const zPlane = fixedReference ?? ((a.planar || boxBaseCorner) && last ? last[2] : 0);
  /* Pane-aware construction plane when no object snap hits:
     front -> XZ (y = last?.y ?? 0), right -> YZ (x = last?.x ?? 0),
     top & perspective -> XY (z = zPlane). Ortho/Grid act on the plane's
     own two axes (u, v); the third coordinate stays on the plane. */
  let plane: THREE.Plane;
  if (frame) {
    plane = new THREE.Plane().setFromNormalAndCoplanarPoint(
      new THREE.Vector3(...cplaneZAxis(frame)), new THREE.Vector3(...frame.origin));
    if (Math.abs(ray.ray.direction.dot(plane.normal)) <= 1e-12) return null;
  } else if (isFrontBack) {
    plane = new THREE.Plane(new THREE.Vector3(0, 1, 0), -(fixedReference ?? last?.[1] ?? 0));
  } else if (isRightLeft) {
    plane = new THREE.Plane(new THREE.Vector3(1, 0, 0), -(fixedReference ?? last?.[0] ?? 0));
  } else {
    plane = new THREE.Plane(new THREE.Vector3(0, 0, 1), -zPlane);
  }

  const camPos = pane.camera.position.clone();
  const rayDir = ray.ray.direction.clone();
  const anchorVec = last
    ? new THREE.Vector3(last[0], last[1], last[2])
    : pane.target.clone();
  const isFrontOfCamera = (h: THREE.Vector3): boolean =>
    h.clone().sub(camPos).dot(rayDir) > 0 && h.distanceTo(camPos) < 4000;
  const hit = new THREE.Vector3();
  let hasHit = ray.ray.intersectPlane(plane, hit) !== null && isFrontOfCamera(hit);
  // Clip depth is along the camera's forward axis, not distance along
  // the cursor ray. Grid and Ortho can move the hit behind the near plane.
  const inFrameDepth = (p: THREE.Vector3) => {
    const depth = -p.clone().applyMatrix4(pane.camera.matrixWorldInverse).z;
    return Number.isFinite(depth) && depth >= pane.camera.near && depth <= pane.camera.far;
  };
  if (frame && (!hasHit || !inFrameDepth(hit))) return null;
  if (!hasHit) {
    /* Looking above the horizon (or parallel): fall back to a
       camera-facing plane through the anchor so picking never fails. */
    const camDir = pane.camera.getWorldDirection(new THREE.Vector3());
    const fallbackPlane = new THREE.Plane().setFromNormalAndCoplanarPoint(camDir, anchorVec);
    const fbHit = new THREE.Vector3();
    if (ray.ray.intersectPlane(fallbackPlane, fbHit) !== null && isFrontOfCamera(fbHit)) {
      hit.copy(fbHit);
      hasHit = true;
    } else {
      return { point: [anchorVec.x, anchorVec.y, anchorVec.z], snap: null };
    }
  }

  function toUV(p: CPlanePt): [number, number] {
    if (frame) {
      const {u, v} = projectToCPlane(frame, p);
      return [u, v];
    }
    if (isRightLeft) return [p[1], p[2]];
    return [p[0], isFrontBack ? p[2] : p[1]];
  }
  let [u, v] = toUV(hit.toArray());
  const fixed = isFrontBack ? hit.y : isRightLeft ? hit.x : !frame && (a.planar || boxBaseCorner) && last ? last[2] : hit.z;
  const lastPair = last ? toUV(last) : null;
  let lockAxis: "u" | "v" | null = null;
  let orthoLockedPoint: [number, number] | null = null;
  /* Shift temporarily toggles Ortho, exactly like Rhino. Angle snap honours
     options.modelingAids.orthoAngleDeg (15/30/45/90, default 90). */
  const orthoActive = pointerOrtho(a.ortho,shiftKey);
  const orthoAngleDegRaw = finiteOr(ctx.options?.modelingAids.orthoAngleDeg, 90);
  const orthoAngleDeg = orthoAngleDegRaw > 0 ? orthoAngleDegRaw : 90;
  if(boxBaseCorner&&shiftKey&&lastPair){
    const du=u-lastPair[0],dv=v-lastPair[1],size=Math.max(Math.abs(du),Math.abs(dv));
    u=lastPair[0]+Math.sign(du||1)*size;v=lastPair[1]+Math.sign(dv||1)*size;
  } else if (orthoActive && rotateStep2 && lastPair) {
    const refPair = toUV(picked[1]!);
    const refDx = refPair[0] - lastPair[0];
    const refDy = refPair[1] - lastPair[1];
    const curDx = u - lastPair[0];
    const curDy = v - lastPair[1];
    const curLen = Math.hypot(curDx, curDy);
    if (Math.hypot(refDx, refDy) > 1e-9 && curLen > 1e-9) {
      const refAng = Math.atan2(refDy, refDx);
      const curAng = Math.atan2(curDy, curDx);
      const deltaDeg = THREE.MathUtils.radToDeg(curAng - refAng);
      const snappedDelta = Math.round(deltaDeg / orthoAngleDeg) * orthoAngleDeg;
      const rad = refAng + THREE.MathUtils.degToRad(snappedDelta);
      u = lastPair[0] + Math.cos(rad) * curLen;
      v = lastPair[1] + Math.sin(rad) * curLen;
      orthoLockedPoint = [u, v];
    }
  } else if (orthoActive && lastPair) {
    const [lastU, lastV] = lastPair;
    if (orthoAngleDeg >= 89) {
      if (!boxBaseCorner) {
        if (Math.abs(u - lastU) >= Math.abs(v - lastV)) {
          v = lastV;
          lockAxis = "v";
        } else {
          u = lastU;
          lockAxis = "u";
        }
      }
    } else {
      const dx0 = u - lastU;
      const dy0 = v - lastV;
      const len0 = Math.hypot(dx0, dy0);
      if (len0 > 1e-9) {
        const ang = Math.atan2(dy0, dx0);
        const snapped = Math.round(THREE.MathUtils.radToDeg(ang) / orthoAngleDeg) * orthoAngleDeg;
        const rad = THREE.MathUtils.degToRad(snapped);
        u = lastU + Math.cos(rad) * len0;
        v = lastV + Math.sin(rad) * len0;
        orthoLockedPoint = [u, v];
      }
    }
  }

  // Grid Snap owns quantization; the Osnap Grid filter only controls the
  // badge. In particular, default Osnap filters cannot re-enable Grid Snap.
  const gridActive = a.gridSnap && step > 0;
  const beforeGridU = u, beforeGridV = v;
  if (gridActive) {
    u = Math.round(u / step) * step;
    v = Math.round(v / step) * step;
    /* Keep the Ortho-locked coordinate exact after grid snapping. */
    if (lockAxis === "u" && lastPair) u = lastPair[0];
    if (lockAxis === "v" && lastPair) v = lastPair[1];
    if (orthoLockedPoint) { u = orthoLockedPoint[0]; v = orthoLockedPoint[1]; }
  }
  const changedByGrid = (before:number, after:number) =>
    Math.abs(before-after) > Math.max(1e-9, Number.EPSILON*16*Math.max(Math.abs(before),Math.abs(after)));
  const gridAdjusted = gridActive && (changedByGrid(beforeGridU,u) || changedByGrid(beforeGridV,v));

  const point: [number, number, number] =
    frame ? cplanePointToWorld(frame, u, v) :
    isFrontBack ? [u, fixed, v] : isRightLeft ? [fixed, u, v] : [u, v, fixed];

  if (frame) {
    const resolved = new THREE.Vector3(...point);
    if (!point.every(Number.isFinite) || !inFrameDepth(resolved) || resolved.distanceTo(camPos) >= 4000) return null;
  }

  let gridSnapHit: SnapHit | null = null;
  if (gridActive && a.osnap && (a.osnapFilters?.grid ?? true)) {
    const el = ctx.canvasWrapEl;
    if (el) {
      const elRect = el.getBoundingClientRect();
      const paneRect = (ctx.paneRectForPreset?.(preset,elRect.width,elRect.height)??paneRectForLayout(ctx.layout,preset,elRect.width,elRect.height));
      const projected = projectToContainer(new THREE.Vector3(point[0], point[1], point[2]), pane.camera, paneRect);
      if (projected) {
        const dx = projected.x - (clientX - elRect.left);
        const dy = projected.y - (clientY - elRect.top);
        const gridOsnapR = finiteOr(ctx.options?.modelingAids.osnapRadiusPx, 14) > 0 ? finiteOr(ctx.options?.modelingAids.osnapRadiusPx, 14) : 14;
        if (dx * dx + dy * dy <= gridOsnapR * gridOsnapR) {
          gridSnapHit = {
            point,
            kind: "Grid",
            screenX: projected.x,
            screenY: projected.y,
          };
        }
      }
    }
  }
  // Ctrl can register a SmartPoint even when the grid badge is not drawn.
  const guarded = applyGuard(point, gridSnapHit, orthoActive);
  return { point: guarded.point, snap: guarded.snap, ...(gridAdjusted ? { gridAdjusted: true as const } : {}) };
}
