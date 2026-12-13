/*
 * Wave Q-1B pure-TS browser evaluators: the 13 R6-synced Rust nodes missing
 * from the TS catalog plus the 32 new V9 nodes. Every handler builds real
 * geometry/curves/values from its pins (reusing meshBuilders, subdR7,
 * gapFillR67/R68, drafting and rhino8 helpers); the complex exact-kernel
 * ops (edge fillet/chamfer, shell, boolean split) use the same welded-mesh
 * / bounding-box fallbacks as the existing localEval boolean nodes.
 */
import type { CurveData, PinValue, TriMeshData, Vec3 } from "../../types/blueprint";
import {
  addPt,
  centroidPt,
  clampInt,
  cloneCurve,
  cloneMesh,
  copyPt,
  crossPt,
  dotPt,
  emptyCurveData,
  emptyMeshData,
  finiteOr,
  lengthPt,
  normalizePt,
  positiveOr,
  scalePt,
  subPt,
  toPt,
  toVec3,
} from "../geometry/math";
import type { Pt } from "../geometry/math";
import {
  addEdge,
  addQuad,
  addQuadOriented,
  addTri,
  makeBox,
  mergeMeshes,
} from "../geometry/meshBuilders";
import { subdCageToMesh, subdivideOnce } from "../geometry/subd";
import type { SubDCage } from "../geometry/subd";
import {
  QuadRemesh,
  createMultiPipeCage,
  createSubDLoftCage,
  createSubDSweep1Cage,
} from "../geometry/subdR7";
import {
  catenaryPoints,
  catmullRomSample,
  closestPointOnMesh,
  fairPolyline,
  gridSurfaceMesh,
  hyperbolaPoints,
  meshTriPts,
  parabolaPoints,
  resamplePolyline,
} from "../geometry/gapFillR67";
import { triTriIntersectionSegments } from "../geometry/gapFillR68";
import {
  computeContourCurves,
  computeMake2D,
  computeSectionCurves,
} from "../../viewport/drafting";
import type { Make2DView } from "../../viewport/drafting";
import { shrinkWrapMeshes } from "../../viewport/rhino8";
import { computeSolarPosition } from "../../rhino/sunStudy";
import {
  createUnaNetwork,
  generateCommercialCluster,
  unaBetweenness,
  unaBetweennessWithinRadius,
  unaClosenessAndStraightness,
  unaGravityAll,
  unaGridNetwork,
  unaHeatmapMesh,
  unaHuffPatronage,
  unaReachAll,
} from "../../plugins/mitUnaPlugin";
import type { UnaNetworkData } from "../../plugins/mitUnaPlugin";
import {
  computeAxialAnalysis,
  computeVgaAnalysisFromCurves,
  generateCommercialFloorplan,
  simulateSpaceSyntaxAgents,
} from "../../plugins/uclSpaceSyntaxPlugin";
import type { AxialLineInput, VgaReport } from "../../plugins/uclSpaceSyntaxPlugin";
import {
  computeSolarRadiationGrid,
  computeUtciComfort,
  computeWindCanyon,
  generateSolarCourtyard,
  generateWindStreamlines,
  tregenzaSkyDome,
} from "../../plugins/urbanMicroclimatePlugin";
import {
  computeDaylightDepth,
  computeEgressDijkstra,
  generateCoreFloorplan,
  generateParkingLayout,
} from "../../plugins/buildingCodePlugin";

import {
  computeTrussFea3d,
  computeThrustNetworkVault,
  computeEmbodiedCarbonLca,
  generateFunicularVaultShell,
  generateTimberGridshell,
  generateTopoOptCantilever,
} from "../../plugins/structuralKarambaPlugin";
import {
  computeAuditoriumRaytrace,
  computeSabineEyringRt60,
  generateAcousticCanopyArray,
  generateConcertHallShell,
} from "../../plugins/acousticsOdeonPlugin";
import {
  computeIsochroneWalkshed,
  computeLandUseEntropy,
  generateTodDistrictMasterplan,
  generateTransitCorridorBlocks,
} from "../../plugins/urban15MinCityPlugin";
import {
  computeAdaptiveShadingSolar,
  computeRoboticTimberToolpath,
  generateKineticOrigamiFacade,
  generateRoboticTimberPavilion,
} from "../../plugins/adaptiveFacadeRoboticsPlugin";
import {
  computeSocialForceCrowd,
  computeFruinLosAudit,
  generateTransitConcourseHub,
  generateStadiumVomitoryBowl,
} from "../../plugins/crowdPedsimPlugin";

/* ===================================================================== */
/* Pin accessors over a resolved-input record                            */
/* ===================================================================== */

type Inputs = Record<string, PinValue>;

function num(inputs: Inputs, id: string, fallback = 0): number {
  const v = inputs[id];
  if (v && (v.kind === "Float" || v.kind === "Int")) return finiteOr(v.value, fallback);
  return fallback;
}
function int(inputs: Inputs, id: string, fallback = 0): number {
  return Math.trunc(num(inputs, id, fallback));
}
function bool(inputs: Inputs, id: string, fallback = false): boolean {
  const v = inputs[id];
  return v?.kind === "Bool" ? v.value : fallback;
}
function str(inputs: Inputs, id: string, fallback = ""): string {
  const v = inputs[id];
  return v?.kind === "String" ? v.value : fallback;
}
function vec(inputs: Inputs, id: string, fallback: Vec3 = { x: 0, y: 0, z: 0 }): Vec3 {
  const v = inputs[id];
  if (v?.kind === "Vec3") return { x: v.value.x, y: v.value.y, z: v.value.z };
  return { ...fallback };
}
function curveOf(inputs: Inputs, id: string): CurveData {
  const v = inputs[id];
  if (v?.kind === "Curve") return cloneCurve(v.value);
  if (v?.kind === "CurveList" && v.value.length > 0) return cloneCurve(v.value[0] as CurveData);
  return emptyCurveData();
}
function curvesOf(inputs: Inputs, id: string): CurveData[] {
  const v = inputs[id];
  if (v?.kind === "CurveList") return v.value.map(cloneCurve);
  if (v?.kind === "Curve") return [cloneCurve(v.value)];
  return [];
}
function geomOf(inputs: Inputs, id: string): TriMeshData {
  const v = inputs[id];
  if (v?.kind === "Geometry") return v.value;
  if (v?.kind === "GeometryList") return mergeMeshes(v.value);
  return emptyMeshData("");
}
function geomsOf(inputs: Inputs, id: string): TriMeshData[] {
  const v = inputs[id];
  if (v?.kind === "GeometryList") return [...v.value];
  if (v?.kind === "Geometry") return [v.value];
  return [];
}
function vec3ListOf(inputs: Inputs, id: string): Vec3[] {
  const v = inputs[id];
  if (v?.kind === "Vec3List") return v.value.map((p) => ({ x: p.x, y: p.y, z: p.z }));
  if (v?.kind === "Vec3") return [{ x: v.value.x, y: v.value.y, z: v.value.z }];
  return [];
}

const geomOut = (mesh: TriMeshData, pin = "geometry"): Record<string, PinValue> => ({
  [pin]: { kind: "Geometry", value: mesh },
});
const curveOut = (curve: CurveData, pin = "curve"): Record<string, PinValue> => ({
  [pin]: { kind: "Curve", value: curve },
});
const curvesOut = (curves: CurveData[]): Record<string, PinValue> => ({
  curves: { kind: "CurveList", value: curves },
  curve: { kind: "Curve", value: curves[0] ? cloneCurve(curves[0]) : emptyCurveData() },
});
const fv = (value: number): PinValue => ({ kind: "Float", value });
const iv = (value: number): PinValue => ({ kind: "Int", value });
const bv = (value: boolean): PinValue => ({ kind: "Bool", value });

/* ===================================================================== */
/* Shared mesh helpers                                                   */
/* ===================================================================== */

function copyMeta(src: TriMeshData, dst: TriMeshData): TriMeshData {
  dst.name = src.name;
  dst.layer = src.layer;
  dst.color = [...src.color] as [number, number, number];
  if (src.opacity !== undefined) dst.opacity = src.opacity;
  if (src.roughness !== undefined) dst.roughness = src.roughness;
  if (src.metalness !== undefined) dst.metalness = src.metalness;
  return dst;
}

interface Bounds { min: Pt; max: Pt; center: Pt; size: Pt }
function boundsOf(mesh: TriMeshData): Bounds | null {
  if (mesh.positions.length === 0) return null;
  const min: Pt = [Infinity, Infinity, Infinity];
  const max: Pt = [-Infinity, -Infinity, -Infinity];
  for (const p of mesh.positions) {
    for (let i = 0; i < 3; i += 1) {
      const v = p[i] as number;
      if (v < (min[i] as number)) min[i] = v;
      if (v > (max[i] as number)) max[i] = v;
    }
  }
  return {
    min,
    max,
    center: scalePt(addPt(min, max), 0.5),
    size: subPt(max, min),
  };
}

/** Rebuild a mesh by mapping every vertex; faces become flat-shaded tris. */
function deformMesh(mesh: TriMeshData, name: string, fn: (p: Pt) => Pt): TriMeshData {
  const out = copyMeta(mesh, emptyMeshData(name || mesh.name));
  out.id = mesh.id;
  for (let i = 0; i + 2 < mesh.indices.length; i += 3) {
    const a = mesh.positions[mesh.indices[i] as number];
    const b = mesh.positions[mesh.indices[i + 1] as number];
    const c = mesh.positions[mesh.indices[i + 2] as number];
    if (!a || !b || !c) continue;
    addTri(out, fn(copyPt(a)), fn(copyPt(b)), fn(copyPt(c)));
  }
  for (let i = 0; i + 1 < mesh.edges.length; i += 2) {
    addEdge(out, fn(copyPt(mesh.edges[i] as Pt)), fn(copyPt(mesh.edges[i + 1] as Pt)));
  }
  return out;
}

interface Welded { pts: Pt[]; faces: Array<[number, number, number]> }
function weldMesh(mesh: TriMeshData): Welded {
  const map = new Map<string, number>();
  const pts: Pt[] = [];
  const weldedIndex: number[] = mesh.positions.map((p) => {
    const key = `${p[0].toFixed(4)},${p[1].toFixed(4)},${p[2].toFixed(4)}`;
    let idx = map.get(key);
    if (idx === undefined) {
      idx = pts.length;
      map.set(key, idx);
      pts.push(copyPt(p));
    }
    return idx;
  });
  const faces: Array<[number, number, number]> = [];
  for (let i = 0; i + 2 < mesh.indices.length; i += 3) {
    const a = weldedIndex[mesh.indices[i] as number];
    const b = weldedIndex[mesh.indices[i + 1] as number];
    const c = weldedIndex[mesh.indices[i + 2] as number];
    if (a !== undefined && b !== undefined && c !== undefined && a !== b && b !== c && a !== c) {
      faces.push([a, b, c]);
    }
  }
  return { pts, faces };
}

function meshFromWelded(src: TriMeshData, pts: Pt[], faces: Array<[number, number, number]>, name: string): TriMeshData {
  const out = copyMeta(src, emptyMeshData(name || src.name));
  out.id = src.id;
  for (const [a, b, c] of faces) {
    addTri(out, pts[a] as Pt, pts[b] as Pt, pts[c] as Pt);
  }
  return out;
}

/** Bernstein basis weight for degree d at parameter t, index i. */
function bernstein(d: number, i: number, t: number): number {
  let coeff = 1;
  for (let k = 1; k <= i; k += 1) coeff *= (d - k + 1) / k;
  for (let k = 1; k <= d - i; k += 1) coeff /= k;
  return coeff * Math.pow(t, i) * Math.pow(1 - t, d - i);
}

function curvePts(curve: CurveData): Pt[] {
  return curve.points.map(toPt);
}
function resampled(curve: CurveData, count: number): Pt[] {
  const pts = curvePts(curve);
  if (pts.length === 0) return [];
  if (pts.length === 1) return Array.from({ length: count }, () => copyPt(pts[0] as Pt));
  return resamplePolyline(pts, Math.max(2, count), curve.closed);
}
function polylineLength(pts: Pt[], closed = false): number {
  let total = 0;
  for (let i = 0; i + 1 < pts.length; i += 1) total += lengthPt(subPt(pts[i + 1] as Pt, pts[i] as Pt));
  if (closed && pts.length > 1) total += lengthPt(subPt(pts[0] as Pt, pts[pts.length - 1] as Pt));
  return total;
}
function perpOf(tangent: Pt, hint: Pt = [0, 0, 1]): Pt {
  const t = normalizePt(tangent, [1, 0, 0]);
  let p = crossPt(hint, t);
  if (lengthPt(p) < 1e-9) p = crossPt([1, 0, 0], t);
  return normalizePt(p, [0, 1, 0]);
}
function tangentAt(pts: Pt[], i: number, closed: boolean): Pt {
  const n = pts.length;
  const prev = closed ? (pts[(((i - 1) % n) + n) % n] as Pt) : (pts[Math.max(0, i - 1)] as Pt);
  const next = closed ? (pts[(i + 1) % n] as Pt) : (pts[Math.min(n - 1, i + 1)] as Pt);
  return normalizePt(subPt(next, prev), [1, 0, 0]);
}

/** Loft rows of points into a mesh, optionally capping closed ends. */
function loftRows(rows: Pt[][], name: string, cap: boolean, closed: boolean): TriMeshData {
  const mesh = gridSurfaceMesh(rows, name, { wrapCols: closed });
  if (cap && closed && rows.length >= 2) {
    const first = rows[0] as Pt[];
    const last = rows[rows.length - 1] as Pt[];
    const cf = centroidPt(first);
    const cl = centroidPt(last);
    const n = Math.min(first.length, last.length);
    for (let i = 0; i < n; i += 1) {
      const j = (i + 1) % n;
      addTri(mesh, cf, first[j] as Pt, first[i] as Pt);
      addTri(mesh, cl, last[i] as Pt, last[j] as Pt);
    }
  }
  return mesh;
}

function cageFromRingsLocal(
  rings: Pt[][], closedRing: boolean, capped: boolean, name: string,
): SubDCage {
  const vertices: Pt[] = [];
  const faces: number[][] = [];
  rings.forEach((ring) => ring.forEach((p) => vertices.push(copyPt(p))));
  const cols = rings[0]?.length ?? 0;
  for (let r = 0; r + 1 < rings.length; r += 1) {
    const colCells = closedRing ? cols : cols - 1;
    for (let c = 0; c < colCells; c += 1) {
      const c2 = (c + 1) % cols;
      faces.push([
        r * cols + c,
        r * cols + c2,
        (r + 1) * cols + c2,
        (r + 1) * cols + c,
      ]);
    }
  }
  if (capped && rings.length >= 1 && cols >= 2) {
    const startCenter = vertices.length;
    vertices.push(centroidPt(rings[0] as Pt[]));
    const endCenter = vertices.length;
    vertices.push(centroidPt(rings[rings.length - 1] as Pt[]));
    const colCells = closedRing ? cols : cols - 1;
    for (let c = 0; c < colCells; c += 1) {
      const c2 = (c + 1) % cols;
      faces.push([startCenter, c2, c]);
      const base = (rings.length - 1) * cols;
      faces.push([endCenter, base + c, base + c2]);
    }
  }
  return {
    vertices: vertices.map(copyPt) as Array<[number, number, number]>,
    faces,
    smooth: true,
    level: 2,
    name,
    color: [80, 180, 170],
    layer: "Default",
  };
}

function subdToGeometry(cage: SubDCage, level: number, smooth: boolean, name: string): TriMeshData {
  const c: SubDCage = { ...cage, smooth, level: clampInt(level, 0, 3), name };
  return subdCageToMesh(c, "");
}

/* ===================================================================== */
/* Solid primitives (ellipsoid / tcone / pyramid / tube / paraboloid …)  */
/* ===================================================================== */

function ellipsoidMesh(inputs: Inputs): TriMeshData {
  const center = toPt(vec(inputs, "center"));
  const rx = positiveOr(num(inputs, "rx", 1), 1);
  const ry = positiveOr(num(inputs, "ry", 1), 1);
  const rz = positiveOr(num(inputs, "rz", 1), 1);
  const u = clampInt(int(inputs, "u_steps", 24), 3, 128);
  const v = clampInt(int(inputs, "v_steps", 16), 2, 128);
  const mesh = emptyMeshData("Ellipsoid");
  const rows: Pt[][] = [];
  for (let j = 0; j <= v; j += 1) {
    const phi = (j / v) * Math.PI;
    const ring: Pt[] = [];
    for (let i = 0; i < u; i += 1) {
      const th = (i / u) * Math.PI * 2;
      ring.push([
        center[0] + rx * Math.sin(phi) * Math.cos(th),
        center[1] + ry * Math.sin(phi) * Math.sin(th),
        center[2] + rz * Math.cos(phi),
      ]);
    }
    rows.push(ring);
  }
  for (let j = 0; j + 1 < rows.length; j += 1) {
    for (let i = 0; i < u; i += 1) {
      const ni = (i + 1) % u;
      addQuadOriented(
        mesh,
        (rows[j] as Pt[])[i] as Pt,
        (rows[j] as Pt[])[ni] as Pt,
        (rows[j + 1] as Pt[])[ni] as Pt,
        (rows[j + 1] as Pt[])[i] as Pt,
        center,
      );
    }
  }
  return mesh;
}

function ringAt(base: Vec3, radius: number, z: number, count: number, phase = 0): Pt[] {
  return Array.from({ length: count }, (_, i) => {
    const a = phase + (i / count) * Math.PI * 2;
    return [base.x + radius * Math.cos(a), base.y + radius * Math.sin(a), z] as Pt;
  });
}

function tconeMesh(inputs: Inputs): TriMeshData {
  const base = vec(inputs, "base");
  const rb = positiveOr(num(inputs, "bottom_radius", 2), 2);
  const rt = Math.max(0, finiteOr(num(inputs, "top_radius", 1), 1));
  const h = positiveOr(num(inputs, "height", 4), 4);
  const u = clampInt(int(inputs, "u_steps", 24), 3, 128);
  const v = clampInt(int(inputs, "v_steps", 8), 1, 128);
  const rows: Pt[][] = [];
  for (let j = 0; j <= v; j += 1) {
    const t = j / v;
    rows.push(ringAt(base, rb + (rt - rb) * t, base.z + h * t, u));
  }
  const mesh = loftRows(rows, "Truncated Cone", true, true);
  mesh.name = "Truncated Cone";
  return mesh;
}

function pyramidMesh(inputs: Inputs): TriMeshData {
  const base = vec(inputs, "base");
  const sides = clampInt(int(inputs, "sides", 4), 3, 64);
  const radius = positiveOr(num(inputs, "radius", 2), 2);
  const height = positiveOr(num(inputs, "height", 4), 4);
  const topRadius = Math.max(0, finiteOr(num(inputs, "top_radius", 0), 0));
  const rot = (finiteOr(num(inputs, "rotation_deg", 0), 0) * Math.PI) / 180;
  const phase = Math.PI / 2 + rot;
  const bottom = ringAt(base, radius, base.z, sides, phase);
  const top = ringAt(base, topRadius, base.z + height, sides, phase);
  const mesh = emptyMeshData("Pyramid");
  const cb: Pt = [base.x, base.y, base.z];
  const ct: Pt = [base.x, base.y, base.z + height];
  for (let i = 0; i < sides; i += 1) {
    const j = (i + 1) % sides;
    addQuad(mesh, bottom[i] as Pt, bottom[j] as Pt, top[j] as Pt, top[i] as Pt);
    addTri(mesh, cb, bottom[j] as Pt, bottom[i] as Pt);
    if (topRadius > 1e-9) addTri(mesh, ct, top[i] as Pt, top[j] as Pt);
  }
  for (let i = 0; i < sides; i += 1) addEdge(mesh, bottom[i] as Pt, bottom[(i + 1) % sides] as Pt);
  return mesh;
}

function tubeMesh(inputs: Inputs): TriMeshData {
  const base = vec(inputs, "base");
  const ro = positiveOr(num(inputs, "outer_radius", 1), 1);
  const ri = Math.max(0.01, Math.min(positiveOr(num(inputs, "inner_radius", 0.5), 0.5), ro * 0.99));
  const h = positiveOr(num(inputs, "height", 2), 2);
  const u = clampInt(int(inputs, "u_steps", 24), 3, 128);
  const outerB = ringAt(base, ro, base.z, u);
  const outerT = ringAt(base, ro, base.z + h, u);
  const innerB = ringAt(base, ri, base.z, u);
  const innerT = ringAt(base, ri, base.z + h, u);
  const mesh = emptyMeshData("Tube");
  for (let i = 0; i < u; i += 1) {
    const j = (i + 1) % u;
    addQuad(mesh, outerB[i] as Pt, outerB[j] as Pt, outerT[j] as Pt, outerT[i] as Pt);
    addQuad(mesh, innerB[j] as Pt, innerB[i] as Pt, innerT[i] as Pt, innerT[j] as Pt);
    addQuad(mesh, outerT[i] as Pt, outerT[j] as Pt, innerT[j] as Pt, innerT[i] as Pt);
    addQuad(mesh, outerB[j] as Pt, outerB[i] as Pt, innerB[i] as Pt, innerB[j] as Pt);
  }
  return mesh;
}

function paraboloidMesh(inputs: Inputs): TriMeshData {
  const center = vec(inputs, "center");
  const radius = positiveOr(num(inputs, "radius", 5), 5);
  const height = finiteOr(num(inputs, "height", 3), 3);
  const u = clampInt(int(inputs, "u_steps", 24), 3, 128);
  const v = clampInt(int(inputs, "v_steps", 12), 1, 128);
  const rows: Pt[][] = [];
  for (let j = 0; j <= v; j += 1) {
    const t = j / v;
    const rr = radius * t;
    const z = center.z + height * t * t;
    rows.push(ringAt(center, rr, z, u));
  }
  return loftRows(rows, "Paraboloid", false, true);
}

/* ===================================================================== */
/* Edge fillet/chamfer + shell + boolean split (welded fallbacks)        */
/* ===================================================================== */

function edgeRoundMesh(mesh: TriMeshData, amount: number, passes: number, name: string): TriMeshData {
  if (!(amount > 0) || mesh.positions.length === 0) return cloneMesh(mesh);
  const { pts, faces } = weldMesh(mesh);
  if (pts.length === 0 || faces.length === 0) return cloneMesh(mesh);
  const neighbors: Set<number>[] = pts.map(() => new Set<number>());
  let edgeTotal = 0;
  let edgeCount = 0;
  for (const [a, b, c] of faces) {
    for (const [x, y] of [[a, b], [b, c], [c, a]] as Array<[number, number]>) {
      neighbors[x]?.add(y);
      neighbors[y]?.add(x);
      edgeTotal += lengthPt(subPt(pts[x] as Pt, pts[y] as Pt));
      edgeCount += 1;
    }
  }
  const avgLen = edgeCount > 0 ? edgeTotal / edgeCount : 1;
  const iters = clampInt(passes, 1, 4);
  const k = Math.min(0.3, Math.max(0.02, (amount / Math.max(avgLen, 1e-9)) * 0.35)) / Math.sqrt(iters);
  let cur = pts.map(copyPt);
  for (let iter = 0; iter < iters; iter += 1) {
    cur = cur.map((p, i) => {
      const ns = [...(neighbors[i] as Set<number>)];
      if (ns.length === 0) return p;
      const avg = centroidPt(ns.map((n) => cur[n] as Pt));
      return addPt(p, scalePt(subPt(avg, p), k));
    });
  }
  return meshFromWelded(mesh, cur, faces, name);
}

function shellMesh(mesh: TriMeshData, thicknessIn: number): TriMeshData {
  const bounds = boundsOf(mesh);
  if (!bounds || !(thicknessIn > 0)) return cloneMesh(mesh);
  const minSize = Math.min(bounds.size[0] as number, bounds.size[1] as number, bounds.size[2] as number);
  const t = Math.min(thicknessIn, 0.49 * Math.max(minSize, 0));
  if (!(t > 0)) return cloneMesh(mesh);
  const { pts, faces } = weldMesh(mesh);
  const centroid = bounds.center;
  const inner = pts.map((p) => {
    const dir = subPt(centroid, p);
    const len = lengthPt(dir);
    if (len < 1e-12) return copyPt(p);
    return addPt(p, scalePt(dir, t / len));
  });
  const out = copyMeta(mesh, emptyMeshData(mesh.name || "Shell"));
  out.id = mesh.id;
  for (const [a, b, c] of faces) {
    addTri(out, pts[a] as Pt, pts[b] as Pt, pts[c] as Pt);
    addTri(out, inner[a] as Pt, inner[c] as Pt, inner[b] as Pt); // reversed winding
  }
  return out;
}

function booleanSplitMeshes(a: TriMeshData, b: TriMeshData): { outside: TriMeshData; inside: TriMeshData } {
  const outside = copyMeta(a, emptyMeshData(a.name || "Split Outside"));
  const inside = copyMeta(a, emptyMeshData(a.name || "Split Inside"));
  const bb = boundsOf(b);
  if (!bb) {
    outside.positions = a.positions.map(copyPt);
    outside.normals = a.normals.map(copyPt);
    outside.indices = [...a.indices];
    outside.edges = a.edges.map(copyPt);
    return { outside, inside };
  }
  for (let i = 0; i + 2 < a.indices.length; i += 3) {
    const tri = [a.positions[a.indices[i] as number], a.positions[a.indices[i + 1] as number], a.positions[a.indices[i + 2] as number]];
    if (!tri[0] || !tri[1] || !tri[2]) continue;
    const cen = centroidPt(tri as Pt[]);
    const inB = cen[0] >= (bb.min[0] as number) && cen[0] <= (bb.max[0] as number)
      && cen[1] >= (bb.min[1] as number) && cen[1] <= (bb.max[1] as number)
      && cen[2] >= (bb.min[2] as number) && cen[2] <= (bb.max[2] as number);
    addTri(inB ? inside : outside, tri[0] as Pt, tri[1] as Pt, tri[2] as Pt);
  }
  return { outside, inside };
}

/* ===================================================================== */
/* Curve builders                                                        */
/* ===================================================================== */

function offsetAlongNormal(
  curve: CurveData, distance: number, samples: number, mode: "normal" | "inflate", hint: Pt,
): CurveData {
  const closed = curve.closed;
  const pts = resampled(curve, clampInt(samples, 2, 512));
  if (pts.length === 0) return emptyCurveData();
  const cen = centroidPt(pts);
  const out = pts.map((p, i) => {
    const tangent = tangentAt(pts, i, closed);
    let n: Pt;
    if (mode === "inflate") {
      n = normalizePt(crossPt([0, 0, 1], tangent), [1, 0, 0]);
      if (lengthPt(crossPt([0, 0, 1], tangent)) < 1e-9) {
        n = normalizePt(subPt(p, cen), [1, 0, 0]);
      }
      if (closed && dotPt(n, subPt(p, cen)) < 0) n = scalePt(n, -1);
    } else {
      const binormal = perpOf(tangent, hint);
      n = normalizePt(crossPt(binormal, tangent), [0, 1, 0]);
    }
    return addPt(p, scalePt(n, finiteOr(distance, 0)));
  });
  return { points: out.map(toVec3), closed, kind: "Polyline" };
}

function filletCornersCurve(curve: CurveData, radiusIn: number, samplesIn: number): CurveData {
  const pts = curvePts(curve);
  if (pts.length < 2) return cloneCurve(curve);
  const radius = Math.max(0, finiteOr(radiusIn, 0));
  const perCorner = clampInt(Math.round(samplesIn) > 0 ? Math.max(2, Math.round(samplesIn / 6)) : 4, 2, 24);
  const closed = curve.closed;
  const cornerIdx: number[] = [];
  for (let i = 0; i < pts.length; i += 1) {
    if (!closed && (i === 0 || i === pts.length - 1)) continue;
    cornerIdx.push(i);
  }
  if (radius <= 0 || cornerIdx.length === 0) {
    return { points: pts.map(toVec3), closed, kind: "Polyline" };
  }
  const trimAt = new Map<number, { t0: Pt; t1: Pt }>();
  for (const i of cornerIdx) {
    const corner = pts[i] as Pt;
    const prev = closed ? (pts[(i - 1 + pts.length) % pts.length] as Pt) : (pts[i - 1] as Pt);
    const next = closed ? (pts[(i + 1) % pts.length] as Pt) : (pts[i + 1] as Pt);
    const u0 = normalizePt(subPt(prev, corner), [1, 0, 0]);
    const u1 = normalizePt(subPt(next, corner), [0, 1, 0]);
    const l0 = lengthPt(subPt(prev, corner));
    const l1 = lengthPt(subPt(next, corner));
    const trim = Math.min(radius, 0.45 * l0, 0.45 * l1);
    trimAt.set(i, {
      t0: addPt(corner, scalePt(u0, trim)),
      t1: addPt(corner, scalePt(u1, trim)),
    });
  }
  const out: Pt[] = [];
  const push = (p: Pt) => {
    const last = out[out.length - 1];
    if (!last || lengthPt(subPt(p, last)) > 1e-12) out.push(copyPt(p));
  };
  push(pts[0] as Pt);
  for (const i of cornerIdx) {
    const tr = trimAt.get(i) as { t0: Pt; t1: Pt };
    const corner = pts[i] as Pt;
    push(tr.t0);
    for (let s = 1; s < perCorner; s += 1) {
      const t = s / perCorner;
      const mt = 1 - t;
      push(addPt(
        addPt(scalePt(tr.t0, mt * mt), scalePt(corner, 2 * mt * t)),
        scalePt(tr.t1, t * t),
      ));
    }
    push(tr.t1);
    push(pts[Math.min(pts.length - 1, i + 1)] as Pt);
  }
  if (!closed) push(pts[pts.length - 1] as Pt);
  return { points: out.map(toVec3), closed, kind: "Polyline" };
}

/* ===================================================================== */
/* Surface / sweep meshes                                                */
/* ===================================================================== */

function ribbonMesh(inputs: Inputs): TriMeshData {
  const curve = curveOf(inputs, "curve");
  const width = positiveOr(num(inputs, "width", 1), 1);
  const thickness = Math.max(0.001, finiteOr(num(inputs, "thickness", 0.05), 0.05));
  const up = toPt(vec(inputs, "up", { x: 0, y: 0, z: 1 }));
  const count = clampInt(int(inputs, "samples", 32), 2, 256);
  const pts = resampled(curve, count);
  const mesh = emptyMeshData("Ribbon");
  if (pts.length < 2) return mesh;
  const topA: Pt[] = []; const topB: Pt[] = [];
  const botA: Pt[] = []; const botB: Pt[] = [];
  pts.forEach((p, i) => {
    const tangent = tangentAt(pts, i, curve.closed);
    const side = perpOf(tangent, up);
    const nrm = normalizePt(crossPt(side, tangent), [0, 0, 1]);
    const hw = width / 2;
    const ht = thickness / 2;
    topA.push(addPt(addPt(p, scalePt(side, -hw)), scalePt(nrm, ht)));
    topB.push(addPt(addPt(p, scalePt(side, hw)), scalePt(nrm, ht)));
    botA.push(addPt(addPt(p, scalePt(side, -hw)), scalePt(nrm, -ht)));
    botB.push(addPt(addPt(p, scalePt(side, hw)), scalePt(nrm, -ht)));
  });
  const segs = curve.closed ? pts.length : pts.length - 1;
  for (let i = 0; i < segs; i += 1) {
    const j = (i + 1) % pts.length;
    addQuad(mesh, topA[i] as Pt, topB[i] as Pt, topB[j] as Pt, topA[j] as Pt);
    addQuad(mesh, botB[i] as Pt, botA[i] as Pt, botA[j] as Pt, botB[j] as Pt);
    addQuad(mesh, topB[i] as Pt, botB[i] as Pt, botB[j] as Pt, topB[j] as Pt);
    addQuad(mesh, botA[i] as Pt, topA[i] as Pt, topA[j] as Pt, botA[j] as Pt);
  }
  return mesh;
}

function variableOffsetMesh(inputs: Inputs): TriMeshData {
  const mesh = geomOf(inputs, "geometry");
  const thickness = finiteOr(num(inputs, "thickness", 0.5), 0.5);
  const variation = finiteOr(num(inputs, "variation", 0.5), 0.5);
  const wavelength = Math.max(0.1, positiveOr(num(inputs, "wavelength", 4), 4));
  const out = cloneMesh(mesh);
  copyMeta(mesh, out);
  const hasNormals = mesh.normals.length === mesh.positions.length;
  const { pts, faces } = weldMesh(mesh);
  const vNormals: Pt[] = pts.map(() => [0, 0, 0]);
  if (!hasNormals) {
    for (const [a, b, c] of faces) {
      const n = crossPt(subPt(pts[b] as Pt, pts[a] as Pt), subPt(pts[c] as Pt, pts[a] as Pt));
      vNormals[a] = addPt(vNormals[a] as Pt, n);
      vNormals[b] = addPt(vNormals[b] as Pt, n);
      vNormals[c] = addPt(vNormals[c] as Pt, n);
    }
  }
  const weldedIndex = new Map<string, number>();
  pts.forEach((p, i) => weldedIndex.set(`${p[0].toFixed(4)},${p[1].toFixed(4)},${p[2].toFixed(4)}`, i));
  out.positions = mesh.positions.map((p, i) => {
    let n: Pt;
    if (hasNormals) {
      n = normalizePt(mesh.normals[i] as Pt, [0, 0, 1]);
    } else {
      const wi = weldedIndex.get(`${p[0].toFixed(4)},${p[1].toFixed(4)},${p[2].toFixed(4)}`);
      n = normalizePt(wi !== undefined ? (vNormals[wi] as Pt) : [0, 0, 1], [0, 0, 1]);
    }
    const wave = Math.sin(((p[0] + p[1] * 1.3 + p[2] * 0.7) / wavelength) * Math.PI * 2);
    const off = thickness * (1 + variation * wave);
    const q = addPt(p, scalePt(n, off));
    return [q[0], q[1], q[2]] as [number, number, number];
  });
  out.name = mesh.name || "Variable Offset";
  return out;
}

function tweenMesh(inputs: Inputs): TriMeshData {
  const a = geomOf(inputs, "geometry_a");
  const b = geomOf(inputs, "geometry_b");
  const t = Math.min(1, Math.max(0, finiteOr(num(inputs, "t", 0.5), 0.5)));
  if (a.positions.length > 0 && a.positions.length === b.positions.length && a.indices.length === b.indices.length) {
    const out = cloneMesh(a);
    copyMeta(a, out);
    out.positions = a.positions.map((p, i) => {
      const q = b.positions[i] as [number, number, number];
      return [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t, p[2] + (q[2] - p[2]) * t];
    });
    out.name = a.name || "Tween Surface";
    return out;
  }
  // Rank-paired welded tween: pair vertices sorted by (x+y+z, x) at equal fractions.
  const wa = weldMesh(a);
  const wb = weldMesh(b);
  if (wa.pts.length === 0 || wb.pts.length === 0) return cloneMesh(a);
  const keyA = (p: Pt): [number, number] => [p[0] + p[1] + p[2], p[0]];
  const sortedB = [...wb.pts].sort((p, q) => {
    const [sa, xa] = keyA(p);
    const [sb, xb] = keyA(q);
    return sa - sb || xa - xb;
  });
  const sortedAIdx = wa.pts
    .map((p, i) => ({ p, i }))
    .sort((u, v) => {
      const [sa, xa] = keyA(u.p);
      const [sb, xb] = keyA(v.p);
      return sa - sb || xa - xb;
    });
  const blended = wa.pts.map(copyPt);
  sortedAIdx.forEach(({ i }, rank) => {
    const frac = wa.pts.length > 1 ? rank / (wa.pts.length - 1) : 0;
    const bi = Math.min(sortedB.length - 1, Math.round(frac * (sortedB.length - 1)));
    const bp = sortedB[bi] as Pt;
    const ap = wa.pts[i] as Pt;
    blended[i] = addPt(ap, scalePt(subPt(bp, ap), t));
  });
  return meshFromWelded(a, blended, wa.faces, a.name || "Tween Surface");
}

function extrudeSrfMesh(inputs: Inputs): TriMeshData {
  const curve = curveOf(inputs, "curve");
  const dir = toPt(vec(inputs, "direction", { x: 0, y: 0, z: 4 }));
  const steps = clampInt(int(inputs, "steps", 8), 1, 64);
  const samples = clampInt(int(inputs, "samples", 32), 2, 256);
  const base = resampled(curve, samples);
  if (base.length < 2) return emptyMeshData("Extrude Surface");
  const rows: Pt[][] = [];
  for (let s = 0; s <= steps; s += 1) {
    const t = s / steps;
    rows.push(base.map((p) => addPt(p, scalePt(dir, t))));
  }
  return loftRows(rows, "Extrude Surface", false, curve.closed);
}

function drapeMesh(inputs: Inputs): TriMeshData {
  const mesh = geomOf(inputs, "geometry");
  const planeZ = finiteOr(num(inputs, "plane_z", 0), 0);
  const amp = finiteOr(num(inputs, "amplitude", 1), 1);
  const wl = Math.max(0.1, positiveOr(num(inputs, "wavelength", 6), 6));
  const k = (Math.PI * 2) / wl;
  return deformMesh(mesh, mesh.name || "Drape", (p) => [
    p[0],
    p[1],
    planeZ + amp * Math.sin(p[0] * k) * Math.cos(p[1] * k),
  ]);
}

/* ===================================================================== */
/* Analysis: clash + hydrostatics                                        */
/* ===================================================================== */

function bboxOverlapVolume(a: Bounds, b: Bounds): number {
  let vol = 1;
  for (let i = 0; i < 3; i += 1) {
    const lo = Math.max(a.min[i] as number, b.min[i] as number);
    const hi = Math.min(a.max[i] as number, b.max[i] as number);
    const d = hi - lo;
    if (!(d > 0)) return 0;
    vol *= d;
  }
  return vol;
}

function clashOutputs(inputs: Inputs): Record<string, PinValue> {
  const a = geomOf(inputs, "a");
  const b = geomOf(inputs, "b");
  const ba = boundsOf(a);
  const bb = boundsOf(b);
  const overlap = ba && bb ? bboxOverlapVolume(ba, bb) : 0;
  let intersections = 0;
  try {
    intersections = triTriIntersectionSegments(meshTriPts(a), meshTriPts(b)).length;
  } catch {
    intersections = 0;
  }
  let minDistance = Infinity;
  if (a.positions.length > 0 && b.positions.length > 0) {
    const step = Math.max(1, Math.floor(a.positions.length / 200));
    for (let i = 0; i < a.positions.length; i += step) {
      const hit = closestPointOnMesh(b, a.positions[i] as Pt);
      if (Number.isFinite(hit.distance)) minDistance = Math.min(minDistance, hit.distance);
    }
  }
  if (!Number.isFinite(minDistance)) minDistance = overlap > 0 ? 0 : -1;
  const clash = intersections > 0 || overlap > 1e-9;
  return {
    clash: bv(clash),
    intersections: iv(intersections),
    count: iv(intersections),
    min_distance: fv(minDistance),
    distance: fv(minDistance),
    overlap_volume: fv(overlap),
    volume: fv(overlap),
  };
}

function triArea(a: Pt, b: Pt, c: Pt): number {
  return 0.5 * lengthPt(crossPt(subPt(b, a), subPt(c, a)));
}
function signedTetraVolume(a: Pt, b: Pt, c: Pt): number {
  return dotPt(a, crossPt(b, c)) / 6;
}
function clipTriBelowZ(tri: Pt[], wl: number): Pt[] {
  const out: Pt[] = [];
  for (let i = 0; i < tri.length; i += 1) {
    const cur = tri[i] as Pt;
    const prev = tri[(i + tri.length - 1) % tri.length] as Pt;
    const curIn = (cur[2] as number) <= wl + 1e-12;
    const prevIn = (prev[2] as number) <= wl + 1e-12;
    if (curIn !== prevIn) {
      const denom = (cur[2] as number) - (prev[2] as number);
      const t = Math.abs(denom) > 1e-15 ? (wl - (prev[2] as number)) / denom : 0.5;
      out.push(addPt(prev, scalePt(subPt(cur, prev), Math.min(1, Math.max(0, t)))));
    }
    if (curIn) out.push(copyPt(cur));
  }
  return out;
}

function hydrostaticsOutputs(inputs: Inputs): Record<string, PinValue> {
  const mesh = geomOf(inputs, "geometry");
  const bounds = boundsOf(mesh);
  const density = finiteOr(num(inputs, "density", 1), 1);
  let totalVolume = 0;
  let totalArea = 0;
  for (let i = 0; i + 2 < mesh.indices.length; i += 3) {
    const a = mesh.positions[mesh.indices[i] as number];
    const b = mesh.positions[mesh.indices[i + 1] as number];
    const c = mesh.positions[mesh.indices[i + 2] as number];
    if (!a || !b || !c) continue;
    totalVolume += signedTetraVolume(a, b, c);
    totalArea += triArea(a, b, c);
  }
  totalVolume = Math.abs(totalVolume);
  const wl = bounds
    ? finiteOr(num(inputs, "waterline_z", bounds.center[2]), bounds.center[2])
    : finiteOr(num(inputs, "waterline_z", 0), 0);
  const clipped: Array<[Pt, Pt, Pt]> = [];
  const sectionPts: Pt[] = [];
  let wetted = 0;
  for (let i = 0; i + 2 < mesh.indices.length; i += 3) {
    const tri = [
      mesh.positions[mesh.indices[i] as number],
      mesh.positions[mesh.indices[i + 1] as number],
      mesh.positions[mesh.indices[i + 2] as number],
    ] as Pt[];
    if (tri.some((p) => !p)) continue;
    const poly = clipTriBelowZ(tri, wl);
    for (let k = 1; k + 1 < poly.length; k += 1) {
      clipped.push([poly[0] as Pt, poly[k] as Pt, poly[k + 1] as Pt]);
      wetted += triArea(poly[0] as Pt, poly[k] as Pt, poly[k + 1] as Pt);
    }
    for (let e = 0; e < 3; e += 1) {
      const p = tri[e] as Pt;
      const q = tri[(e + 1) % 3] as Pt;
      const dp = (p[2] as number) - wl;
      const dq = (q[2] as number) - wl;
      if ((dp <= 0 && dq > 0) || (dq <= 0 && dp > 0)) {
        const t = dp / (dp - dq);
        sectionPts.push(addPt(p, scalePt(subPt(q, p), Number.isFinite(t) ? t : 0.5)));
      }
    }
  }
  let submerged = 0;
  for (const [a, b, c] of clipped) submerged += signedTetraVolume(a, b, c);
  // Waterplane cap fan (CCW from above) closing the submerged solid.
  const uniq = new Map<string, Pt>();
  for (const p of sectionPts) uniq.set(`${p[0].toFixed(3)},${p[1].toFixed(3)}`, p);
  const capPts = [...uniq.values()];
  if (capPts.length >= 3) {
    const cen = centroidPt(capPts);
    const sorted = [...capPts].sort((p, q) =>
      Math.atan2((p[1] as number) - (cen[1] as number), (p[0] as number) - (cen[0] as number))
      - Math.atan2((q[1] as number) - (cen[1] as number), (q[0] as number) - (cen[0] as number)));
    for (let i = 0; i < sorted.length; i += 1) {
      submerged += signedTetraVolume(
        cen,
        sorted[i] as Pt,
        sorted[(i + 1) % sorted.length] as Pt,
      );
    }
  }
  submerged = Math.abs(submerged);
  if (totalVolume > 0) submerged = Math.min(submerged, totalVolume);
  const minZ = bounds ? (bounds.min[2] as number) : wl;
  const draft = Math.max(0, wl - minZ);
  let cobZ = minZ;
  if (clipped.length > 0) {
    let wsum = 0;
    let zsum = 0;
    for (const [a, b, c] of clipped) {
      const area = triArea(a, b, c);
      const zc = ((a[2] as number) + (b[2] as number) + (c[2] as number)) / 3;
      wsum += area;
      zsum += area * zc;
    }
    if (wsum > 0) cobZ = zsum / wsum;
  }
  return {
    volume: fv(totalVolume),
    submerged_volume: fv(submerged),
    displacement: fv(density * submerged),
    buoyancy: fv(density * submerged),
    draft: fv(draft),
    wetted_area: fv(wetted),
    surface_area: fv(totalArea),
    center_of_buoyancy_z: fv(cobZ),
    waterline_z: fv(wl),
  };
}

/* ===================================================================== */
/* Wave Q-10: project / pull / extract iso curve onto a mesh surface     */
/* ===================================================================== */

/** Nearest point along `origin + t * dir` (t > eps) hitting any mesh triangle. */
function rayHitOnMesh(mesh: TriMeshData, origin: Pt, dir: Pt): Pt | null {
  let bestT = Infinity;
  let best: Pt | null = null;
  for (let i = 0; i + 2 < mesh.indices.length; i += 3) {
    const a = mesh.positions[mesh.indices[i] as number];
    const b = mesh.positions[mesh.indices[i + 1] as number];
    const c = mesh.positions[mesh.indices[i + 2] as number];
    if (!a || !b || !c) continue;
    const e1 = subPt(b, a);
    const e2 = subPt(c, a);
    const pvec = crossPt(dir, e2);
    const det = dotPt(e1, pvec);
    if (Math.abs(det) < 1e-12) continue;
    const invDet = 1 / det;
    const tvec = subPt(origin, a);
    const u = dotPt(tvec, pvec) * invDet;
    if (u < -1e-9 || u > 1 + 1e-9) continue;
    const qvec = crossPt(tvec, e1);
    const v = dotPt(dir, qvec) * invDet;
    if (v < -1e-9 || u + v > 1 + 1e-9) continue;
    const t = dotPt(e2, qvec) * invDet;
    if (t > 1e-7 && t < bestT) {
      bestT = t;
      best = addPt(origin, scalePt(dir, t));
    }
  }
  return best;
}

function projectCurveToSurface(inputs: Inputs): CurveData {
  const curve = curveOf(inputs, "curve");
  const mesh = geomOf(inputs, "geometry");
  const samples = clampInt(int(inputs, "samples", 32), 2, 512);
  const dir = normalizePt(toPt(vec(inputs, "direction", { x: 0, y: 0, z: -1 })), [0, 0, -1]);
  const pts = resampled(curve, samples);
  if (pts.length === 0 || mesh.positions.length === 0) return emptyCurveData();
  const out = pts.map((p) => rayHitOnMesh(mesh, p, dir) ?? closestPointOnMesh(mesh, p).point);
  return { points: out.map(toVec3), closed: curve.closed, kind: "Nurbs" };
}

function pullCurveToSurface(inputs: Inputs): CurveData {
  const curve = curveOf(inputs, "curve");
  const mesh = geomOf(inputs, "geometry");
  const samples = clampInt(int(inputs, "samples", 32), 2, 512);
  const pts = resampled(curve, samples);
  if (pts.length === 0 || mesh.positions.length === 0) return emptyCurveData();
  const out = pts.map((p) => closestPointOnMesh(mesh, p).point);
  return { points: out.map(toVec3), closed: curve.closed, kind: "Nurbs" };
}

/** Intersect a mesh with the plane coord[axis] == value; returns segments. */
function planeCutSegments(mesh: TriMeshData, axis: number, value: number): Array<[Pt, Pt]> {
  const segs: Array<[Pt, Pt]> = [];
  const at = (p: Pt, q: Pt): Pt => {
    const dp = (p[axis] as number) - value;
    const dq = (q[axis] as number) - value;
    const t = Math.abs(dp - dq) > 1e-15 ? dp / (dp - dq) : 0.5;
    return addPt(p, scalePt(subPt(q, p), Math.min(1, Math.max(0, t))));
  };
  for (let i = 0; i + 2 < mesh.indices.length; i += 3) {
    const tri = [
      mesh.positions[mesh.indices[i] as number],
      mesh.positions[mesh.indices[i + 1] as number],
      mesh.positions[mesh.indices[i + 2] as number],
    ];
    if (tri.some((p) => !p)) continue;
    const hits: Pt[] = [];
    for (let e = 0; e < 3; e += 1) {
      const p = tri[e] as Pt;
      const q = tri[(e + 1) % 3] as Pt;
      const dp = (p[axis] as number) - value;
      const dq = (q[axis] as number) - value;
      if ((dp <= 0 && dq > 0) || (dq <= 0 && dp > 0)) hits.push(at(p, q));
      else if (Math.abs(dp) < 1e-12 && Math.abs(dq) >= 1e-12) hits.push(copyPt(p));
    }
    if (hits.length >= 2) segs.push([hits[0] as Pt, hits[1] as Pt]);
  }
  return segs;
}

/** Greedily chain plane-cut segments into the longest ordered polyline. */
function chainSegments(segs: Array<[Pt, Pt]>): Pt[] {
  if (segs.length === 0) return [];
  const tol = 1e-4;
  const near = (a: Pt, b: Pt): boolean => lengthPt(subPt(a, b)) <= tol;
  const unused = new Set(segs.map((_, i) => i));
  let best: Pt[] = [];
  let bestLen = -1;
  while (unused.size > 0) {
    const first = unused.values().next().value as number;
    unused.delete(first);
    const chain: Pt[] = [copyPt(segs[first][0]), copyPt(segs[first][1])];
    let grew = true;
    while (grew) {
      grew = false;
      for (const idx of [...unused]) {
        const [a, b] = segs[idx] as [Pt, Pt];
        const end = chain[chain.length - 1] as Pt;
        if (near(a, end)) { chain.push(copyPt(b)); unused.delete(idx); grew = true; }
        else if (near(b, end)) { chain.push(copyPt(a)); unused.delete(idx); grew = true; }
      }
    }
    grew = true;
    while (grew) {
      grew = false;
      for (const idx of [...unused]) {
        const [a, b] = segs[idx] as [Pt, Pt];
        const start = chain[0] as Pt;
        if (near(b, start)) { chain.unshift(copyPt(a)); unused.delete(idx); grew = true; }
        else if (near(a, start)) { chain.unshift(copyPt(b)); unused.delete(idx); grew = true; }
      }
    }
    const len = polylineLength(chain);
    if (len > bestLen) { bestLen = len; best = chain; }
  }
  return best;
}

function extractIsoCurveFromMesh(inputs: Inputs): CurveData {
  const mesh = geomOf(inputs, "geometry");
  const bounds = boundsOf(mesh);
  if (!bounds || mesh.positions.length === 0) return emptyCurveData();
  const isU = bool(inputs, "is_u", true);
  const param = Math.min(1, Math.max(0, finiteOr(num(inputs, "param", 0.5), 0.5)));
  // Surface axes ranked by extent: widest axis is u, next is v (world-aligned
  // fallback parameterization for a tessellated surface without UVs).
  const order = [0, 1, 2].sort((a, b) => (bounds.size[b] as number) - (bounds.size[a] as number));
  const uAxis = order[0] as number;
  const vAxis = order[1] as number;
  const varyAxis = isU ? uAxis : vAxis;
  const fixedAxis = isU ? vAxis : uAxis;
  const fixedValue = (bounds.min[fixedAxis] as number) + param * (bounds.size[fixedAxis] as number);
  const chained = chainSegments(planeCutSegments(mesh, fixedAxis, fixedValue));
  if (chained.length >= 2) {
    return { points: chained.map(toVec3), closed: false, kind: "Nurbs" };
  }
  // Fallback: march along u/v and snap each probe to the closest surface point.
  const samples = 33;
  const pts: Pt[] = [];
  for (let i = 0; i < samples; i += 1) {
    const t = i / (samples - 1);
    const probe: Pt = copyPt(bounds.center);
    probe[varyAxis] = (bounds.min[varyAxis] as number) + t * (bounds.size[varyAxis] as number);
    probe[fixedAxis] = fixedValue;
    pts.push(closestPointOnMesh(mesh, probe).point);
  }
  return { points: pts.map(toVec3), closed: false, kind: "Nurbs" };
}

/* ===================================================================== */
/* Q-13A: NURBS SSI / developable unroll / NURBS contour                   */
/* ===================================================================== */

/** Greedily chain ALL segments into polylines (closed loops get flagged). */
function chainAllSegments(segs: Array<[Pt, Pt]>, tol: number): Pt[][] {
  const chains: Pt[][] = [];
  if (segs.length === 0) return chains;
  const near = (a: Pt, b: Pt): boolean => lengthPt(subPt(a, b)) <= tol;
  const unused = new Set(segs.map((_, i) => i));
  while (unused.size > 0) {
    const first = unused.values().next().value as number;
    unused.delete(first);
    const chain: Pt[] = [copyPt(segs[first][0]), copyPt(segs[first][1])];
    let grew = true;
    while (grew) {
      grew = false;
      for (const idx of [...unused]) {
        const [a, b] = segs[idx] as [Pt, Pt];
        const end = chain[chain.length - 1] as Pt;
        const start = chain[0] as Pt;
        if (near(a, end)) { chain.push(copyPt(b)); unused.delete(idx); grew = true; }
        else if (near(b, end)) { chain.push(copyPt(a)); unused.delete(idx); grew = true; }
        else if (near(b, start)) { chain.unshift(copyPt(a)); unused.delete(idx); grew = true; }
        else if (near(a, start)) { chain.unshift(copyPt(b)); unused.delete(idx); grew = true; }
      }
    }
    if (chain.length >= 2) chains.push(chain);
  }
  return chains;
}

function surfaceSurfaceIntersectCurves(inputs: Inputs): CurveData[] {
  const aMesh = geomOf(inputs, "geometry_a");
  const bMesh = geomOf(inputs, "geometry_b");
  if (aMesh.positions.length === 0 || bMesh.positions.length === 0) return [];
  const tolIn = num(inputs, "tolerance", 0.01);
  const tol = Number.isFinite(tolIn) && tolIn > 0 ? tolIn : 0.01;
  let segs: Array<[Pt, Pt]> = [];
  try {
    segs = triTriIntersectionSegments(meshTriPts(aMesh), meshTriPts(bMesh));
  } catch {
    segs = [];
  }
  const chainTol = Math.max(1e-4, Math.min(tol, 0.05));
  const curves: CurveData[] = [];
  for (const chain of chainAllSegments(segs, chainTol)) {
    let pts: Pt[] = chain;
    let closed = false;
    if (pts.length > 2 && lengthPt(subPt(pts[0] as Pt, pts[pts.length - 1] as Pt)) <= chainTol) {
      closed = true;
      pts = pts.slice(0, -1);
    }
    if (pts.length >= 2) {
      curves.push({ points: pts.map(toVec3), closed, kind: "Nurbs" });
    }
  }
  return curves;
}

function meshSurfaceArea(mesh: TriMeshData): number {
  let total = 0;
  for (let i = 0; i + 2 < mesh.indices.length; i += 3) {
    const a = mesh.positions[mesh.indices[i] as number];
    const b = mesh.positions[mesh.indices[i + 1] as number];
    const c = mesh.positions[mesh.indices[i + 2] as number];
    if (!a || !b || !c) continue;
    total += 0.5 * lengthPt(crossPt(subPt(b, a), subPt(c, a)));
  }
  return total;
}

type Pt2 = [number, number];

/**
 * Isometric per-triangle unfolding onto z = 0: BFS over welded triangle
 * adjacency, placing each neighbour rigidly (by its 3D edge lengths) on
 * the opposite side of the shared edge from its parent triangle.
 * Every output triangle is congruent to its input triangle, so total
 * area is preserved exactly (distortion ~ 0) for developable and
 * non-developable inputs alike; developable surfaces (cylinder, cone,
 * plane) additionally unfold without cracks along tree adjacencies.
 */
function unrollSurface(inputs: Inputs): { geometry: TriMeshData; distortion: number } {
  const mesh = geomOf(inputs, "geometry");
  // samples_u / samples_v accepted for Q-13A pin parity; the TS mesh is
  // already tessellated, so unfolding works directly on its triangles.
  void clampInt(int(inputs, "samples_u", 16), 2, 256);
  void clampInt(int(inputs, "samples_v", 8), 2, 256);
  if (mesh.positions.length === 0 || mesh.indices.length === 0) {
    return { geometry: copyMeta(mesh, emptyMeshData(mesh.name || "Unrolled Surface")), distortion: 0 };
  }
  const { pts, faces } = weldMesh(mesh);
  const areaIn = meshSurfaceArea(mesh);
  if (faces.length === 0) {
    return { geometry: copyMeta(mesh, emptyMeshData(mesh.name || "Unrolled Surface")), distortion: 0 };
  }
  const dist3 = (i: number, j: number): number => lengthPt(subPt(pts[i] as Pt, pts[j] as Pt));
  // Edge map: welded edge key -> incident faces with their opposite vertex.
  interface EdgeHit { face: number; opp: number; a: number; b: number }
  const edgeMap = new Map<string, EdgeHit[]>();
  faces.forEach((face, fi) => {
    for (let e = 0; e < 3; e += 1) {
      const a = face[e] as number;
      const b = face[(e + 1) % 3] as number;
      const opp = face[(e + 2) % 3] as number;
      const key = a < b ? `${a}_${b}` : `${b}_${a}`;
      const arr = edgeMap.get(key) ?? [];
      arr.push({ face: fi, opp, a, b });
      edgeMap.set(key, arr);
    }
  });
  const placements: Array<Array<Pt2> | null> = faces.map(() => null);
  let maxX = 0;
  const placeOnEdge = (
    pa: Pt2, pb: Pt2, dac: number, dbc: number, third: Pt2,
  ): Pt2 => {
    const ex = pb[0] - pa[0];
    const ey = pb[1] - pa[1];
    const dab = Math.hypot(ex, ey);
    if (!(dab > 1e-12)) return [pa[0], pa[1] + dac];
    const ux = ex / dab;
    const uy = ey / dab;
    const along = (dac * dac - dbc * dbc + dab * dab) / (2 * dab);
    const h = Math.sqrt(Math.max(0, dac * dac - along * along));
    const bx = pa[0] + ux * along;
    const by = pa[1] + uy * along;
    // Perp (-uy, ux); pick the side opposite the parent triangle's 3rd point.
    const crossThird = ex * (third[1] - pa[1]) - ey * (third[0] - pa[0]);
    const s = crossThird >= 0 ? -1 : 1;
    return [bx + s * -uy * h, by + s * ux * h];
  };
  for (let root = 0; root < faces.length; root += 1) {
    if (placements[root]) continue;
    const offsetX = maxX > 0 ? maxX + 1 : 0;
    const rf = faces[root] as [number, number, number];
    const dab = dist3(rf[0], rf[1]);
    const dac = dist3(rf[0], rf[2]);
    const dbc = dist3(rf[1], rf[2]);
    const x2 = dab > 1e-12 ? (dab * dab + dac * dac - dbc * dbc) / (2 * dab) : 0;
    const y2 = Math.sqrt(Math.max(0, dac * dac - x2 * x2));
    const rootPlace: Array<Pt2> = [
      [offsetX, 0],
      [offsetX + dab, 0],
      [offsetX + x2, y2],
    ];
    placements[root] = rootPlace;
    maxX = Math.max(maxX, offsetX + dab, offsetX + x2);
    const queue: number[] = [root];
    while (queue.length > 0) {
      const fi = queue.shift() as number;
      const face = faces[fi] as [number, number, number];
      const place = placements[fi] as Array<Pt2>;
      for (let e = 0; e < 3; e += 1) {
        const a = face[e] as number;
        const b = face[(e + 1) % 3] as number;
        const thirdIdx = (e + 2) % 3;
        const key = a < b ? `${a}_${b}` : `${b}_${a}`;
        const hits = edgeMap.get(key) ?? [];
        for (const hit of hits) {
          if (hit.face === fi || placements[hit.face]) continue;
          const nface = faces[hit.face] as [number, number, number];
          const pa = place[face.indexOf(a)] as Pt2;
          const pb = place[face.indexOf(b)] as Pt2;
          const third = place[thirdIdx] as Pt2;
          const pc = placeOnEdge(pa, pb, dist3(a, hit.opp), dist3(b, hit.opp), third);
          const nplace: Array<Pt2> = nface.map((v) => {
            if (v === a) return [pa[0], pa[1]];
            if (v === b) return [pb[0], pb[1]];
            return [pc[0], pc[1]];
          });
          placements[hit.face] = nplace;
          for (const p of nplace) maxX = Math.max(maxX, p[0]);
          queue.push(hit.face);
        }
      }
    }
  }
  const out = copyMeta(mesh, emptyMeshData(mesh.name || "Unrolled Surface"));
  out.id = mesh.id;
  faces.forEach((face, fi) => {
    const place = placements[fi];
    if (!place) return;
    addTri(
      out,
      [place[0][0], place[0][1], 0] as Pt,
      [place[1][0], place[1][1], 0] as Pt,
      [place[2][0], place[2][1], 0] as Pt,
    );
  });
  const areaOut = meshSurfaceArea(out);
  const distortion = areaIn > 0 ? Math.abs(areaOut - areaIn) / areaIn : 0;
  return { geometry: out, distortion };
}

function nurbsContourCurves(inputs: Inputs): CurveData[] {
  const mesh = geomOf(inputs, "geometry");
  if (mesh.positions.length === 0 || mesh.indices.length === 0) return [];
  const spacing = positiveOr(num(inputs, "spacing", 1), 1);
  const nPt = normalizePt(toPt(vec(inputs, "normal", { x: 0, y: 0, z: 1 })), [0, 0, 1]);
  const originPt = toPt(vec(inputs, "origin"));
  const sOrigin = dotPt(originPt, nPt);
  let minS = Infinity;
  let maxS = -Infinity;
  for (const p of mesh.positions) {
    const s = dotPt(p, nPt);
    if (s < minS) minS = s;
    if (s > maxS) maxS = s;
  }
  if (!Number.isFinite(minS) || !Number.isFinite(maxS) || maxS <= minS) return [];
  const kMin = Math.ceil((minS - sOrigin) / spacing - 1e-9);
  const kMax = Math.floor((maxS - sOrigin) / spacing + 1e-9);
  const curves: CurveData[] = [];
  const maxLevels = 512;
  for (let k = kMin, level = 0; k <= kMax && level < maxLevels; k += 1, level += 1) {
    const planePoint = addPt(originPt, scalePt(nPt, k * spacing));
    const section = computeSectionCurves([mesh], toVec3(planePoint), toVec3(nPt));
    for (const c of section) {
      if (c.points.length >= 2) curves.push({ ...c, kind: "Nurbs" });
    }
  }
  return curves;
}

/* ===================================================================== */
/* Q-14B: B-Rep mass props / plane split / surface curvature             */
/* ===================================================================== */

/** First non-empty geometry among alias pin ids (geometry/brep/surface/…). */
function geomAny(inputs: Inputs, ids: string[]): TriMeshData {
  for (const id of ids) {
    const m = geomOf(inputs, id);
    if (m.positions.length > 0) return m;
  }
  return geomOf(inputs, ids[0] as string);
}

function brepMassPropsOutputs(inputs: Inputs): Record<string, PinValue> {
  const mesh = geomAny(inputs, ["geometry", "brep", "surface", "solid", "a"]);
  const density = finiteOr(num(inputs, "density", 1), 1);
  let signedVolume = 0;
  let area = 0;
  const centroidAcc: Pt = [0, 0, 0];
  for (let i = 0; i + 2 < mesh.indices.length; i += 3) {
    const a = mesh.positions[mesh.indices[i] as number];
    const b = mesh.positions[mesh.indices[i + 1] as number];
    const c = mesh.positions[mesh.indices[i + 2] as number];
    if (!a || !b || !c) continue;
    const v = signedTetraVolume(a, b, c);
    signedVolume += v;
    area += triArea(a, b, c);
    const tetCentroid = scalePt(addPt(addPt(a, b), c), 0.25);
    centroidAcc[0] = (centroidAcc[0] as number) + tetCentroid[0] * v;
    centroidAcc[1] = (centroidAcc[1] as number) + tetCentroid[1] * v;
    centroidAcc[2] = (centroidAcc[2] as number) + tetCentroid[2] * v;
  }
  const bounds = boundsOf(mesh);
  let centroid: Pt;
  if (Math.abs(signedVolume) > 1e-12) {
    centroid = scalePt(centroidAcc, 1 / signedVolume);
  } else if (bounds) {
    centroid = copyPt(bounds.center);
  } else {
    centroid = [0, 0, 0];
  }
  const volume = Math.abs(signedVolume);
  const centroidVec = toVec3(centroid);
  return {
    volume: fv(volume),
    surface_area: fv(area),
    area: fv(area),
    centroid: { kind: "Vec3", value: centroidVec },
    center_of_mass: { kind: "Vec3", value: { ...centroidVec } },
    center: { kind: "Vec3", value: { ...centroidVec } },
    mass: fv(volume * density),
  };
}

function clipPolygonByPlane(poly: Pt[], origin: Pt, normal: Pt, keepPositive: boolean): Pt[] {
  if (poly.length === 0) return [];
  const dist = (p: Pt): number => dotPt(subPt(p, origin), normal);
  const inside = (p: Pt): boolean => (keepPositive ? dist(p) >= -1e-12 : dist(p) <= 1e-12);
  const out: Pt[] = [];
  for (let i = 0; i < poly.length; i += 1) {
    const cur = poly[i] as Pt;
    const prev = poly[(i + poly.length - 1) % poly.length] as Pt;
    const curIn = inside(cur);
    const prevIn = inside(prev);
    if (curIn !== prevIn) {
      const dCur = dist(cur);
      const dPrev = dist(prev);
      const denom = dPrev - dCur;
      const t = Math.abs(denom) > 1e-15 ? dPrev / denom : 0.5;
      out.push(addPt(prev, scalePt(subPt(cur, prev), Math.min(1, Math.max(0, t)))));
    }
    if (curIn) out.push(copyPt(cur));
  }
  return out;
}

function brepSplitPlaneMeshes(inputs: Inputs): { front: TriMeshData; back: TriMeshData } {
  const mesh = geomAny(inputs, ["geometry", "brep", "surface", "solid", "a"]);
  const origin = toPt(vec(inputs, "origin"));
  const normal = normalizePt(toPt(vec(inputs, "normal", { x: 0, y: 0, z: 1 })), [0, 0, 1]);
  const cap = bool(inputs, "cap", true);
  const front = copyMeta(mesh, emptyMeshData(mesh.name || "Split Front"));
  const back = copyMeta(mesh, emptyMeshData(mesh.name || "Split Back"));
  front.name = mesh.name ? `${mesh.name} Front` : "Split Front";
  back.name = mesh.name ? `${mesh.name} Back` : "Split Back";
  const capPoints = new Map<string, Pt>();
  const planeDist = (p: Pt): number => dotPt(subPt(p, origin), normal);
  for (let i = 0; i + 2 < mesh.indices.length; i += 3) {
    const tri = [
      mesh.positions[mesh.indices[i] as number],
      mesh.positions[mesh.indices[i + 1] as number],
      mesh.positions[mesh.indices[i + 2] as number],
    ] as Pt[];
    if (tri.some((p) => !p)) continue;
    const frontPoly = clipPolygonByPlane(tri, origin, normal, true);
    for (let k = 1; k + 1 < frontPoly.length; k += 1) {
      addTri(front, frontPoly[0] as Pt, frontPoly[k] as Pt, frontPoly[k + 1] as Pt);
    }
    const backPoly = clipPolygonByPlane(tri, origin, normal, false);
    for (let k = 1; k + 1 < backPoly.length; k += 1) {
      addTri(back, backPoly[0] as Pt, backPoly[k] as Pt, backPoly[k + 1] as Pt);
    }
    for (let e = 0; e < 3; e += 1) {
      const p = tri[e] as Pt;
      const q = tri[(e + 1) % 3] as Pt;
      const dp = planeDist(p);
      const dq = planeDist(q);
      if ((dp <= 0 && dq > 0) || (dq <= 0 && dp > 0)) {
        const denom = dp - dq;
        const t = Math.abs(denom) > 1e-15 ? dp / denom : 0.5;
        const hit = addPt(p, scalePt(subPt(q, p), Math.min(1, Math.max(0, t))));
        capPoints.set(`${hit[0].toFixed(4)},${hit[1].toFixed(4)},${hit[2].toFixed(4)}`, hit);
      }
    }
  }
  if (cap && capPoints.size >= 3) {
    const pts = [...capPoints.values()];
    const cen = centroidPt(pts);
    const uAxis = perpOf(normal, [0, 0, 1]);
    const vAxis = crossPt(normal, uAxis);
    const sorted = [...pts].sort((a, b) =>
      Math.atan2(dotPt(subPt(a, cen), vAxis), dotPt(subPt(a, cen), uAxis))
      - Math.atan2(dotPt(subPt(b, cen), vAxis), dotPt(subPt(b, cen), uAxis)));
    for (let i = 0; i < sorted.length; i += 1) {
      const p = sorted[i] as Pt;
      const q = sorted[(i + 1) % sorted.length] as Pt;
      addTri(front, cen, q, p);
      addTri(back, cen, p, q);
    }
  }
  return { front, back };
}

/** Solve a 3x3 linear system by Gaussian elimination; null when singular. */
function solve3(m: number[][], rhs: number[]): [number, number, number] | null {
  const a = m.map((row, i) => [...row, rhs[i] as number]);
  for (let col = 0; col < 3; col += 1) {
    let pivot = col;
    for (let r = col + 1; r < 3; r += 1) {
      if (Math.abs(a[r]?.[col] as number) > Math.abs(a[pivot]?.[col] as number)) pivot = r;
    }
    if (Math.abs(a[pivot]?.[col] as number) < 1e-14) return null;
    if (pivot !== col) {
      const tmp = a[col] as number[];
      a[col] = a[pivot] as number[];
      a[pivot] = tmp;
    }
    const div = a[col]?.[col] as number;
    for (let r = 0; r < 3; r += 1) {
      if (r === col) continue;
      const factor = (a[r]?.[col] as number) / div;
      for (let cc = col; cc < 4; cc += 1) {
        const rowR = a[r] as number[];
        const rowC = a[col] as number[];
        rowR[cc] = (rowR[cc] as number) - factor * (rowC[cc] as number);
      }
    }
  }
  return [
    (a[0]?.[3] as number) / (a[0]?.[0] as number),
    (a[1]?.[3] as number) / (a[1]?.[1] as number),
    (a[2]?.[3] as number) / (a[2]?.[2] as number),
  ];
}

function srfCurvatureOutputs(inputs: Inputs): Record<string, PinValue> {
  const zero = (): Record<string, PinValue> => ({
    point: { kind: "Vec3", value: { x: 0, y: 0, z: 0 } },
    normal: { kind: "Vec3", value: { x: 0, y: 0, z: 1 } },
    gaussian: fv(0),
    mean: fv(0),
    gaussian_curvature: fv(0),
    mean_curvature: fv(0),
    k1: fv(0),
    k2: fv(0),
  });
  let mesh = geomAny(inputs, ["geometry", "surface", "brep", "srf", "a"]);
  if ((mesh.positions.length === 0)) {
    const curves = curvesOf(inputs, "curves").filter((c) => c.points.length > 0);
    if (curves.length >= 2) {
      const count = Math.max(...curves.map((c) => c.points.length));
      const rows = curves.map((c) => resampled(c, Math.max(2, count)));
      mesh = gridSurfaceMesh(rows, "Surface Curvature");
    }
  }
  if (mesh.positions.length === 0) return zero();
  const u = Math.min(1, Math.max(0, finiteOr(num(inputs, "u", 0.5), 0.5)));
  const v = Math.min(1, Math.max(0, finiteOr(num(inputs, "v", 0.5), 0.5)));
  const bounds = boundsOf(mesh);
  if (!bounds) return zero();
  // Dedupe positions (rounded) accumulating vertex normals when available.
  const keyOf = (p: Pt): string => `${p[0].toFixed(4)},${p[1].toFixed(4)},${p[2].toFixed(4)}`;
  interface Up { p: Pt; n: Pt }
  const uniq = new Map<string, Up>();
  const hasVertexNormals = mesh.normals.length === mesh.positions.length;
  mesh.positions.forEach((p, i) => {
    const key = keyOf(p);
    let entry = uniq.get(key);
    if (!entry) {
      entry = { p: copyPt(p), n: [0, 0, 0] };
      uniq.set(key, entry);
    }
    if (hasVertexNormals) {
      const n = mesh.normals[i] as Pt;
      entry.n = addPt(entry.n, n);
    }
  });
  if (!hasVertexNormals) {
    for (let i = 0; i + 2 < mesh.indices.length; i += 3) {
      const a = mesh.positions[mesh.indices[i] as number];
      const b = mesh.positions[mesh.indices[i + 1] as number];
      const c = mesh.positions[mesh.indices[i + 2] as number];
      if (!a || !b || !c) continue;
      const fn = crossPt(subPt(b, a), subPt(c, a));
      for (const p of [a, b, c]) {
        const entry = uniq.get(keyOf(p));
        if (entry) entry.n = addPt(entry.n, fn);
      }
    }
  }
  const points = [...uniq.values()];
  const order = [0, 1, 2].sort((x, y) => (bounds.size[y] as number) - (bounds.size[x] as number));
  const uAxis = order[0] as number;
  const vAxis = order[1] as number;
  const normCoord = (p: Pt, axis: number): number => {
    const size = bounds.size[axis] as number;
    return size > 1e-12 ? ((p[axis] as number) - (bounds.min[axis] as number)) / size : 0.5;
  };
  let best: Up | null = null;
  let bestDist = Infinity;
  for (const entry of points) {
    const du = normCoord(entry.p, uAxis) - u;
    const dv = normCoord(entry.p, vAxis) - v;
    const d = du * du + dv * dv;
    if (d < bestDist) { bestDist = d; best = entry; }
  }
  if (!best) return zero();
  const point: Pt = copyPt(best.p);
  const normal = normalizePt(lengthPt(best.n) > 1e-12 ? best.n : [0, 0, 1], [0, 0, 1]);
  const neighbours = points
    .filter((e) => lengthPt(subPt(e.p, point)) > 1e-9)
    .sort((x, y) => lengthPt(subPt(x.p, point)) - lengthPt(subPt(y.p, point)))
    .slice(0, 40);
  const result = (gaussian: number, mean: number, k1: number, k2: number): Record<string, PinValue> => ({
    point: { kind: "Vec3", value: toVec3(point) },
    normal: { kind: "Vec3", value: toVec3(normal) },
    gaussian: fv(gaussian),
    mean: fv(mean),
    gaussian_curvature: fv(gaussian),
    mean_curvature: fv(mean),
    k1: fv(k1),
    k2: fv(k2),
  });
  if (neighbours.length < 6) return result(0, 0, 0, 0);
  const t1 = perpOf(normal, [0, 0, 1]);
  const t2 = normalizePt(crossPt(normal, t1), [0, 1, 0]);
  // Least-squares quadratic height fit h ~= 0.5*alpha*a^2 + beta*a*b + 0.5*gamma*b^2
  // in the tangent frame at the sample point; alpha/beta/gamma are the second
  // fundamental form coefficients, so mean=(alpha+gamma)/2, gaussian=alpha*gamma-beta^2.
  const mtx: number[][] = [[0, 0, 0], [0, 0, 0], [0, 0, 0]];
  const rhs: number[] = [0, 0, 0];
  for (const e of neighbours) {
    const d = subPt(e.p, point);
    const a = dotPt(d, t1);
    const b = dotPt(d, t2);
    const h = dotPt(d, normal);
    const f = [0.5 * a * a, a * b, 0.5 * b * b];
    for (let r = 0; r < 3; r += 1) {
      rhs[r] = (rhs[r] as number) + (f[r] as number) * h;
      for (let cc = 0; cc < 3; cc += 1) {
        const row = mtx[r] as number[];
        row[cc] = (row[cc] as number) + (f[r] as number) * (f[cc] as number);
      }
    }
  }
  const sol = solve3(mtx, rhs);
  if (!sol) return result(0, 0, 0, 0);
  const [alpha, beta, gamma] = sol;
  const mean = (alpha + gamma) / 2;
  const gaussian = alpha * gamma - beta * beta;
  const disc = Math.sqrt(Math.max(0, ((alpha - gamma) / 2) ** 2 + beta * beta));
  const safe = (n: number): number => (Number.isFinite(n) ? n : 0);
  return result(safe(gaussian), safe(mean), safe(mean + disc), safe(mean - disc));
}

/* ===================================================================== */
/* Dispatcher                                                            */
/* ===================================================================== */

/* ===================================================================== */
/* Q-15B: parametric architecture (200-node milestone, Spec Q-15A parity) */
/* ===================================================================== */

function defaultGridPoints2D(minx: number, miny: number, maxx: number, maxy: number, z: number): Pt[] {
  const pts: Pt[] = [];
  for (let iy = 0; iy < 3; iy += 1) {
    for (let ix = 0; ix < 3; ix += 1) {
      pts.push([
        minx + (maxx - minx) * ((ix + 0.5) / 3) + (iy % 2 === 0 ? 0.15 : -0.12) * (maxx - minx) * 0.1,
        miny + (maxy - miny) * ((iy + 0.5) / 3),
        z,
      ] as Pt);
    }
  }
  return pts;
}

function voronoiCurves2D(inputs: Inputs): CurveData[] {
  const bmin = vec(inputs, "bounds_min", { x: -10, y: -10, z: 0 });
  const bmax = vec(inputs, "bounds_max", { x: 10, y: 10, z: 0 });
  const minx = Math.min(bmin.x, bmax.x);
  const maxx = Math.max(bmin.x, bmax.x);
  const miny = Math.min(bmin.y, bmax.y);
  const maxy = Math.max(bmin.y, bmax.y);
  const z = bmin.z;
  let sites = vec3ListOf(inputs, "sites").map((p) => ({
    x: Math.min(maxx, Math.max(minx, p.x)),
    y: Math.min(maxy, Math.max(miny, p.y)),
  }));
  if (sites.length === 0) {
    sites = defaultGridPoints2D(minx, miny, maxx, maxy, z).map((p) => ({ x: p[0] as number, y: p[1] as number }));
  }
  const clipBisector = (poly: Array<[number, number]>, si: { x: number; y: number }, sj: { x: number; y: number }): Array<[number, number]> => {
    if (poly.length === 0) return poly;
    const mx = (si.x + sj.x) / 2;
    const my = (si.y + sj.y) / 2;
    const dx = sj.x - si.x;
    const dy = sj.y - si.y;
    const side = (p: [number, number]): number => (p[0] - mx) * dx + (p[1] - my) * dy;
    const out: Array<[number, number]> = [];
    for (let i = 0; i < poly.length; i += 1) {
      const cur = poly[i] as [number, number];
      const prev = poly[(i + poly.length - 1) % poly.length] as [number, number];
      const sc = side(cur);
      const sp = side(prev);
      const curIn = sc <= 1e-12;
      const prevIn = sp <= 1e-12;
      if (curIn !== prevIn) {
        const t = Math.abs(sc - sp) > 1e-15 ? sp / (sp - sc) : 0.5;
        out.push([prev[0] + (cur[0] - prev[0]) * t, prev[1] + (cur[1] - prev[1]) * t]);
      }
      if (curIn) out.push(cur);
    }
    return out;
  };
  const curves: CurveData[] = [];
  sites.forEach((si) => {
    let poly: Array<[number, number]> = [[minx, miny], [maxx, miny], [maxx, maxy], [minx, maxy]];
    for (const sj of sites) {
      if (sj === si) continue;
      poly = clipBisector(poly, si, sj);
      if (poly.length === 0) break;
    }
    if (poly.length >= 3) {
      curves.push({
        points: poly.map(([x, y]) => ({ x, y, z })),
        closed: true,
        kind: "Polyline",
      });
    }
  });
  return curves;
}

function circumcircleContains(a: Pt, b: Pt, c: Pt, d: Pt): boolean {
  const ax = (a[0] as number) - (d[0] as number);
  const ay = (a[1] as number) - (d[1] as number);
  const bx = (b[0] as number) - (d[0] as number);
  const by = (b[1] as number) - (d[1] as number);
  const cx = (c[0] as number) - (d[0] as number);
  const cy = (c[1] as number) - (d[1] as number);
  const det = (ax * ax + ay * ay) * (bx * cy - cx * by)
    - (bx * bx + by * by) * (ax * cy - cx * ay)
    + (cx * cx + cy * cy) * (ax * by - bx * ay);
  const orient = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
  if (Math.abs(orient) < 1e-15) return false;
  return orient > 0 ? det > 1e-12 : det < -1e-12;
}

function delaunayMesh(inputs: Inputs): TriMeshData {
  let pts = vec3ListOf(inputs, "points").map(toPt);
  if (pts.length < 3) {
    pts = Array.from({ length: 6 }, (_, i) => {
      const a = (i / 6) * Math.PI * 2;
      return [5 * Math.cos(a), 5 * Math.sin(a), 0] as Pt;
    });
    pts.push([0, 0, 1] as Pt);
  }
  const xs = pts.map((p) => p[0] as number);
  const ys = pts.map((p) => p[1] as number);
  const minx = Math.min(...xs);
  const maxx = Math.max(...xs);
  const miny = Math.min(...ys);
  const maxy = Math.max(...ys);
  const span = Math.max(maxx - minx, maxy - miny, 1) * 20;
  const cx = (minx + maxx) / 2;
  const cy = (miny + maxy) / 2;
  const sup: Pt[] = [
    [cx - span, cy - span, 0] as Pt,
    [cx + span, cy - span, 0] as Pt,
    [cx, cy + span, 0] as Pt,
  ];
  const all: Pt[] = [...pts, ...sup];
  const nReal = pts.length;
  const orient2 = (t: [number, number, number]): [number, number, number] => {
    const a = all[t[0]] as Pt;
    const b = all[t[1]] as Pt;
    const c = all[t[2]] as Pt;
    const orient = ((b[0] as number) - (a[0] as number)) * ((c[1] as number) - (a[1] as number))
      - ((b[1] as number) - (a[1] as number)) * ((c[0] as number) - (a[0] as number));
    return orient < 0 ? [t[0], t[2], t[1]] as [number, number, number] : t;
  };
  const area2 = (t: [number, number, number]): number => {
    const a = all[t[0]] as Pt;
    const b = all[t[1]] as Pt;
    const c = all[t[2]] as Pt;
    return Math.abs(((b[0] as number) - (a[0] as number)) * ((c[1] as number) - (a[1] as number))
      - ((b[1] as number) - (a[1] as number)) * ((c[0] as number) - (a[0] as number)));
  };
  let tris: Array<[number, number, number]> = [orient2([nReal, nReal + 1, nReal + 2])];
  for (let pi = 0; pi < nReal; pi += 1) {
    const p = all[pi] as Pt;
    const badIdx: number[] = [];
    tris.forEach((t, ti) => {
      if (circumcircleContains(all[t[0]] as Pt, all[t[1]] as Pt, all[t[2]] as Pt, p)) badIdx.push(ti);
    });
    if (badIdx.length === 0) continue;
    const badSet = new Set(badIdx);
    const edgeCount = new Map<string, { a: number; b: number; count: number }>();
    badIdx.forEach((ti) => {
      const t = tris[ti] as [number, number, number];
      for (let e = 0; e < 3; e += 1) {
        const a = t[e] as number;
        const b = t[(e + 1) % 3] as number;
        const key = a < b ? `${a}_${b}` : `${b}_${a}`;
        const entry = edgeCount.get(key);
        if (entry) entry.count += 1;
        else edgeCount.set(key, { a, b, count: 1 });
      }
    });
    tris = tris.filter((_, ti) => !badSet.has(ti));
    for (const entry of edgeCount.values()) {
      if (entry.count === 1) tris.push([entry.a, entry.b, pi] as [number, number, number]);
    }
    tris = tris.map(orient2).filter((t) => area2(t) > 1e-12);
  }
  const mesh = emptyMeshData("Delaunay Mesh");
  for (const t of tris) {
    if (t.some((i) => i >= nReal)) continue;
    addTri(mesh, copyPt(all[t[0]] as Pt), copyPt(all[t[1]] as Pt), copyPt(all[t[2]] as Pt));
  }
  return mesh;
}

function convexHull3DMesh(inputs: Inputs): TriMeshData {
  const seen = new Map<string, Pt>();
  for (const p of vec3ListOf(inputs, "points").map(toPt)) {
    seen.set(`${p[0].toFixed(4)},${p[1].toFixed(4)},${p[2].toFixed(4)}`, p);
  }
  let pts = [...seen.values()];
  if (pts.length < 4) {
    pts = [
      [0, 0, 0] as Pt, [4, 0, 0] as Pt, [0, 4, 0] as Pt, [0, 0, 4] as Pt,
    ];
  }
  interface PlaneRec { n: Pt; d: number; idx: Set<number> }
  const planes = new Map<string, PlaneRec>();
  for (let i = 0; i < pts.length; i += 1) {
    for (let j = i + 1; j < pts.length; j += 1) {
      for (let k = j + 1; k < pts.length; k += 1) {
        const a = pts[i] as Pt;
        const b = pts[j] as Pt;
        const c = pts[k] as Pt;
        let n = crossPt(subPt(b, a), subPt(c, a));
        const len = lengthPt(n);
        if (len < 1e-12) continue;
        n = scalePt(n, 1 / len);
        const d = dotPt(n, a);
        let ok = true;
        const onIdx: number[] = [];
        pts.forEach((p, idx) => {
          const v = dotPt(n, p) - d;
          if (v > 1e-7) ok = false;
          else if (Math.abs(v) <= 1e-7) onIdx.push(idx);
        });
        if (!ok || onIdx.length < 3) continue;
        const key = `${n[0].toFixed(4)},${n[1].toFixed(4)},${n[2].toFixed(4)}|${d.toFixed(4)}`;
        const rec = planes.get(key);
        if (rec) onIdx.forEach((idx) => rec.idx.add(idx));
        else planes.set(key, { n, d, idx: new Set(onIdx) });
      }
    }
  }
  const mesh = emptyMeshData("Convex Hull 3D");
  for (const rec of planes.values()) {
    const onPts = [...rec.idx].map((i) => pts[i] as Pt);
    if (onPts.length < 3) continue;
    const cen = centroidPt(onPts);
    const u = perpOf(rec.n);
    const v = normalizePt(crossPt(rec.n, u), [0, 1, 0]);
    const sorted = [...onPts].sort((p, q) =>
      Math.atan2(dotPt(subPt(p, cen), v), dotPt(subPt(p, cen), u))
      - Math.atan2(dotPt(subPt(q, cen), v), dotPt(subPt(q, cen), u)));
    for (let i = 1; i + 1 < sorted.length; i += 1) {
      addTri(mesh, sorted[0] as Pt, sorted[i] as Pt, sorted[i + 1] as Pt);
    }
  }
  return mesh;
}

function addStrut(mesh: TriMeshData, a: Pt, b: Pt, radius: number, segs = 6): void {
  const axis = normalizePt(subPt(b, a), [0, 0, 1]);
  const u = perpOf(axis, [0, 0, 1]);
  const v = normalizePt(crossPt(axis, u), [0, 1, 0]);
  const ringA: Pt[] = [];
  const ringB: Pt[] = [];
  for (let i = 0; i < segs; i += 1) {
    const th = (i / segs) * Math.PI * 2;
    const off = addPt(scalePt(u, Math.cos(th) * radius), scalePt(v, Math.sin(th) * radius));
    ringA.push(addPt(a, off));
    ringB.push(addPt(b, off));
  }
  for (let i = 0; i < segs; i += 1) {
    const j = (i + 1) % segs;
    addQuad(mesh, ringA[i] as Pt, ringB[i] as Pt, ringB[j] as Pt, ringA[j] as Pt);
    addTri(mesh, a, ringA[j] as Pt, ringA[i] as Pt);
    addTri(mesh, b, ringB[i] as Pt, ringB[j] as Pt);
  }
}

function diagridFrameMesh(inputs: Inputs): TriMeshData {
  const rb = Math.max(0.1, positiveOr(num(inputs, "radius_bottom", 8), 8));
  const rt = Math.max(0.1, positiveOr(num(inputs, "radius_top", 5), 5));
  const height = Math.max(0.1, positiveOr(num(inputs, "height", 30), 30));
  const uDivs = clampInt(int(inputs, "u_divisions", 12), 3, 48);
  const vDivs = clampInt(int(inputs, "v_divisions", 6), 1, 32);
  const memberR = Math.max(0.01, positiveOr(num(inputs, "member_radius", 0.25), 0.25));
  const nodeAt = (row: number, col: number): Pt => {
    const t = row / vDivs;
    const r = rb + (rt - rb) * t;
    const a = (col / uDivs) * Math.PI * 2;
    return [r * Math.cos(a), r * Math.sin(a), height * t] as Pt;
  };
  const mesh = emptyMeshData("Diagrid Frame");
  for (let row = 0; row < vDivs; row += 1) {
    for (let col = 0; col < uDivs; col += 1) {
      const a = nodeAt(row, col);
      const b = nodeAt(row, col + 1);
      const c = nodeAt(row + 1, col);
      const d = nodeAt(row + 1, col + 1);
      addStrut(mesh, a, c, memberR);
      addStrut(mesh, a, d, memberR);
      addStrut(mesh, b, c, memberR);
      addStrut(mesh, a, b, memberR);
    }
  }
  for (let col = 0; col < uDivs; col += 1) {
    addStrut(mesh, nodeAt(vDivs, col), nodeAt(vDivs, col + 1), memberR);
  }
  return mesh;
}

function waffleRibsMesh(inputs: Inputs): TriMeshData {
  let mesh = geomOf(inputs, "geometry");
  if (mesh.positions.length === 0) mesh = makeBox(10, 10, 1, { x: 0, y: 0, z: 0.5 });
  const bounds = boundsOf(mesh);
  const out = emptyMeshData("Waffle Ribs");
  if (!bounds) return out;
  const nx = clampInt(int(inputs, "nx", 5), 1, 24);
  const ny = clampInt(int(inputs, "ny", 5), 1, 24);
  const thick = Math.max(0.01, positiveOr(num(inputs, "thickness", 0.15), 0.15));
  const minx = bounds.min[0] as number;
  const maxx = bounds.max[0] as number;
  const miny = bounds.min[1] as number;
  const maxy = bounds.max[1] as number;
  const minz = bounds.min[2] as number;
  const topZ = bounds.max[2] as number;
  const samples = 17;
  const topAt = (x: number, y: number): Pt => {
    const hit = rayHitOnMesh(mesh, [x, y, topZ + 1] as Pt, [0, 0, -1] as Pt);
    if (hit) return hit;
    return closestPointOnMesh(mesh, [x, y, topZ] as Pt).point;
  };
  const addRibWall = (tops: Pt[], axisIsX: boolean): void => {
    const off: Pt = axisIsX ? [thick / 2, 0, 0] : [0, thick / 2, 0];
    const negOff = scalePt(off, -1);
    const topA = tops.map((p) => addPt(p, negOff));
    const topB = tops.map((p) => addPt(p, off));
    const botA = topA.map((p) => [p[0] as number, p[1] as number, minz] as Pt);
    const botB = topB.map((p) => [p[0] as number, p[1] as number, minz] as Pt);
    for (let i = 0; i + 1 < tops.length; i += 1) {
      addQuad(out, topA[i] as Pt, topA[i + 1] as Pt, botA[i + 1] as Pt, botA[i] as Pt);
      addQuad(out, topB[i + 1] as Pt, topB[i] as Pt, botB[i] as Pt, botB[i + 1] as Pt);
      addQuad(out, topA[i] as Pt, topB[i] as Pt, topB[i + 1] as Pt, topA[i + 1] as Pt);
      addQuad(out, botA[i + 1] as Pt, botB[i + 1] as Pt, botB[i] as Pt, botA[i] as Pt);
    }
    addQuad(out, topA[0] as Pt, botA[0] as Pt, botB[0] as Pt, topB[0] as Pt);
    const last = tops.length - 1;
    addQuad(out, botA[last] as Pt, botB[last] as Pt, topB[last] as Pt, topA[last] as Pt);
  };
  for (let i = 0; i < nx; i += 1) {
    const x = minx + ((i + 1) / (nx + 1)) * (maxx - minx);
    const tops: Pt[] = [];
    for (let s = 0; s < samples; s += 1) {
      const y = miny + (s / (samples - 1)) * (maxy - miny);
      tops.push(topAt(x, y));
    }
    addRibWall(tops, true);
  }
  for (let j = 0; j < ny; j += 1) {
    const y = miny + ((j + 1) / (ny + 1)) * (maxy - miny);
    const tops: Pt[] = [];
    for (let s = 0; s < samples; s += 1) {
      const x = minx + (s / (samples - 1)) * (maxx - minx);
      tops.push(topAt(x, y));
    }
    addRibWall(tops, false);
  }
  return out;
}

function attractorFieldOutputs(inputs: Inputs): Record<string, PinValue> {
  const points = vec3ListOf(inputs, "points");
  const attractors = vec3ListOf(inputs, "attractors");
  const radius = Math.max(1e-9, Math.abs(finiteOr(num(inputs, "radius", 10), 10)));
  const minVal = finiteOr(num(inputs, "min_val", 0), 0);
  const maxVal = finiteOr(num(inputs, "max_val", 1), 1);
  const attPts = attractors.map(toPt);
  const values = points.map((p) => {
    if (attPts.length === 0) return minVal;
    let dmin = Infinity;
    for (const a of attPts) dmin = Math.min(dmin, lengthPt(subPt(toPt(p), a)));
    const t = Math.min(1, Math.max(0, 1 - dmin / radius));
    return minVal + (maxVal - minVal) * t;
  });
  return { values: { kind: "FloatList", value: values } };
}

function geodesicDomeMesh(inputs: Inputs): TriMeshData {
  const center = toPt(vec(inputs, "center"));
  const radius = Math.max(0.01, positiveOr(num(inputs, "radius", 6), 6));
  const freq = clampInt(int(inputs, "frequency", 2), 1, 5);
  const t = (1 + Math.sqrt(5)) / 2;
  const raw: Pt[] = [
    [-1, t, 0], [1, t, 0], [-1, -t, 0], [1, -t, 0],
    [0, -1, t], [0, 1, t], [0, -1, -t], [0, 1, -t],
    [t, 0, -1], [t, 0, 1], [-t, 0, -1], [-t, 0, 1],
  ].map((p) => {
    const v = normalizePt(p as Pt, [0, 0, 1]);
    return addPt(center, scalePt(v, radius));
  });
  let faces: Array<[Pt, Pt, Pt]> = [
    [0, 11, 5], [0, 5, 1], [0, 1, 7], [0, 7, 10], [0, 10, 11],
    [1, 5, 9], [5, 11, 4], [11, 10, 2], [10, 7, 6], [7, 1, 8],
    [3, 9, 4], [3, 4, 2], [3, 2, 6], [3, 6, 8], [3, 8, 9],
    [4, 9, 5], [2, 4, 11], [6, 2, 10], [8, 6, 7], [9, 8, 1],
  ].map(([a, b, c]) => [raw[a] as Pt, raw[b] as Pt, raw[c] as Pt] as [Pt, Pt, Pt]);
  const project = (p: Pt): Pt => {
    const dir = subPt(p, center);
    const v = normalizePt(dir, [0, 0, 1]);
    return addPt(center, scalePt(v, radius));
  };
  for (let level = 0; level < freq; level += 1) {
    const next: Array<[Pt, Pt, Pt]> = [];
    for (const [a, b, c] of faces) {
      const ab = project(scalePt(addPt(a, b), 0.5));
      const bc = project(scalePt(addPt(b, c), 0.5));
      const ca = project(scalePt(addPt(c, a), 0.5));
      next.push([a, ab, ca], [b, bc, ab], [c, ca, bc], [ab, bc, ca]);
    }
    faces = next;
  }
  const mesh = emptyMeshData("Geodesic Dome");
  for (const [a, b, c] of faces) addTri(mesh, a, b, c);
  return mesh;
}

function hexGridCurves(inputs: Inputs): CurveData[] {
  const origin = vec(inputs, "origin");
  const cols = clampInt(int(inputs, "cols", 4), 1, 64);
  const rows = clampInt(int(inputs, "rows", 3), 1, 64);
  const radius = Math.max(0.01, positiveOr(num(inputs, "radius", 1), 1));
  const curves: CurveData[] = [];
  for (let r = 0; r < rows; r += 1) {
    for (let c = 0; c < cols; c += 1) {
      const cx = origin.x + radius * Math.sqrt(3) * (c + (r % 2 === 1 ? 0.5 : 0));
      const cy = origin.y + radius * 1.5 * r;
      const pts: Vec3[] = [];
      for (let i = 0; i < 6; i += 1) {
        const a = ((60 * i + 30) * Math.PI) / 180;
        pts.push({ x: cx + radius * Math.cos(a), y: cy + radius * Math.sin(a), z: origin.z });
      }
      curves.push({ points: pts, closed: true, kind: "Polyline" });
    }
  }
  return curves;
}

function spiralStairMesh(inputs: Inputs): TriMeshData {
  const center = vec(inputs, "center");
  const innerR = Math.max(0.01, positiveOr(num(inputs, "inner_radius", 1), 1));
  const outerR = Math.max(innerR + 0.01, positiveOr(num(inputs, "outer_radius", 4), 4));
  const height = Math.max(0.01, positiveOr(num(inputs, "height", 6), 6));
  const turns = Math.abs(finiteOr(num(inputs, "turns", 1), 1)) || 1;
  const steps = clampInt(int(inputs, "steps", 18), 1, 256);
  const thick = Math.max(0.03, (height / steps) * 0.55);
  const totalAngle = turns * Math.PI * 2;
  const mesh = emptyMeshData("Spiral Stair");
  const sub = 3;
  for (let s = 0; s < steps; s += 1) {
    const a0 = (s / steps) * totalAngle;
    const a1 = a0 + (totalAngle / steps) * 0.92;
    const zTop = center.z + height * ((s + 1) / steps);
    const zBot = zTop - thick;
    const pt = (r: number, a: number, z: number): Pt =>
      [center.x + r * Math.cos(a), center.y + r * Math.sin(a), z] as Pt;
    for (let i = 0; i < sub; i += 1) {
      const aa = a0 + ((a1 - a0) * i) / sub;
      const bb = a0 + ((a1 - a0) * (i + 1)) / sub;
      addQuad(mesh, pt(innerR, aa, zTop), pt(outerR, aa, zTop), pt(outerR, bb, zTop), pt(innerR, bb, zTop));
      addQuad(mesh, pt(innerR, bb, zBot), pt(outerR, bb, zBot), pt(outerR, aa, zBot), pt(innerR, aa, zBot));
      addQuad(mesh, pt(outerR, aa, zTop), pt(outerR, aa, zBot), pt(outerR, bb, zBot), pt(outerR, bb, zTop));
      addQuad(mesh, pt(innerR, bb, zTop), pt(innerR, bb, zBot), pt(innerR, aa, zBot), pt(innerR, aa, zTop));
    }
    addQuad(mesh, pt(innerR, a0, zTop), pt(innerR, a0, zBot), pt(outerR, a0, zBot), pt(outerR, a0, zTop));
    addQuad(mesh, pt(outerR, a1, zTop), pt(outerR, a1, zBot), pt(innerR, a1, zBot), pt(innerR, a1, zTop));
  }
  return mesh;
}

function pointInMesh(mesh: TriMeshData, p: Pt): boolean {
  const dir: Pt = [1, 0, 0];
  let crossings = 0;
  for (let i = 0; i + 2 < mesh.indices.length; i += 3) {
    const a = mesh.positions[mesh.indices[i] as number];
    const b = mesh.positions[mesh.indices[i + 1] as number];
    const c = mesh.positions[mesh.indices[i + 2] as number];
    if (!a || !b || !c) continue;
    const e1 = subPt(b, a);
    const e2 = subPt(c, a);
    const pvec = crossPt(dir, e2);
    const det = dotPt(e1, pvec);
    if (Math.abs(det) < 1e-12) continue;
    const invDet = 1 / det;
    const tvec = subPt(p, a);
    const u = dotPt(tvec, pvec) * invDet;
    if (u < -1e-9 || u > 1 + 1e-9) continue;
    const qvec = crossPt(tvec, e1);
    const v = dotPt(dir, qvec) * invDet;
    if (v < -1e-9 || u + v > 1 + 1e-9) continue;
    const tt = dotPt(e2, qvec) * invDet;
    if (tt > 1e-7) crossings += 1;
  }
  return crossings % 2 === 1;
}

function voxelMassingMesh(inputs: Inputs): TriMeshData {
  let mesh = geomOf(inputs, "geometry");
  if (mesh.positions.length === 0) mesh = makeBox(4, 4, 2, { x: 0, y: 0, z: 1 });
  const bounds = boundsOf(mesh);
  if (!bounds) return emptyMeshData("Voxel Massing");
  let voxel = Math.max(0.01, positiveOr(num(inputs, "voxel_size", 1), 1));
  const sizeX = Math.max(bounds.size[0] as number, 1e-9);
  const sizeY = Math.max(bounds.size[1] as number, 1e-9);
  const sizeZ = Math.max(bounds.size[2] as number, 1e-9);
  let nx = Math.max(1, Math.ceil(sizeX / voxel));
  let ny = Math.max(1, Math.ceil(sizeY / voxel));
  let nz = Math.max(1, Math.ceil(sizeZ / voxel));
  while (nx * ny * nz > 3000) {
    voxel *= 1.3;
    nx = Math.max(1, Math.ceil(sizeX / voxel));
    ny = Math.max(1, Math.ceil(sizeY / voxel));
    nz = Math.max(1, Math.ceil(sizeZ / voxel));
  }
  const minx = bounds.min[0] as number;
  const miny = bounds.min[1] as number;
  const minz = bounds.min[2] as number;
  const boxes: TriMeshData[] = [];
  for (let iz = 0; iz < nz; iz += 1) {
    for (let iy = 0; iy < ny; iy += 1) {
      for (let ix = 0; ix < nx; ix += 1) {
        const cxp = minx + (ix + 0.5) * voxel;
        const cyp = miny + (iy + 0.5) * voxel;
        const czp = minz + (iz + 0.5) * voxel;
        let inside = pointInMesh(mesh, [cxp, cyp, czp] as Pt);
        if (!inside) {
          outer: for (const sx of [-0.5, 0.5]) {
            for (const sy of [-0.5, 0.5]) {
              for (const sz of [-0.5, 0.5]) {
                if (pointInMesh(mesh, [cxp + sx * voxel, cyp + sy * voxel, czp + sz * voxel] as Pt)) {
                  inside = true;
                  break outer;
                }
              }
            }
          }
        }
        if (!inside) {
          inside = mesh.positions.some((p) =>
            (p[0] as number) >= minx + ix * voxel && (p[0] as number) <= minx + (ix + 1) * voxel
            && (p[1] as number) >= miny + iy * voxel && (p[1] as number) <= miny + (iy + 1) * voxel
            && (p[2] as number) >= minz + iz * voxel && (p[2] as number) <= minz + (iz + 1) * voxel);
        }
        if (inside) boxes.push(makeBox(voxel * 0.98, voxel * 0.98, voxel * 0.98, { x: cxp, y: cyp, z: czp }));
      }
    }
  }
  if (boxes.length === 0) return emptyMeshData("Voxel Massing");
  return mergeMeshes(boxes, "Voxel Massing");
}

function solarIncidenceOutputs(inputs: Inputs): Record<string, PinValue> {
  const mesh = geomOf(inputs, "geometry");
  const sun = normalizePt(toPt(vec(inputs, "sun_dir", { x: 0.5, y: -0.5, z: 1 })), [0, 0, 1]);
  const vals: number[] = [];
  for (let i = 0; i + 2 < mesh.indices.length; i += 3) {
    const a = mesh.positions[mesh.indices[i] as number];
    const b = mesh.positions[mesh.indices[i + 1] as number];
    const c = mesh.positions[mesh.indices[i + 2] as number];
    if (!a || !b || !c) continue;
    const n = crossPt(subPt(b, a), subPt(c, a));
    const len = lengthPt(n);
    if (len < 1e-12) {
      vals.push(0);
      continue;
    }
    const cos = dotPt(scalePt(n, 1 / len), sun);
    vals.push(Math.min(1, Math.max(0, cos)));
  }
  const avg = vals.length > 0 ? vals.reduce((s, v) => s + v, 0) / vals.length : 0;
  return {
    incidences: { kind: "FloatList", value: vals },
    values: { kind: "FloatList", value: [...vals] },
    average: fv(avg),
  };
}

function meshShortPathCurve(inputs: Inputs): CurveData {
  const mesh = geomOf(inputs, "geometry");
  if (mesh.positions.length === 0) return emptyCurveData();
  const { pts, faces } = weldMesh(mesh);
  if (pts.length === 0) return emptyCurveData();
  const adj = new Map<number, Array<[number, number]>>();
  const addAdj = (a: number, b: number): void => {
    const w = lengthPt(subPt(pts[a] as Pt, pts[b] as Pt));
    const la = adj.get(a) ?? [];
    la.push([b, w]);
    adj.set(a, la);
  };
  for (const [a, b, c] of faces) {
    addAdj(a, b); addAdj(b, a);
    addAdj(b, c); addAdj(c, b);
    addAdj(c, a); addAdj(a, c);
  }
  const start = Math.min(pts.length - 1, Math.max(0, Math.trunc(finiteOr(num(inputs, "start_vertex", 0), 0))));
  const end = Math.min(pts.length - 1, Math.max(0, Math.trunc(finiteOr(num(inputs, "end_vertex", 1), 1))));
  if (start === end) {
    return { points: [toVec3(pts[start] as Pt)], closed: false, kind: "Polyline" };
  }
  const dist = new Map<number, number>([[start, 0]]);
  const prev = new Map<number, number>();
  const done = new Set<number>();
  while (true) {
    let cur = -1;
    let best = Infinity;
    for (const [v, d] of dist) {
      if (!done.has(v) && d < best) { best = d; cur = v; }
    }
    if (cur < 0 || cur === end) break;
    done.add(cur);
    for (const [nb, w] of adj.get(cur) ?? []) {
      const nd = best + w;
      if (nd < (dist.get(nb) ?? Infinity)) {
        dist.set(nb, nd);
        prev.set(nb, cur);
      }
    }
  }
  if (!dist.has(end)) {
    return { points: [toVec3(pts[start] as Pt), toVec3(pts[end] as Pt)], closed: false, kind: "Polyline" };
  }
  const path: Pt[] = [];
  let cur = end;
  path.push(pts[cur] as Pt);
  while (cur !== start) {
    cur = prev.get(cur) as number;
    path.push(pts[cur] as Pt);
  }
  path.reverse();
  return { points: path.map(toVec3), closed: false, kind: "Polyline" };
}

function isolines2DCurves(inputs: Inputs): CurveData[] {
  const cols = clampInt(int(inputs, "cols", 5), 2, 256);
  const rows = clampInt(int(inputs, "rows", 5), 2, 256);
  const bmin = vec(inputs, "bounds_min", { x: 0, y: 0, z: 0 });
  const bmax = vec(inputs, "bounds_max", { x: 10, y: 10, z: 0 });
  const level = finiteOr(num(inputs, "level", 0.5), 0.5);
  const rawPin = inputs["values"];
  const raw = rawPin?.kind === "FloatList" ? rawPin.value : [];
  const values: number[] = [];
  for (let i = 0; i < cols * rows; i += 1) {
    const fallback = Math.exp(-(((i % cols) / Math.max(1, cols - 1) - 0.5) ** 2 + ((Math.floor(i / cols) / Math.max(1, rows - 1) - 0.5) ** 2)) * 6);
    values.push(i < raw.length ? finiteOr(raw[i] as number, fallback) : fallback);
  }
  const at = (c: number, r: number): number => values[r * cols + c] as number;
  const pos = (c: number, r: number): Pt => [
    bmin.x + ((bmax.x - bmin.x) * c) / Math.max(1, cols - 1),
    bmin.y + ((bmax.y - bmin.y) * r) / Math.max(1, rows - 1),
    bmin.z,
  ] as Pt;
  const interp = (p0: Pt, v0: number, p1: Pt, v1: number): Pt => {
    const t = Math.abs(v1 - v0) > 1e-15 ? (level - v0) / (v1 - v0) : 0.5;
    return addPt(p0, scalePt(subPt(p1, p0), Math.min(1, Math.max(0, t))));
  };
  const segs: Array<[Pt, Pt]> = [];
  for (let r = 0; r + 1 < rows; r += 1) {
    for (let c = 0; c + 1 < cols; c += 1) {
      const bl = pos(c, r);
      const br = pos(c + 1, r);
      const tr = pos(c + 1, r + 1);
      const tl = pos(c, r + 1);
      const vbl = at(c, r);
      const vbr = at(c + 1, r);
      const vtr = at(c + 1, r + 1);
      const vtl = at(c, r + 1);
      const edges: Array<[Pt, Pt, number, number]> = [
        [bl, br, vbl, vbr],
        [br, tr, vbr, vtr],
        [tl, tr, vtl, vtr],
        [bl, tl, vbl, vtl],
      ];
      const crossings: Pt[] = [];
      const crossEdge: Array<number | null> = [null, null, null, null];
      edges.forEach(([p0, p1, v0, v1], ei) => {
        if ((v0 >= level) !== (v1 >= level)) {
          crossEdge[ei] = crossings.length;
          crossings.push(interp(p0, v0, p1, v1));
        }
      });
      if (crossings.length === 2) {
        segs.push([crossings[0] as Pt, crossings[1] as Pt]);
      } else if (crossings.length === 4) {
        const avg = (vbl + vbr + vtr + vtl) / 4;
        const b = crossings[crossEdge[0] as number] as Pt;
        const ri = crossings[crossEdge[1] as number] as Pt;
        const t = crossings[crossEdge[2] as number] as Pt;
        const l = crossings[crossEdge[3] as number] as Pt;
        if (avg >= level) {
          segs.push([b, ri]);
          segs.push([t, l]);
        } else {
          segs.push([b, l]);
          segs.push([ri, t]);
        }
      }
    }
  }
  const cellX = Math.abs(bmax.x - bmin.x) / Math.max(1, cols - 1);
  const cellY = Math.abs(bmax.y - bmin.y) / Math.max(1, rows - 1);
  const tol = Math.max(1e-6, Math.hypot(cellX, cellY) * 0.01);
  const curves: CurveData[] = [];
  for (const chain of chainAllSegments(segs, tol)) {
    let pts = chain;
    let closed = false;
    if (pts.length > 2 && lengthPt(subPt(pts[0] as Pt, pts[pts.length - 1] as Pt)) <= tol) {
      closed = true;
      pts = pts.slice(0, -1);
    }
    if (pts.length >= 2) curves.push({ points: pts.map(toVec3), closed, kind: "Polyline" });
  }
  return curves;
}
/* ===================================================================== */
/* Q-19B: Curve Boolean 2D / Offset 2D Miter / Section Properties 2D /    */
/* Shadow Footprint / Code-Checked Stair Run                             */
/* ===================================================================== */

function ring2DOfCurve(curve: CurveData): Pt2[] {
  const raw: Pt2[] = curve.points.map((p) => [finiteOr(p.x, 0), finiteOr(p.y, 0)] as Pt2);
  const pts: Pt2[] = [];
  for (const p of raw) {
    const last = pts[pts.length - 1];
    if (!last || Math.abs(p[0] - last[0]) > 1e-12 || Math.abs(p[1] - last[1]) > 1e-12) pts.push(p);
  }
  if (curve.closed && pts.length > 1) {
    const first = pts[0] as Pt2;
    const last = pts[pts.length - 1] as Pt2;
    if (Math.abs(first[0] - last[0]) <= 1e-12 && Math.abs(first[1] - last[1]) <= 1e-12) pts.pop();
  }
  return pts;
}

function signedArea2(pts: Pt2[]): number {
  let total = 0;
  for (let i = 0; i < pts.length; i += 1) {
    const a = pts[i] as Pt2;
    const b = pts[(i + 1) % pts.length] as Pt2;
    total += a[0] * b[1] - b[0] * a[1];
  }
  return total / 2;
}

function ensureCcw2(pts: Pt2[]): Pt2[] {
  return signedArea2(pts) < 0 ? [...pts].reverse() : [...pts];
}

function pointOnSegment2(p: Pt2, a: Pt2, b: Pt2, eps = 1e-9): boolean {
  const cross = (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
  if (Math.abs(cross) > eps) return false;
  const dot = (p[0] - a[0]) * (p[0] - b[0]) + (p[1] - a[1]) * (p[1] - b[1]);
  return dot <= eps;
}

function pointInRing2(p: Pt2, ring: Pt2[]): boolean {
  if (ring.length < 3) return false;
  for (let i = 0; i < ring.length; i += 1) {
    if (pointOnSegment2(p, ring[i] as Pt2, ring[(i + 1) % ring.length] as Pt2)) return true;
  }
  let inside = false;
  for (let i = 0, j = ring.length - 1; i < ring.length; j = i++) {
    const a = ring[i] as Pt2;
    const b = ring[j] as Pt2;
    if (
      (a[1] > p[1]) !== (b[1] > p[1])
      && p[0] < ((b[0] - a[0]) * (p[1] - a[1])) / (b[1] - a[1]) + a[0]
    ) {
      inside = !inside;
    }
  }
  return inside;
}

interface BooleanHit { id: number; p: Pt2; aEdge: number; bEdge: number; aT: number; bT: number }
interface BooleanNode { p: Pt2; hitId: number | null }
interface BooleanArc { pts: Pt2[]; from: number; to: number }

function expandRingWithHits(ring: Pt2[], hits: BooleanHit[], isA: boolean): BooleanNode[] {
  const nodes: BooleanNode[] = [];
  for (let i = 0; i < ring.length; i += 1) {
    nodes.push({ p: ring[i] as Pt2, hitId: null });
    const onEdge = hits
      .filter((h) => (isA ? h.aEdge === i : h.bEdge === i))
      .sort((x, y) => (isA ? x.aT - y.aT : x.bT - y.bT));
    for (const h of onEdge) nodes.push({ p: h.p, hitId: h.id });
  }
  return nodes;
}

function arcsOfRing(nodes: BooleanNode[], other: Pt2[]): Array<BooleanArc & { insideOther: boolean }> {
  const arcs: Array<BooleanArc & { insideOther: boolean }> = [];
  const hitIdx = nodes.flatMap((n, i) => (n.hitId !== null ? [i] : []));
  if (hitIdx.length < 2) return arcs;
  for (let k = 0; k < hitIdx.length; k += 1) {
    const start = hitIdx[k] as number;
    const end = hitIdx[(k + 1) % hitIdx.length] as number;
    const pts: Pt2[] = [];
    for (let i = start; ; i = (i + 1) % nodes.length) {
      pts.push((nodes[i] as BooleanNode).p);
      if (i === end) break;
    }
    const firstEdgeMid: Pt2 = pts.length >= 2
      ? [
        ((pts[0] as Pt2)[0] + (pts[1] as Pt2)[0]) / 2,
        ((pts[0] as Pt2)[1] + (pts[1] as Pt2)[1]) / 2,
      ]
      : (pts[0] as Pt2);
    arcs.push({
      pts,
      from: (nodes[start] as BooleanNode).hitId as number,
      to: (nodes[end] as BooleanNode).hitId as number,
      insideOther: pointInRing2(firstEdgeMid, other),
    });
  }
  return arcs;
}

function chainBooleanArcs(selected: BooleanArc[]): Pt2[][] {
  const byStart = new Map<number, number[]>();
  selected.forEach((arc, i) => {
    const list = byStart.get(arc.from) ?? [];
    list.push(i);
    byStart.set(arc.from, list);
  });
  const used = new Array<boolean>(selected.length).fill(false);
  const loops: Pt2[][] = [];
  for (let s = 0; s < selected.length; s += 1) {
    if (used[s]) continue;
    used[s] = true;
    const first = selected[s] as BooleanArc;
    const pts: Pt2[] = [...first.pts];
    let current: BooleanArc = first;
    let guard = 0;
    while (current.to !== first.from && guard <= selected.length + 1) {
      guard += 1;
      const candidates = (byStart.get(current.to) ?? []).filter((i) => !used[i]);
      if (candidates.length === 0) break;
      const nextIdx = candidates[0] as number;
      used[nextIdx] = true;
      current = selected[nextIdx] as BooleanArc;
      pts.push(...current.pts.slice(1));
    }
    if (current.to !== first.from) continue; // open chain (degenerate touch): drop it
    if (pts.length > 1) {
      const a = pts[0] as Pt2;
      const b = pts[pts.length - 1] as Pt2;
      if (Math.abs(a[0] - b[0]) <= 1e-12 && Math.abs(a[1] - b[1]) <= 1e-12) pts.pop();
    }
    const cleaned: Pt2[] = [];
    for (const p of pts) {
      const last = cleaned[cleaned.length - 1];
      if (!last || Math.abs(p[0] - last[0]) > 1e-12 || Math.abs(p[1] - last[1]) > 1e-12) cleaned.push(p);
    }
    if (cleaned.length >= 3 && Math.abs(signedArea2(cleaned)) > 1e-12) {
      loops.push(ensureCcw2(cleaned));
    }
  }
  return loops;
}

function boolean2DLoops(aIn: Pt2[], bIn: Pt2[], op: string): Pt2[][] {
  const a = ensureCcw2(aIn);
  const b = ensureCcw2(bIn);
  if (a.length < 3 || b.length < 3) return [];
  const opNorm = op.trim().toLowerCase();
  const mode = opNorm === "intersection" || opNorm === "inter"
    ? "intersection"
    : opNorm === "difference" || opNorm === "subtract" || opNorm === "sub" || opNorm === "minus"
      ? "difference"
      : opNorm === "xor" || opNorm === "symmetric_difference" || opNorm === "symmetricdifference"
        ? "xor"
        : "union";

  const hits: BooleanHit[] = [];
  let hitSeq = 0;
  for (let i = 0; i < a.length; i += 1) {
    const a0 = a[i] as Pt2;
    const a1 = a[(i + 1) % a.length] as Pt2;
    const ra: Pt2 = [a1[0] - a0[0], a1[1] - a0[1]];
    for (let j = 0; j < b.length; j += 1) {
      const b0 = b[j] as Pt2;
      const b1 = b[(j + 1) % b.length] as Pt2;
      const rb: Pt2 = [b1[0] - b0[0], b1[1] - b0[1]];
      const denom = ra[0] * rb[1] - ra[1] * rb[0];
      if (Math.abs(denom) < 1e-15) continue;
      const qp: Pt2 = [b0[0] - a0[0], b0[1] - a0[1]];
      const t = (qp[0] * rb[1] - qp[1] * rb[0]) / denom;
      const u = (qp[0] * ra[1] - qp[1] * ra[0]) / denom;
      if (t <= 1e-9 || t >= 1 - 1e-9 || u <= 1e-9 || u >= 1 - 1e-9) continue;
      hits.push({
        id: hitSeq,
        p: [a0[0] + ra[0] * t, a0[1] + ra[1] * t],
        aEdge: i,
        bEdge: j,
        aT: t,
        bT: u,
      });
      hitSeq += 1;
    }
  }

  if (hits.length === 0) {
    const aInB = pointInRing2(a[0] as Pt2, b);
    const bInA = pointInRing2(b[0] as Pt2, a);
    switch (mode) {
      case "intersection":
        return aInB ? [a] : bInA ? [b] : [];
      case "difference":
        if (aInB) return [];
        if (bInA) return [a, [...b].reverse()];
        return [a];
      case "xor":
        if (aInB) return [[...b].reverse(), a];
        if (bInA) return [a, [...b].reverse()];
        return [a, b];
      default:
        return aInB ? [b] : bInA ? [a] : [a, b];
    }
  }

  const nodesA = expandRingWithHits(a, hits, true);
  const nodesB = expandRingWithHits(b, hits, false);
  const arcsA = arcsOfRing(nodesA, b);
  const arcsB = arcsOfRing(nodesB, a);
  const aOut: BooleanArc[] = arcsA.filter((x) => !x.insideOther).map(({ pts, from, to }) => ({ pts, from, to }));
  const aInArcs: BooleanArc[] = arcsA.filter((x) => x.insideOther).map(({ pts, from, to }) => ({ pts, from, to }));
  const bOut: BooleanArc[] = arcsB.filter((x) => !x.insideOther).map(({ pts, from, to }) => ({ pts, from, to }));
  const bInArcs: BooleanArc[] = arcsB.filter((x) => x.insideOther).map(({ pts, from, to }) => ({ pts, from, to }));
  const reversed = (arc: BooleanArc): BooleanArc => ({
    pts: [...arc.pts].reverse(),
    from: arc.to,
    to: arc.from,
  });

  switch (mode) {
    case "intersection":
      return chainBooleanArcs([...aInArcs, ...bInArcs]);
    case "difference":
      return chainBooleanArcs([...aOut, ...bInArcs.map(reversed)]);
    case "xor":
      return [
        ...chainBooleanArcs([...aOut, ...bInArcs.map(reversed)]),
        ...chainBooleanArcs([...bOut, ...aInArcs.map(reversed)]),
      ];
    default:
      return chainBooleanArcs([...aOut, ...bOut]);
  }
}

function boolean2DCurves(inputs: Inputs): CurveData[] {
  const curveA = curveOf(inputs, "curve_a");
  const curveB = curveOf(inputs, "curve_b");
  const a = ring2DOfCurve(curveA);
  const b = ring2DOfCurve(curveB);
  const z = curveA.points[0] ? finiteOr(curveA.points[0].z, 0) : 0;
  const opRaw = inputs["operation"];
  const op = opRaw?.kind === "String" ? opRaw.value : "union";
  return boolean2DLoops(a, b, op).map((loop) => ({
    points: loop.map(([x, y]) => ({ x, y, z })),
    closed: true,
    kind: "Polyline" as CurveData["kind"],
  }));
}

function offset2DMiterCurve(curve: CurveData, distanceIn: number, miterLimitIn: number): CurveData {
  let pts = curvePts(curve);
  pts = pts.filter((p, i) => i === 0 || lengthPt(subPt(p, pts[i - 1] as Pt)) > 1e-12);
  if (curve.closed && pts.length > 1 && lengthPt(subPt(pts[0] as Pt, pts[pts.length - 1] as Pt)) <= 1e-12) {
    pts = pts.slice(0, -1);
  }
  if (pts.length < 2) return cloneCurve(curve);
  const distance = finiteOr(distanceIn, 0);
  const limitRatio = Math.max(0, finiteOr(miterLimitIn, 4));
  // Closed rings offset outward for a positive distance (independent of winding).
  let effective = distance;
  if (curve.closed) {
    const signed = signedArea2(pts.map((p) => [p[0] as number, p[1] as number] as Pt2));
    if (signed > 0) effective = -distance;
  }
  const normal2 = (e: Pt): Pt => [-(e[1] as number), e[0] as number, 0];
  const out: Pt[] = [];
  const pushPt = (p: Pt): void => {
    const last = out[out.length - 1];
    if (!last || lengthPt(subPt(p, last)) > 1e-12) out.push(copyPt(p));
  };
  const n = pts.length;
  const vertexAt = (i: number): Pt => pts[(((i % n) + n) % n)] as Pt;
  const joinAt = (i: number): void => {
    const p = vertexAt(i);
    const prev = curve.closed ? vertexAt(i - 1) : vertexAt(Math.max(0, i - 1));
    const next = curve.closed ? vertexAt(i + 1) : vertexAt(Math.min(n - 1, i + 1));
    const e1 = normalizePt(subPt(p, prev), [1, 0, 0]);
    const e2 = normalizePt(subPt(next, p), [1, 0, 0]);
    const n1 = normal2(e1);
    const n2 = normal2(e2);
    const p1: Pt = addPt(p, scalePt(n1, effective));
    const p2: Pt = addPt(p, scalePt(n2, effective));
    const denom = (e1[0] as number) * (e2[1] as number) - (e1[1] as number) * (e2[0] as number);
    if (Math.abs(denom) < 1e-12 || effective === 0) {
      pushPt(p1);
      return;
    }
    // Intersection of the two offset lines (2D, z held at the vertex z).
    const dx = (p2[0] as number) - (p1[0] as number);
    const dy = (p2[1] as number) - (p1[1] as number);
    const s = (dx * (e2[1] as number) - dy * (e2[0] as number)) / denom;
    const miter: Pt = [p1[0] as number + (e1[0] as number) * s, p1[1] as number + (e1[1] as number) * s, p[2] as number];
    const miterLen = Math.hypot((miter[0] as number) - (p[0] as number), (miter[1] as number) - (p[1] as number));
    if (miterLen <= limitRatio * Math.abs(effective) + 1e-12) {
      pushPt(miter);
    } else {
      // Bevel join: both edge-offset points at this vertex.
      pushPt(p1);
      pushPt(p2);
    }
  };
  if (curve.closed) {
    for (let i = 0; i < n; i += 1) joinAt(i);
  } else {
    // An open end has one incident edge, not a miter against a synthetic +X edge.
    const endAt = (i: number, edge: number): void => {
      const p = vertexAt(i);
      const [dx, dy] = subPt(vertexAt(edge + 1), vertexAt(edge));
      const length = Math.hypot(dx, dy);
      if (length <= 1e-12) { pushPt(p); return; }
      pushPt([p[0] - dy / length * effective, p[1] + dx / length * effective, p[2]]);
    };
    endAt(0, 0);
    for (let i = 1; i < n - 1; i += 1) joinAt(i);
    endAt(n - 1, n - 2);
  }
  return { points: out.map(toVec3), closed: curve.closed, kind: "Polyline" };
}

function sectionProps2DOutputs(inputs: Inputs): Record<string, PinValue> {
  const curve = curveOf(inputs, "curve");
  const ring = ring2DOfCurve(curve);
  const pts3 = curve.points;
  const zeroCentroid: Vec3 = pts3.length > 0
    ? {
      x: pts3.reduce((s, p) => s + finiteOr(p.x, 0), 0) / pts3.length,
      y: pts3.reduce((s, p) => s + finiteOr(p.y, 0), 0) / pts3.length,
      z: pts3.reduce((s, p) => s + finiteOr(p.z, 0), 0) / pts3.length,
    }
    : { x: 0, y: 0, z: 0 };
  if (ring.length < 3) {
    let perimeter = 0;
    const pts = curvePts(curve);
    for (let i = 0; i + 1 < pts.length; i += 1) perimeter += lengthPt(subPt(pts[i + 1] as Pt, pts[i] as Pt));
    return {
      area: fv(0),
      perimeter: fv(perimeter),
      centroid: { kind: "Vec3", value: zeroCentroid },
      ixx: fv(0),
      iyy: fv(0),
      section_modulus_x: fv(0),
      section_modulus_y: fv(0),
    };
  }
  let crossSum = 0;
  let cxSum = 0;
  let cySum = 0;
  let ixxOriginCrossSum = 0;
  let iyyOriginCrossSum = 0;
  let perimeter = 0;
  for (let i = 0; i < ring.length; i += 1) {
    const a = ring[i] as Pt2;
    const b = ring[(i + 1) % ring.length] as Pt2;
    const cross = a[0] * b[1] - b[0] * a[1];
    crossSum += cross;
    cxSum += cross * (a[0] + b[0]);
    cySum += cross * (a[1] + b[1]);
    ixxOriginCrossSum += cross * (a[1] * a[1] + a[1] * b[1] + b[1] * b[1]);
    iyyOriginCrossSum += cross * (a[0] * a[0] + a[0] * b[0] + b[0] * b[0]);
    perimeter += Math.hypot(b[0] - a[0], b[1] - a[1]);
  }
  if (!curve.closed) {
    // Perimeter of an open chain excludes the implicit closing segment.
    const last = ring[ring.length - 1] as Pt2;
    const first = ring[0] as Pt2;
    perimeter -= Math.hypot(first[0] - last[0], first[1] - last[1]);
  }
  const signedArea = crossSum / 2;
  const area = Math.abs(signedArea);
  const centroid: Vec3 = Math.abs(signedArea) > 1e-15
    ? { x: cxSum / (6 * signedArea), y: cySum / (6 * signedArea), z: zeroCentroid.z }
    : zeroCentroid;
  const ixxOrigin = ixxOriginCrossSum / 12;
  const iyyOrigin = iyyOriginCrossSum / 12;
  const ixx = Math.abs(ixxOrigin - signedArea * centroid.y * centroid.y);
  const iyy = Math.abs(iyyOrigin - signedArea * centroid.x * centroid.x);
  let dyMax = 0;
  let dxMax = 0;
  for (const p of ring) {
    dyMax = Math.max(dyMax, Math.abs(p[1] - centroid.y));
    dxMax = Math.max(dxMax, Math.abs(p[0] - centroid.x));
  }
  return {
    area: fv(area),
    perimeter: fv(perimeter),
    centroid: { kind: "Vec3", value: centroid },
    ixx: fv(ixx),
    iyy: fv(iyy),
    section_modulus_x: fv(dyMax > 1e-15 ? ixx / dyMax : 0),
    section_modulus_y: fv(dxMax > 1e-15 ? iyy / dxMax : 0),
  };
}

function convexHull2D(points: Pt2[]): Pt2[] {
  const sorted = [...points].sort((a, b) => a[0] - b[0] || a[1] - b[1]);
  const uniq: Pt2[] = [];
  for (const p of sorted) {
    const last = uniq[uniq.length - 1];
    if (!last || Math.abs(p[0] - last[0]) > 1e-12 || Math.abs(p[1] - last[1]) > 1e-12) uniq.push(p);
  }
  if (uniq.length <= 1) return uniq;
  const cross = (o: Pt2, a: Pt2, b: Pt2): number =>
    (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
  const lower: Pt2[] = [];
  for (const p of uniq) {
    while (lower.length >= 2 && cross(lower[lower.length - 2] as Pt2, lower[lower.length - 1] as Pt2, p) <= 1e-15) lower.pop();
    lower.push(p);
  }
  const upper: Pt2[] = [];
  for (let i = uniq.length - 1; i >= 0; i -= 1) {
    const p = uniq[i] as Pt2;
    while (upper.length >= 2 && cross(upper[upper.length - 2] as Pt2, upper[upper.length - 1] as Pt2, p) <= 1e-15) upper.pop();
    upper.push(p);
  }
  lower.pop();
  upper.pop();
  return [...lower, ...upper];
}

function shadowFootprintOutputs(inputs: Inputs): Record<string, PinValue> {
  const mesh = geomOf(inputs, "geometry");
  const sunDir = vec(inputs, "sun_dir", { x: 0.5, y: -0.5, z: 1 });
  const groundZ = finiteOr(num(inputs, "ground_z", 0), 0);
  if (mesh.positions.length === 0) {
    return { curves: { kind: "CurveList", value: [] }, area: fv(0) };
  }
  const projected: Pt2[] = mesh.positions.map((p) => {
    const pz = p[2] as number;
    if (Math.abs(sunDir.z) > 1e-12) {
      const t = (pz - groundZ) / sunDir.z;
      return [(p[0] as number) - sunDir.x * t, (p[1] as number) - sunDir.y * t] as Pt2;
    }
    return [p[0] as number, p[1] as number] as Pt2;
  });
  const hull = convexHull2D(projected);
  if (hull.length < 3) {
    return { curves: { kind: "CurveList", value: [] }, area: fv(0) };
  }
  const area = Math.abs(signedArea2(hull));
  const curve: CurveData = {
    points: hull.map(([x, y]) => ({ x, y, z: groundZ })),
    closed: true,
    kind: "Polyline",
  };
  return { curves: { kind: "CurveList", value: [curve] }, area: fv(area) };
}

function codeStairRunOutputs(inputs: Inputs): Record<string, PinValue> {
  const width = Math.max(0.01, positiveOr(num(inputs, "width", 1.2), 1.2));
  const rise = Math.max(0.001, positiveOr(num(inputs, "rise", 0.17), 0.17));
  const tread = Math.max(0.001, positiveOr(num(inputs, "tread", 0.29), 0.29));
  const steps = clampInt(int(inputs, "steps", 12), 1, 512);
  const landingDepth = Math.max(0, finiteOr(num(inputs, "landing_depth", 1.5), 1.5));
  const blondel = 2 * rise + tread;
  const compliant = width >= 0.9
    && rise >= 0.1
    && rise <= 0.18
    && tread >= 0.25
    && blondel >= 0.58
    && blondel <= 0.68;
  const boxes: TriMeshData[] = [];
  for (let i = 0; i < steps; i += 1) {
    const h = (i + 1) * rise;
    boxes.push(makeBox(tread, width, h, { x: i * tread + tread / 2, y: 0, z: h / 2 }));
  }
  if (landingDepth > 0) {
    const totalH = steps * rise;
    boxes.push(makeBox(landingDepth, width, totalH, {
      x: steps * tread + landingDepth / 2,
      y: 0,
      z: totalH / 2,
    }));
  }
  const geometry = boxes.length > 0 ? mergeMeshes(boxes, "Code-Checked Stair Run") : emptyMeshData("Code-Checked Stair Run");
  return {
    geometry: { kind: "Geometry", value: geometry },
    blondel: fv(blondel),
    compliant: bv(compliant),
  };
}

/* ===================================================================== */
/* Q-20B: Grasshopper list operators + solar position (212-node parity)  */
/* ===================================================================== */

function floatListOf(inputs: Inputs, id: string): number[] {
  const v = inputs[id];
  if (v?.kind === "FloatList") return v.value.filter((n) => Number.isFinite(n));
  if (v?.kind === "Float" || v?.kind === "Int") return [v.value];
  return [];
}

const vec3ListOut = (values: Vec3[]): PinValue => ({
  kind: "Vec3List",
  value: values.map((p) => ({ x: p.x, y: p.y, z: p.z })),
});
const floatListOut = (values: number[]): PinValue => ({ kind: "FloatList", value: [...values] });

/**
 * Parse a boolean pattern string exactly as Rust `parse_bool_pattern`:
 * comma/semicolon/whitespace separated tokens `1`/`0`, `true`/`false`,
 * `t`/`f`, `yes`/`no`; any other numeric token is true when non-zero and
 * unrecognised tokens are skipped. Empty result defaults to `[true]`.
 */
export function parseBoolPattern(pattern: string | readonly boolean[] | null | undefined): boolean[] {
  if (Array.isArray(pattern)) return pattern.length > 0 ? pattern.map(Boolean) : [true];
  const text = typeof pattern === "string" ? pattern : "";
  const tokens = text
    .split(/[\s,;]+/)
    .map((tok) => tok.replace(/^[\[\](){}"']+|[\[\](){}"']+$/g, ""))
    .filter((tok) => tok.length > 0);
  const out: boolean[] = [];
  for (const token of tokens) {
    const lower = token.toLowerCase();
    if (["1", "true", "t", "yes", "y"].includes(lower)) {
      out.push(true);
    } else if (["0", "false", "f", "no", "n"].includes(lower)) {
      out.push(false);
    } else {
      const asNum = Number(token);
      if (Number.isFinite(asNum)) out.push(asNum !== 0);
      // Unrecognised tokens are skipped, as in Rust.
    }
  }
  return out.length > 0 ? out : [true];
}

/**
 * Parse a weave index pattern exactly as Rust `parse_usize_pattern`:
 * comma/semicolon/whitespace separated finite numbers (0 -> list_a turn,
 * any non-zero -> list_b turn); invalid tokens skipped, empty -> [0, 1].
 */
export function parseWeavePattern(pattern: string | readonly number[] | null | undefined): number[] {
  if (Array.isArray(pattern)) {
    const arr = pattern.map((n) => (n === 1 ? 1 : 0));
    return arr.length > 0 ? arr : [0, 1];
  }
  const text = typeof pattern === "string" ? pattern : "";
  const tokens = text.split(/[\s,;]+/).filter((tok) => tok.length > 0);
  const out: number[] = [];
  for (const token of tokens) {
    const n = Number(token);
    if (Number.isFinite(n)) out.push(n === 0 ? 0 : 1);
  }
  return out.length > 0 ? out : [0, 1];
}

export function cullByPattern<T>(items: readonly T[], pattern: readonly boolean[]): T[] {
  const pat = pattern.length > 0 ? pattern : [true];
  return items.filter((_, i) => pat[i % pat.length]);
}

export function dispatchByPattern<T>(items: readonly T[], pattern: readonly boolean[]): [T[], T[]] {
  const pat = pattern.length > 0 ? pattern : [true];
  const a: T[] = [];
  const b: T[] = [];
  items.forEach((item, i) => {
    if (pat[i % pat.length]) a.push(item);
    else b.push(item);
  });
  return [a, b];
}

/**
 * Shift by `offset` positions: the result window starts `offset` items
 * along the list (positive rotates left, negative rotates right). With
 * `wrap` the list rotates cyclically; otherwise shifted-out items drop.
 */
export function shiftList<T>(items: readonly T[], offset: number, wrap: boolean): T[] {
  const n = items.length;
  if (n === 0) return [];
  const off = Math.trunc(Number.isFinite(offset) ? offset : 0);
  if (wrap) {
    const k = ((off % n) + n) % n;
    return items.map((_, i) => items[(i + k) % n] as T);
  }
  if (off > 0) return items.slice(Math.min(off, n));
  if (off < 0) return items.slice(0, Math.max(0, n + off));
  return [...items];
}

export function weaveLists<T>(
  a: readonly T[],
  b: readonly T[],
  pattern: readonly number[],
): T[] {
  const pat = pattern.length > 0 ? pattern.map((n) => (n === 1 ? 1 : 0)) : [0, 1];
  const out: T[] = [];
  let ia = 0;
  let ib = 0;
  let turn = 0;
  // Mirrors Rust `weave_lists`: when one list is exhausted its slots take
  // the other list's next item, so every item appears exactly once. Each
  // turn consumes one item while either list has items, so this ends.
  while (ia < a.length || ib < b.length) {
    const which = pat[turn % pat.length] as number;
    turn += 1;
    if (which === 0) {
      if (ia < a.length) out.push(a[ia++] as T);
      else out.push(b[ib++] as T);
    } else if (ib < b.length) {
      out.push(b[ib++] as T);
    } else {
      out.push(a[ia++] as T);
    }
  }
  return out;
}

/** xorshift64* stream of uniform values in [-0.5, 0.5), seeded deterministically. */
function jitterRandoms(count: number, seed: number): number[] {
  const MASK64 = (1n << 64n) - 1n;
  let state = BigInt(Math.trunc(Number.isFinite(seed) ? seed : 0)) & MASK64;
  if (state === 0n) state = 0x9e3779b97f4a7c15n;
  const out: number[] = [];
  for (let i = 0; i < count; i += 1) {
    state ^= (state >> 12n) & MASK64;
    state ^= (state << 25n) & MASK64;
    state ^= state >> 27n;
    state &= MASK64;
    const scrambled = (state * 0x2545f4914f6cdd1dn) & MASK64;
    const unit = Number(scrambled >> 11n) / 9007199254740992; // 2^53
    out.push(unit - 0.5);
  }
  return out;
}

/**
 * Deterministic weighted-index permutation: sort indices by
 * `i + strength * N * rand_i` (ties keep the original order). Strength 0
 * is the identity permutation.
 */
export function jitterIndices(count: number, strength: number, seed: number): number[] {
  const n = Math.max(0, Math.trunc(count));
  if (n === 0) return [];
  const s = Number.isFinite(strength) ? strength : 0;
  const rand = jitterRandoms(n, seed);
  return Array.from({ length: n }, (_, i) => i).sort((x, y) => {
    const kx = x + s * n * (rand[x] as number);
    const ky = y + s * n * (rand[y] as number);
    return kx - ky || x - y;
  });
}

export function jitterList<T>(items: readonly T[], strength: number, seed: number): T[] {
  return jitterIndices(items.length, strength, seed).map((i) => items[i] as T);
}

export function subList<T>(
  items: readonly T[],
  start: number,
  end: number,
  reverse: boolean,
): T[] {
  const n = items.length;
  const s = Math.min(n, Math.max(0, Math.trunc(Number.isFinite(start) ? start : 0)));
  const e = Math.min(n, Math.max(0, Math.trunc(Number.isFinite(end) ? end : 0)));
  if (e <= s) return [];
  const slice = items.slice(s, e);
  return reverse ? slice.reverse() : slice;
}

function cullPatternOutputs(inputs: Inputs): Record<string, PinValue> {
  const points = vec3ListOf(inputs, "points");
  const values = floatListOf(inputs, "values");
  const pattern = parseBoolPattern(str(inputs, "pattern", "1,0"));
  const keptPoints = cullByPattern(points, pattern);
  // Values stay paired with their point by index (Rust `list.cull_pattern`):
  // iterate the points' indices, keep values that exist at kept indices.
  const keptValues =
    values.length === 0
      ? []
      : points
          .map((_, i) => i)
          .filter((i) => pattern[i % pattern.length] as boolean)
          .filter((i) => i < values.length)
          .map((i) => values[i] as number);
  return {
    points: vec3ListOut(keptPoints),
    values: floatListOut(keptValues),
    count: iv(keptPoints.length),
  };
}

function dispatchOutputs(inputs: Inputs): Record<string, PinValue> {
  const points = vec3ListOf(inputs, "points");
  const pattern = parseBoolPattern(str(inputs, "pattern", "1,0"));
  const [listA, listB] = dispatchByPattern(points, pattern);
  return { list_a: vec3ListOut(listA), list_b: vec3ListOut(listB) };
}

function shiftOutputs(inputs: Inputs): Record<string, PinValue> {
  const points = vec3ListOf(inputs, "points");
  const offset = int(inputs, "offset", 1);
  const wrap = bool(inputs, "wrap", true);
  return { points: vec3ListOut(shiftList(points, offset, wrap)) };
}

function weaveOutputs(inputs: Inputs): Record<string, PinValue> {
  const listA = vec3ListOf(inputs, "list_a");
  const listB = vec3ListOf(inputs, "list_b");
  const pattern = parseWeavePattern(str(inputs, "pattern", "0,1"));
  return { points: vec3ListOut(weaveLists(listA, listB, pattern)) };
}

function jitterOutputs(inputs: Inputs): Record<string, PinValue> {
  const points = vec3ListOf(inputs, "points");
  const values = floatListOf(inputs, "values");
  const strength = finiteOr(num(inputs, "strength", 0.5), 0.5);
  const seed = int(inputs, "seed", 42);
  const primary = points.length > 0 ? points : values;
  const order = jitterIndices(primary.length, strength, seed);
  const isPointsPrimary = points.length > 0;
  const outPoints = isPointsPrimary ? order.map((i) => points[i] as Vec3) : [];
  const sourceValues = isPointsPrimary ? values : values;
  const outValues = order
    .filter((i) => i < sourceValues.length)
    .map((i) => sourceValues[i] as number);
  return { points: vec3ListOut(outPoints), values: floatListOut(outValues) };
}

function subListOutputs(inputs: Inputs): Record<string, PinValue> {
  const points = vec3ListOf(inputs, "points");
  const sliced = subList(
    points,
    int(inputs, "start", 0),
    int(inputs, "end", 4),
    bool(inputs, "reverse", false),
  );
  return { points: vec3ListOut(sliced), count: iv(sliced.length) };
}

function sunPositionOutputs(inputs: Inputs): Record<string, PinValue> {
  const pos = computeSolarPosition(
    num(inputs, "latitude", 39.9),
    int(inputs, "month", 6),
    int(inputs, "day", 21),
    num(inputs, "hour", 12.0),
    num(inputs, "north_angle", 0.0),
  );
  return {
    sun_dir: { kind: "Vec3", value: { ...pos.sunDir } },
    azimuth: fv(pos.azimuthDeg),
    altitude: fv(pos.altitudeDeg),
    daylight_hours: fv(pos.daylightHours),
  };
}

/* ===================================================================== */
/* Q-21B: TPMS minimal surface / tensile membrane / space frame / louvre  */
/* facade / 2D streamlines / medial axis / viewshed isovist / daylight    */
/* ===================================================================== */

function tpmsFieldValue(kind: string, gx: number, gy: number, gz: number): number {
  const k = kind.trim().toLowerCase().replace(/[\s-]+/g, "_");
  if (k === "schwarzp" || k === "schwarz_p" || k === "schwarzprimitive" || k === "primitive" || k === "p") {
    return Math.cos(gx) + Math.cos(gy) + Math.cos(gz);
  }
  if (k === "schwarzd" || k === "schwarz_d" || k === "diamond" || k === "d") {
    return (
      Math.sin(gx) * Math.sin(gy) * Math.sin(gz)
      + Math.sin(gx) * Math.cos(gy) * Math.cos(gz)
      + Math.cos(gx) * Math.sin(gy) * Math.cos(gz)
      + Math.cos(gx) * Math.cos(gy) * Math.sin(gz)
    );
  }
  // Gyroid (and unknown-kind fallback).
  return Math.sin(gx) * Math.cos(gy) + Math.sin(gy) * Math.cos(gz) + Math.sin(gz) * Math.cos(gx);
}

function minimalSurfaceMesh(inputs: Inputs): TriMeshData {
  const kind = str(inputs, "kind", "gyroid");
  const size = Math.max(0.01, positiveOr(num(inputs, "size", 8), 8));
  const periods = finiteOr(num(inputs, "periods", 1.5), 1.5);
  const res = clampInt(int(inputs, "resolution", 10), 6, 24);
  const iso = finiteOr(num(inputs, "iso_level", 0), 0);
  const half = size / 2;
  const stepLen = size / res;
  const kPhase = (2 * Math.PI * periods) / size;
  const fieldAt = (p: Pt): number =>
    tpmsFieldValue(kind, kPhase * (p[0] as number), kPhase * (p[1] as number), kPhase * (p[2] as number));
  const n = res + 1;
  const values: number[] = new Array<number>(n * n * n).fill(0);
  const idxOf = (i: number, j: number, kk: number): number => (kk * n + j) * n + i;
  const ptAt = (i: number, j: number, kk: number): Pt =>
    [-half + i * stepLen, -half + j * stepLen, -half + kk * stepLen] as Pt;
  for (let kk = 0; kk < n; kk += 1) {
    for (let j = 0; j < n; j += 1) {
      for (let i = 0; i < n; i += 1) {
        values[idxOf(i, j, kk)] = fieldAt(ptAt(i, j, kk));
      }
    }
  }
  const mesh = emptyMeshData("TPMS Minimal Surface");
  const eps = Math.max(stepLen * 0.01, 1e-6);
  const addIsoTri = (a: Pt, b: Pt, c: Pt): void => {
    const cen = scalePt(addPt(addPt(a, b), c), 1 / 3);
    const grad: Pt = [
      fieldAt(addPt(cen, [eps, 0, 0])) - fieldAt(subPt(cen, [eps, 0, 0])),
      fieldAt(addPt(cen, [0, eps, 0])) - fieldAt(subPt(cen, [0, eps, 0])),
      fieldAt(addPt(cen, [0, 0, eps])) - fieldAt(subPt(cen, [0, 0, eps])),
    ];
    const normal = crossPt(subPt(b, a), subPt(c, a));
    if (dotPt(normal, grad) < 0) addTri(mesh, a, c, b);
    else addTri(mesh, a, b, c);
  };
  const polygonizeTet = (corners: Pt[], vals: number[]): void => {
    const inside: number[] = [];
    const outside: number[] = [];
    vals.forEach((v, i) => ((v <= iso ? inside : outside).push(i)));
    if (inside.length === 0 || inside.length === 4) return;
    const crossCache = new Map<string, Pt>();
    const crossPtEdge = (i0: number, i1: number): Pt => {
      const key = i0 < i1 ? `${i0}_${i1}` : `${i1}_${i0}`;
      const hit = crossCache.get(key);
      if (hit) return copyPt(hit);
      const v0 = vals[i0] as number;
      const v1 = vals[i1] as number;
      const t = Math.abs(v1 - v0) > 1e-15 ? Math.min(1, Math.max(0, (iso - v0) / (v1 - v0))) : 0.5;
      const p = addPt(corners[i0] as Pt, scalePt(subPt(corners[i1] as Pt, corners[i0] as Pt), t));
      crossCache.set(key, copyPt(p));
      return p;
    };
    if (inside.length === 1 || inside.length === 3) {
      const lone = (inside.length === 1 ? inside[0] : outside[0]) as number;
      const others = (inside.length === 1 ? outside : inside).slice().sort((a, b) => a - b);
      addIsoTri(
        crossPtEdge(lone, others[0] as number),
        crossPtEdge(lone, others[1] as number),
        crossPtEdge(lone, others[2] as number),
      );
      return;
    }
    const [i0, i1] = inside as [number, number];
    const [o0, o1] = outside as [number, number];
    const p00 = crossPtEdge(i0, o0);
    const p01 = crossPtEdge(i0, o1);
    const p11 = crossPtEdge(i1, o1);
    const p10 = crossPtEdge(i1, o0);
    addIsoTri(p00, p01, p11);
    addIsoTri(p00, p11, p10);
  };
  for (let kk = 0; kk < res; kk += 1) {
    for (let j = 0; j < res; j += 1) {
      for (let i = 0; i < res; i += 1) {
        const c000 = ptAt(i, j, kk);
        const c100 = ptAt(i + 1, j, kk);
        const c010 = ptAt(i, j + 1, kk);
        const c001 = ptAt(i, j, kk + 1);
        const c110 = ptAt(i + 1, j + 1, kk);
        const c101 = ptAt(i + 1, j, kk + 1);
        const c011 = ptAt(i, j + 1, kk + 1);
        const c111 = ptAt(i + 1, j + 1, kk + 1);
        const v000 = values[idxOf(i, j, kk)] as number;
        const v100 = values[idxOf(i + 1, j, kk)] as number;
        const v010 = values[idxOf(i, j + 1, kk)] as number;
        const v001 = values[idxOf(i, j, kk + 1)] as number;
        const v110 = values[idxOf(i + 1, j + 1, kk)] as number;
        const v101 = values[idxOf(i + 1, j, kk + 1)] as number;
        const v011 = values[idxOf(i, j + 1, kk + 1)] as number;
        const v111 = values[idxOf(i + 1, j + 1, kk + 1)] as number;
        const tets: Array<[Pt[], number[]]> = [
          [[c000, c100, c110, c111], [v000, v100, v110, v111]],
          [[c000, c110, c010, c111], [v000, v110, v010, v111]],
          [[c000, c010, c011, c111], [v000, v010, v011, v111]],
          [[c000, c011, c001, c111], [v000, v011, v001, v111]],
          [[c000, c001, c101, c111], [v000, v001, v101, v111]],
          [[c000, c101, c100, c111], [v000, v101, v100, v111]],
        ];
        for (const [corners, vals] of tets) polygonizeTet(corners, vals);
      }
    }
  }
  mesh.name = "TPMS Minimal Surface";
  return mesh;
}

function tensileMembraneMesh(inputs: Inputs): TriMeshData {
  const width = Math.max(0.01, positiveOr(num(inputs, "width", 12), 12));
  const depth = Math.max(0.01, positiveOr(num(inputs, "depth", 10), 10));
  const nx = clampInt(int(inputs, "nx", 12), 4, 32);
  const ny = clampInt(int(inputs, "ny", 10), 4, 32);
  const highZ = finiteOr(num(inputs, "high_z", 5), 5);
  const lowZ = finiteOr(num(inputs, "low_z", 1), 1);
  const loadZ = finiteOr(num(inputs, "load_z", -0.08), -0.08);
  const iterations = clampInt(int(inputs, "iterations", 40), 1, 200);
  // Alternating corners: (-,-) and (+,+) high, the other diagonal low.
  const bilinearZ = (u: number, v: number): number =>
    (1 - u) * (1 - v) * highZ + u * (1 - v) * lowZ + u * v * highZ + (1 - u) * v * lowZ;
  let z: number[][] = Array.from({ length: ny }, (_, iy) =>
    Array.from({ length: nx }, (_, ix) => bilinearZ(nx > 1 ? ix / (nx - 1) : 0, ny > 1 ? iy / (ny - 1) : 0)));
  for (let iter = 0; iter < iterations; iter += 1) {
    const next = z.map((row) => [...row]);
    for (let iy = 1; iy + 1 < ny; iy += 1) {
      for (let ix = 1; ix + 1 < nx; ix += 1) {
        const cur = (z[iy] as number[])[ix] as number;
        const avg = (
          (z[iy - 1] as number[])[ix] + (z[iy + 1] as number[])[ix]
          + (z[iy] as number[])[ix - 1] + (z[iy] as number[])[ix + 1]
        ) / 4;
        (next[iy] as number[])[ix] = cur + 0.45 * (avg - cur) + loadZ * 0.05;
      }
    }
    z = next;
  }
  const mesh = emptyMeshData("Tensile Membrane");
  const rows: Pt[][] = Array.from({ length: ny }, (_, iy) =>
    Array.from({ length: nx }, (_, ix) =>
      [-width / 2 + (ix / Math.max(1, nx - 1)) * width, -depth / 2 + (iy / Math.max(1, ny - 1)) * depth, (z[iy] as number[])[ix] as number] as Pt));
  for (let iy = 0; iy + 1 < ny; iy += 1) {
    for (let ix = 0; ix + 1 < nx; ix += 1) {
      addQuad(
        mesh,
        (rows[iy] as Pt[])[ix] as Pt,
        (rows[iy] as Pt[])[ix + 1] as Pt,
        (rows[iy + 1] as Pt[])[ix + 1] as Pt,
        (rows[iy + 1] as Pt[])[ix] as Pt,
      );
    }
  }
  return mesh;
}

function spaceFrameMesh(inputs: Inputs): TriMeshData {
  const width = Math.max(0.01, positiveOr(num(inputs, "width", 16), 16));
  const depth = Math.max(0.01, positiveOr(num(inputs, "depth", 12), 12));
  const depthZ = Math.max(0.01, positiveOr(num(inputs, "depth_z", 1.8), 1.8));
  const nx = clampInt(int(inputs, "nx", 6), 1, 32);
  const ny = clampInt(int(inputs, "ny", 4), 1, 32);
  const radius = Math.max(0.005, positiveOr(num(inputs, "member_radius", 0.1), 0.1));
  const topZ = depthZ / 2;
  const botZ = -depthZ / 2;
  const topAt = (ix: number, iy: number): Pt =>
    [-width / 2 + (ix / nx) * width, -depth / 2 + (iy / ny) * depth, topZ] as Pt;
  const botAt = (ix: number, iy: number): Pt =>
    [-width / 2 + ((ix + 0.5) / nx) * width, -depth / 2 + ((iy + 0.5) / ny) * depth, botZ] as Pt;
  const mesh = emptyMeshData("Space Frame Truss");
  for (let iy = 0; iy <= ny; iy += 1) {
    for (let ix = 0; ix < nx; ix += 1) addStrut(mesh, topAt(ix, iy), topAt(ix + 1, iy), radius);
  }
  for (let ix = 0; ix <= nx; ix += 1) {
    for (let iy = 0; iy < ny; iy += 1) addStrut(mesh, topAt(ix, iy), topAt(ix, iy + 1), radius);
  }
  for (let iy = 0; iy < ny; iy += 1) {
    for (let ix = 0; ix + 1 < nx; ix += 1) addStrut(mesh, botAt(ix, iy), botAt(ix + 1, iy), radius);
  }
  for (let ix = 0; ix < nx; ix += 1) {
    for (let iy = 0; iy + 1 < ny; iy += 1) addStrut(mesh, botAt(ix, iy), botAt(ix, iy + 1), radius);
  }
  for (let iy = 0; iy < ny; iy += 1) {
    for (let ix = 0; ix < nx; ix += 1) {
      const b = botAt(ix, iy);
      addStrut(mesh, b, topAt(ix, iy), radius);
      addStrut(mesh, b, topAt(ix + 1, iy), radius);
      addStrut(mesh, b, topAt(ix, iy + 1), radius);
      addStrut(mesh, b, topAt(ix + 1, iy + 1), radius);
    }
  }
  return mesh;
}

function addPlateMesh(
  mesh: TriMeshData, center: Pt, spanDir: Pt, spanLen: number, chordDir: Pt, chordLen: number, thick: number,
): void {
  const span = normalizePt(spanDir, [1, 0, 0]);
  const chord = normalizePt(chordDir, [0, 1, 0]);
  const normal = normalizePt(crossPt(span, chord), [0, 0, 1]);
  const hs = spanLen / 2;
  const hc = chordLen / 2;
  const ht = thick / 2;
  const p = (s: number, c: number, n: number): Pt =>
    addPt(addPt(center, scalePt(span, s * hs)), addPt(scalePt(chord, c * hc), scalePt(normal, n * ht)));
  const faces: Array<[Pt, Pt, Pt, Pt]> = [
    [p(1, 1, 1), p(-1, 1, 1), p(-1, -1, 1), p(1, -1, 1)],
    [p(1, -1, -1), p(-1, -1, -1), p(-1, 1, -1), p(1, 1, -1)],
    [p(1, 1, 1), p(1, -1, 1), p(1, -1, -1), p(1, 1, -1)],
    [p(-1, -1, 1), p(-1, 1, 1), p(-1, 1, -1), p(-1, -1, -1)],
    [p(1, 1, 1), p(1, 1, -1), p(-1, 1, -1), p(-1, 1, 1)],
    [p(1, -1, 1), p(-1, -1, 1), p(-1, -1, -1), p(1, -1, -1)],
  ];
  for (const [a, b, c, d] of faces) addQuadOriented(mesh, a, b, c, d, center);
}

function louvreFacadeMesh(inputs: Inputs): TriMeshData {
  const width = Math.max(0.01, positiveOr(num(inputs, "width", 14), 14));
  const height = Math.max(0.01, positiveOr(num(inputs, "height", 6), 6));
  const count = clampInt(int(inputs, "count", 14), 1, 64);
  const bladeDepth = Math.max(0.01, positiveOr(num(inputs, "blade_depth", 0.45), 0.45));
  const sun = normalizePt(toPt(vec(inputs, "sun_dir", { x: 0.5, y: -0.5, z: 1 })), [0, 0, 1]);
  const horizontal = bool(inputs, "horizontal", true);
  const thick = Math.max(0.02, bladeDepth * 0.09);
  const mesh = emptyMeshData("Kinetic Louvre Facade");
  if (horizontal) {
    const tilt = Math.min(Math.PI / 2, Math.max(0, Math.atan2(Math.abs(sun[1] as number), sun[2] as number)));
    const chordDir: Pt = [0, Math.cos(tilt), Math.sin(tilt)];
    for (let i = 0; i < count; i += 1) {
      const z = count === 1 ? height / 2 : ((i + 0.5) / count) * height;
      addPlateMesh(mesh, [0, 0, z] as Pt, [1, 0, 0] as Pt, width, chordDir, bladeDepth, thick);
    }
  } else {
    const tilt = Math.min(Math.PI / 2, Math.max(0, Math.atan2(Math.abs(sun[0] as number), Math.abs(sun[1] as number))));
    const chordDir: Pt = [Math.sin(tilt), Math.cos(tilt), 0];
    for (let i = 0; i < count; i += 1) {
      const x = -width / 2 + ((i + 0.5) / count) * width;
      addPlateMesh(mesh, [x, 0, height / 2] as Pt, [0, 0, 1] as Pt, height, chordDir, bladeDepth, thick);
    }
  }
  return mesh;
}

function streamlineField2D(p: [number, number], attractors: Array<[number, number]>, vortex: number): [number, number] {
  let dx = 0;
  let dy = 0;
  const addAround = (ax: number, ay: number, radial: boolean): void => {
    const ex = ax - p[0];
    const ey = ay - p[1];
    const dist = Math.hypot(ex, ey);
    if (!(dist > 1e-12)) return;
    const wgt = 1 / (1 + dist);
    if (radial) {
      dx += (ex / dist) * wgt;
      dy += (ey / dist) * wgt;
    }
    dx += (-ey / dist) * wgt * vortex;
    dy += (ex / dist) * wgt * vortex;
  };
  if (attractors.length > 0) {
    for (const [ax, ay] of attractors) addAround(ax, ay, true);
  } else if (vortex !== 0) {
    addAround(0, 0, false);
  } else {
    return [1, 0];
  }
  return [dx, dy];
}

function streamlines2DCurves(inputs: Inputs): CurveData[] {
  const attractors = vec3ListOf(inputs, "attractors").map((v): [number, number] => [v.x, v.y]);
  const seedInputs = vec3ListOf(inputs, "seeds");
  const seeds: Vec3[] = seedInputs.length > 0
    ? seedInputs
    : [{ x: -2, y: -2, z: 0 }, { x: 0, y: 2, z: 0 }, { x: 2, y: -1, z: 0 }];
  const stepRaw = num(inputs, "step_size", 0.4);
  const step = stepRaw > 0 && Number.isFinite(stepRaw) ? Math.min(stepRaw, 10) : 0.4;
  const steps = clampInt(int(inputs, "steps", 24), 1, 512);
  const vortex = finiteOr(num(inputs, "vortex", 0.5), 0.5);
  const curves: CurveData[] = [];
  for (const seed of seeds) {
    let px = seed.x;
    let py = seed.y;
    const pts: Pt[] = [[px, py, seed.z] as Pt];
    for (let s = 0; s < steps; s += 1) {
      const [k1x, k1y] = streamlineField2D([px, py], attractors, vortex);
      if (!(Math.hypot(k1x, k1y) > 1e-12)) break;
      const mx = px + (k1x * step) / 2;
      const my = py + (k1y * step) / 2;
      const [k2x, k2y] = streamlineField2D([mx, my], attractors, vortex);
      if (!(Math.hypot(k2x, k2y) > 1e-12)) break;
      px += k2x * step;
      py += k2y * step;
      pts.push([px, py, seed.z] as Pt);
    }
    if (pts.length >= 2) curves.push({ points: pts.map(toVec3), closed: false, kind: "Polyline" });
  }
  return curves;
}

function distToSegment2D(p: Pt2, a: Pt2, b: Pt2): number {
  const abx = b[0] - a[0];
  const aby = b[1] - a[1];
  const len2 = abx * abx + aby * aby;
  const t = len2 > 1e-24 ? Math.min(1, Math.max(0, ((p[0] - a[0]) * abx + (p[1] - a[1]) * aby) / len2)) : 0;
  return Math.hypot(p[0] - (a[0] + t * abx), p[1] - (a[1] + t * aby));
}

function medialAxis2DCurves(inputs: Inputs): CurveData[] {
  const curve = curveOf(inputs, "curve");
  const ring = ring2DOfCurve(curve);
  if (ring.length < 3) return [];
  const xs = ring.map((p) => p[0]);
  const ys = ring.map((p) => p[1]);
  const minX = Math.min(...xs);
  const maxX = Math.max(...xs);
  const minY = Math.min(...ys);
  const maxY = Math.max(...ys);
  const spanX = maxX - minX;
  const spanY = maxY - minY;
  if (!(spanX > 1e-12) || !(spanY > 1e-12)) return [];
  const res = clampInt(int(inputs, "resolution", 14), 8, 32);
  const cell = Math.max(spanX, spanY) / res;
  const divX = Math.max(2, Math.round(spanX / cell));
  const divY = Math.max(2, Math.round(spanY / cell));
  const nx = divX + 1;
  const ny = divY + 1;
  const cellX = spanX / divX;
  const cellY = spanY / divY;
  const gridPt = (ix: number, iy: number): Pt2 =>
    [minX + (ix / divX) * spanX, minY + (iy / divY) * spanY] as Pt2;
  const distGrid: number[][] = [];
  const insideGrid: boolean[][] = [];
  for (let iy = 0; iy < ny; iy += 1) {
    const distRow: number[] = [];
    const insideRow: boolean[] = [];
    for (let ix = 0; ix < nx; ix += 1) {
      const p = gridPt(ix, iy);
      insideRow.push(pointInRing2(p, ring));
      let dMin = Infinity;
      for (let e = 0; e < ring.length; e += 1) {
        dMin = Math.min(dMin, distToSegment2D(p, ring[e] as Pt2, ring[(e + 1) % ring.length] as Pt2));
      }
      distRow.push(dMin);
    }
    distGrid.push(distRow);
    insideGrid.push(insideRow);
  }
  // Maximal-disk criterion: a grid point is on the medial axis when its
  // inscribed circle is not contained in any other interior point's
  // inscribed circle (dist(q) < dist(p) + |p - q| for every other q).
  // This recovers diagonal branches of a square, which a strict
  // 8-neighbour local-maximum test (centre point only) would miss.
  const insidePts: Array<{ ix: number; iy: number; p: Pt2; d: number }> = [];
  for (let iy = 0; iy < ny; iy += 1) {
    for (let ix = 0; ix < nx; ix += 1) {
      if ((insideGrid[iy] as boolean[])[ix]) {
        insidePts.push({ ix, iy, p: gridPt(ix, iy), d: (distGrid[iy] as number[])[ix] as number });
      }
    }
  }
  const isRidge = (ix: number, iy: number): boolean => {
    if (!((insideGrid[iy] as boolean[])[ix])) return false;
    const d = (distGrid[iy] as number[])[ix] as number;
    if (!(d > Math.max(cellX, cellY) * 0.5)) return false;
    const p = gridPt(ix, iy);
    for (const q of insidePts) {
      if (q.ix === ix && q.iy === iy) continue;
      const reach = d + Math.hypot(p[0] - q.p[0], p[1] - q.p[1]);
      if (q.d >= reach - 1e-9) return false;
    }
    return true;
  };
  const ridge: boolean[][] = Array.from({ length: ny }, (_, iy) =>
    Array.from({ length: nx }, (_, ix) => isRidge(ix, iy)));
  const segs: Array<[Pt, Pt]> = [];
  const dirs: Array<[number, number]> = [[1, 0], [0, 1], [1, 1], [1, -1]];
  for (let iy = 0; iy < ny; iy += 1) {
    for (let ix = 0; ix < nx; ix += 1) {
      if (!((ridge[iy] as boolean[])[ix])) continue;
      const p = gridPt(ix, iy);
      for (const [dx, dy] of dirs) {
        const jx = ix + dx;
        const jy = iy + dy;
        if (jx < 0 || jy < 0 || jx >= nx || jy >= ny) continue;
        if ((ridge[jy] as boolean[])[jx]) {
          const q = gridPt(jx, jy);
          segs.push([[p[0], p[1], 0] as Pt, [q[0], q[1], 0] as Pt]);
        }
      }
    }
  }
  const tol = Math.max(cellX, cellY) * 0.75;
  const z = curve.points[0] ? finiteOr(curve.points[0].z, 0) : 0;
  const curves: CurveData[] = [];
  for (const chain of chainAllSegments(segs, tol)) {
    let pts: Pt[] = chain.map((p) => [p[0] as number, p[1] as number, z] as Pt);
    let closed = false;
    if (pts.length > 2 && lengthPt(subPt(pts[0] as Pt, pts[pts.length - 1] as Pt)) <= tol) {
      closed = true;
      pts = pts.slice(0, -1);
    }
    if (pts.length >= 2) curves.push({ points: pts.map(toVec3), closed, kind: "Polyline" });
  }
  return curves;
}

function viewshedIsovistOutputs(inputs: Inputs): Record<string, PinValue> {
  const observer = vec(inputs, "observer", { x: 0, y: 0, z: 0 });
  const maxRadius = Math.max(0.01, positiveOr(num(inputs, "max_radius", 15), 15));
  const rays = clampInt(int(inputs, "rays", 72), 16, 360);
  const segments: Array<[Pt2, Pt2]> = [];
  for (const obstacle of curvesOf(inputs, "obstacles")) {
    const pts: Pt2[] = obstacle.points.map((p) => [finiteOr(p.x, 0), finiteOr(p.y, 0)] as Pt2);
    const edgeCount = obstacle.closed && pts.length > 2 ? pts.length : Math.max(0, pts.length - 1);
    for (let i = 0; i < edgeCount; i += 1) {
      segments.push([pts[i] as Pt2, pts[(i + 1) % pts.length] as Pt2]);
    }
  }
  const origin: Pt2 = [observer.x, observer.y];
  const polygon: Pt2[] = [];
  for (let i = 0; i < rays; i += 1) {
    const angle = (i / rays) * Math.PI * 2;
    const dir: Pt2 = [Math.cos(angle), Math.sin(angle)];
    let best = maxRadius;
    for (const [a, b] of segments) {
      const ex = b[0] - a[0];
      const ey = b[1] - a[1];
      const denom = dir[0] * ey - dir[1] * ex;
      if (Math.abs(denom) < 1e-15) continue;
      const aox = a[0] - origin[0];
      const aoy = a[1] - origin[1];
      const t = (aox * ey - aoy * ex) / denom;
      const u = (aox * dir[1] - aoy * dir[0]) / denom;
      if (t > 1e-9 && u >= -1e-9 && u <= 1 + 1e-9 && t < best) best = t;
    }
    polygon.push([origin[0] + dir[0] * best, origin[1] + dir[1] * best] as Pt2);
  }
  const area = Math.abs(signedArea2(polygon));
  const pts3: Pt[] = polygon.map((p) => [p[0], p[1], observer.z] as Pt);
  const perimeter = polylineLength(pts3, true);
  const compactness = perimeter > 0 ? (4 * Math.PI * area) / (perimeter * perimeter) : 0;
  return {
    curve: {
      kind: "Curve",
      value: { points: pts3.map(toVec3), closed: true, kind: "Polyline" as CurveData["kind"] },
    },
    area: fv(area),
    perimeter: fv(perimeter),
    compactness: fv(compactness),
  };
}

function daylightFactorOutputs(inputs: Inputs): Record<string, PinValue> {
  const points = vec3ListOf(inputs, "points").map(toPt);
  let context = geomOf(inputs, "context");
  if (context.positions.length === 0) context = geomOf(inputs, "geometry");
  const skyRays = clampInt(int(inputs, "sky_rays", 32), 8, 128);
  if (points.length === 0) {
    return { values: { kind: "FloatList", value: [] }, average: fv(0) };
  }
  const golden = Math.PI * (3 - Math.sqrt(5));
  const dirs: Pt[] = [];
  for (let i = 0; i < skyRays; i += 1) {
    const z = (i + 0.5) / skyRays;
    const r = Math.sqrt(Math.max(0, 1 - z * z));
    const th = golden * i;
    dirs.push([r * Math.cos(th), r * Math.sin(th), z] as Pt);
  }
  const values = points.map((p) => {
    if (context.positions.length === 0) return 1;
    let blocked = 0;
    for (const dir of dirs) {
      if (rayHitOnMesh(context, p, dir)) blocked += 1;
    }
    return 1 - blocked / dirs.length;
  });
  const average = values.reduce((sum, v) => sum + v, 0) / values.length;
  return { values: { kind: "FloatList", value: values }, average: fv(average) };
}

/* ===================================================================== */
/* Q-24B: MIT UNA & UCL Space Syntax plugin evaluators (230-node parity)  */
/* ===================================================================== */

function meanList(values: readonly number[]): number {
  return values.length === 0 ? 0 : values.reduce((s, v) => s + finiteOr(v, 0), 0) / values.length;
}

function argMaxList(values: readonly number[]): number {
  let best = 0;
  let bestValue = Number.NEGATIVE_INFINITY;
  values.forEach((v, i) => {
    if (v > bestValue) { bestValue = v; best = i; }
  });
  return best;
}

/** UNA network from `points` (k-nearest wired) or an nx x ny spacing grid fallback. */
function unaNetworkFromInputs(inputs: Inputs): UnaNetworkData {
  const pts = vec3ListOf(inputs, "points");
  if (pts.length >= 2) {
    const nodes = pts.map((p) => ({ x: p.x, y: p.y, z: p.z }));
    const edges: Array<[number, number]> = [];
    const seenEdges = new Set<string>();
    for (let i = 0; i < pts.length; i++) {
      const ranked = pts
        .map((p, j) => ({ j, d: Math.hypot(p.x - (pts[i] as Vec3).x, p.y - (pts[i] as Vec3).y) }))
        .filter((e) => e.j !== i)
        .sort((a, b) => a.d - b.d)
        .slice(0, 4);
      for (const { j } of ranked) {
        const key = i < j ? `${i}:${j}` : `${j}:${i}`;
        if (!seenEdges.has(key)) { seenEdges.add(key); edges.push([i, j]); }
      }
    }
    return createUnaNetwork(nodes, edges);
  }
  const nx = clampInt(int(inputs, "nx", 9), 2, 48);
  const ny = clampInt(int(inputs, "ny", 8), 2, 48);
  const spacing = positiveOr(num(inputs, "spacing", 30), 30);
  return unaGridNetwork(nx, ny, { spacingX: spacing, spacingY: spacing });
}

function unaReachGravityOutputs(inputs: Inputs): Record<string, PinValue> {
  const network = unaNetworkFromInputs(inputs);
  const radius = num(inputs, "radius", 600);
  const beta = num(inputs, "beta", 2);
  const reach = unaReachAll(network, radius);
  const gravity = unaGravityAll(network, radius, beta);
  return {
    reach: { kind: "FloatList", value: reach },
    gravity: { kind: "FloatList", value: gravity },
    mean_reach: fv(meanList(reach)),
    mean_gravity: fv(meanList(gravity)),
    max_gravity: fv(gravity.length ? Math.max(...gravity) : 0),
    max_gravity_index: iv(argMaxList(gravity)),
  };
}

function unaBetweennessOutputs(inputs: Inputs): Record<string, PinValue> {
  const network = unaNetworkFromInputs(inputs);
  const radius = num(inputs, "radius", 0);
  const values = radius > 0 ? unaBetweennessWithinRadius(network, radius) : unaBetweenness(network);
  return {
    values: { kind: "FloatList", value: values },
    max: fv(values.length ? Math.max(...values) : 0),
    mean: fv(meanList(values)),
    max_index: iv(argMaxList(values)),
  };
}

function unaClosenessStraightnessOutputs(inputs: Inputs): Record<string, PinValue> {
  const network = unaNetworkFromInputs(inputs);
  const radius = num(inputs, "radius", 600);
  const closeness: number[] = [];
  const straightness: number[] = [];
  for (let i = 0; i < network.nodes.length; i++) {
    const pair = unaClosenessAndStraightness(network, i, radius);
    closeness.push(pair.closeness);
    straightness.push(pair.straightness);
  }
  return {
    closeness: { kind: "FloatList", value: closeness },
    straightness: { kind: "FloatList", value: straightness },
    mean_closeness: fv(meanList(closeness)),
    mean_straightness: fv(meanList(straightness)),
  };
}

function unaHuffOutputs(inputs: Inputs): Record<string, PinValue> {
  const network = unaNetworkFromInputs(inputs);
  const origin = vec(inputs, "origin", { x: 0, y: 0, z: 0 });
  let originId = 0;
  let bestDist = Number.POSITIVE_INFINITY;
  network.nodes.forEach((node, i) => {
    const d = Math.hypot(node.x - origin.x, node.y - origin.y);
    if (d < bestDist) { bestDist = d; originId = i; }
  });
  const facilityIds = network.nodes.map((_, i) => i).filter((i) => i !== originId);
  const beta = num(inputs, "beta", 2);
  const probabilities = unaHuffPatronage(network, originId, facilityIds, beta);
  const population = positiveOr(num(inputs, "origin_population", 1000), 1000);
  return {
    probabilities: { kind: "FloatList", value: probabilities },
    expected_visits: { kind: "FloatList", value: probabilities.map((p) => p * population) },
    best_facility: iv(argMaxList(probabilities)),
  };
}

function commercialClusterOutputs(inputs: Inputs): Record<string, PinValue> {
  const result = generateCommercialCluster({
    width: num(inputs, "width", 240),
    depth: num(inputs, "depth", 200),
    nx: int(inputs, "nx", 9),
    ny: int(inputs, "ny", 8),
    anchorCount: int(inputs, "anchor_count", 4),
    targetFar: num(inputs, "target_far", 2.5),
    beta: num(inputs, "beta", 1),
  });
  return {
    geometry: { kind: "Geometry", value: result.mesh },
    heatmap: { kind: "Geometry", value: result.heatmapMesh },
    achieved_far: fv(result.achievedFar),
    anchor_count: iv(result.anchorCount),
    building_count: iv(result.buildings.length),
    total_floor_area: fv(result.totalFloorArea),
  };
}

function vgaReportFromInputs(inputs: Inputs): VgaReport {
  const center = vec(inputs, "bounds_center", { x: 0, y: 0, z: 0 });
  const width = positiveOr(num(inputs, "width", 40), 40);
  const depth = positiveOr(num(inputs, "depth", 30), 30);
  return computeVgaAnalysisFromCurves(curvesOf(inputs, "walls"), {
    minX: center.x - width / 2,
    minY: center.y - depth / 2,
    maxX: center.x + width / 2,
    maxY: center.y + depth / 2,
    cols: clampInt(int(inputs, "cols", 24), 1, 256),
    rows: clampInt(int(inputs, "rows", 18), 1, 256),
  });
}

function vgaAnalysisOutputs(inputs: Inputs): Record<string, PinValue> {
  const report = vgaReportFromInputs(inputs);
  return {
    mean_connectivity: fv(report.meanConnectivity),
    mean_depth: fv(report.meanDepth),
    mean_integration: fv(report.meanIntegration),
    min_integration: fv(report.minIntegration),
    max_integration: fv(report.maxIntegration),
    intelligibility_r2: fv(report.intelligibilityR2),
    free_cells: iv(report.freeCellCount),
    integration: { kind: "FloatList", value: report.cells.map((c) => c.integration) },
  };
}

function axialAnalysisOutputs(inputs: Inputs): Record<string, PinValue> {
  const report = computeAxialAnalysis(curvesOf(inputs, "lines") as unknown as AxialLineInput[]);
  return {
    integration: { kind: "FloatList", value: report.lines.map((l) => l.integration) },
    connectivity: { kind: "FloatList", value: report.lines.map((l) => l.connectivity) },
    mean_depth: { kind: "FloatList", value: report.lines.map((l) => l.meanDepth) },
    mean_integration: fv(report.meanIntegration),
    intelligibility_r2: fv(report.intelligibilityR2),
    line_count: iv(report.lineCount),
  };
}

function syntaxAgentsOutputs(inputs: Inputs): Record<string, PinValue> {
  const report = vgaReportFromInputs(inputs);
  const result = simulateSpaceSyntaxAgents(
    report,
    int(inputs, "agent_count", 24),
    int(inputs, "steps", 40),
    int(inputs, "seed", 42),
  );
  const curves: CurveData[] = result.walks
    .filter((w) => w.positions.length >= 2)
    .map((walk) => {
      const curve = emptyCurveData();
      curve.name = `Agent ${walk.agentId}`;
      curve.layer = "SyntaxAgents";
      curve.kind = "Polyline";
      curve.closed = false;
      curve.points = walk.positions.map((p) => ({ x: p.x, y: p.y, z: 0.5 }));
      return curve;
    });
  return {
    curves: { kind: "CurveList", value: curves },
    visits: { kind: "FloatList", value: result.visitCounts },
    mean_integration: fv(report.meanIntegration),
    agent_count: iv(result.walks.length),
  };
}

function commercialFloorplanOutputs(inputs: Inputs): Record<string, PinValue> {
  const result = generateCommercialFloorplan({
    width: num(inputs, "width", 120),
    depth: num(inputs, "depth", 80),
    anchorCount: int(inputs, "anchor_count", 4),
    atriumRatio: num(inputs, "atrium_ratio", 0.18),
    shopCount: int(inputs, "shop_count", 24),
  });
  return {
    geometry: { kind: "Geometry", value: result.mesh },
    wall_curves: { kind: "CurveList", value: result.wallCurves },
    vga_mean_integration: fv(result.vgaMeanIntegration),
    intelligibility_r2: fv(result.intelligibilityR2),
    shop_count: iv(result.shopCount),
    atrium_ratio: fv(result.actualAtriumRatio),
  };
}

function heatmapGridMesh(inputs: Inputs): TriMeshData {
  const nx = clampInt(int(inputs, "nx", 9), 2, 48);
  const ny = clampInt(int(inputs, "ny", 8), 2, 48);
  const width = positiveOr(num(inputs, "width", 240), 240);
  const depth = positiveOr(num(inputs, "depth", 200), 200);
  const network = unaGridNetwork(nx, ny, { width, depth });
  const values = floatListOf(inputs, "values");
  const mesh = unaHeatmapMesh(network, values, {
    nx,
    ny,
    height: positiveOr(num(inputs, "height", 6), 6),
    name: "Analysis Heatmap",
  });
  mesh.name = "Analysis Heatmap";
  return mesh;
}

function tregenzaSkyDomeOutputs(inputs: Inputs): Record<string, PinValue> {
  const report = tregenzaSkyDome({
    latitude: num(inputs, "latitude", 39.9),
    albedo: num(inputs, "albedo", 0.2),
    cloudCover: num(inputs, "cloud_cover", 0.25),
  });
  return {
    patch_radiation: { kind: "FloatList", value: report.patches.map((p) => p.annualKwhM2) },
    annual_ghi: fv(report.annualGhiKwhM2),
    direct_fraction: fv(report.directFraction),
  };
}

function solarRadiationGridOutputs(inputs: Inputs): Record<string, PinValue> {
  const report = computeSolarRadiationGrid({
    width: num(inputs, "width", 80),
    depth: num(inputs, "depth", 60),
    cols: int(inputs, "cols", 12),
    rows: int(inputs, "rows", 10),
    latitude: num(inputs, "latitude", 39.9),
    obstacles: geomsOf(inputs, "obstacles"),
  });
  return {
    radiation_kwh: { kind: "FloatList", value: report.cellKwhM2 },
    mean_kwh: fv(report.meanKwhM2),
    max_kwh: fv(report.maxKwhM2),
    shaded_ratio: fv(report.shadedRatio),
    heatmap: { kind: "Geometry", value: report.heatmapMesh },
  };
}

function windCanyonOutputs(inputs: Inputs): Record<string, PinValue> {
  const report = computeWindCanyon({
    width: num(inputs, "width", 80),
    depth: num(inputs, "depth", 60),
    cols: int(inputs, "cols", 12),
    rows: int(inputs, "rows", 10),
    windSpeed: num(inputs, "wind_speed", 4.5),
    windDirDeg: num(inputs, "wind_dir_deg", 315),
    obstacles: geomsOf(inputs, "obstacles"),
  });
  return {
    wind_speeds: { kind: "FloatList", value: report.windSpeedsMs },
    mean_speed: fv(report.meanSpeedMs),
    venturi_peak: fv(report.venturiPeakMs),
    comfort_ratio: fv(report.comfortRatio),
    heatmap: { kind: "Geometry", value: report.heatmapMesh },
  };
}

function utciComfortOutputs(inputs: Inputs): Record<string, PinValue> {
  const report = computeUtciComfort({
    airTempC: num(inputs, "air_temp_c", 28),
    relHumidity: num(inputs, "rel_humidity", 55),
    windSpeeds: floatListOf(inputs, "wind_speeds"),
    radiationKwh: floatListOf(inputs, "radiation_kwh"),
  });
  return {
    utci_values: { kind: "FloatList", value: report.utciValues },
    mean_utci: fv(report.meanUtci),
    comfortable_ratio: fv(report.comfortableRatio),
  };
}

function solarCourtyardOutputs(inputs: Inputs): Record<string, PinValue> {
  const result = generateSolarCourtyard({
    siteW: num(inputs, "site_w", 100),
    siteD: num(inputs, "site_d", 80),
    targetFar: num(inputs, "target_far", 2.6),
    latitude: num(inputs, "latitude", 39.9),
    southStepRatio: num(inputs, "south_step_ratio", 0.45),
  });
  return {
    geometry: { kind: "Geometry", value: result.mesh },
    heatmap: { kind: "Geometry", value: result.heatmapMesh },
    achieved_far: fv(result.achievedFar),
    courtyard_sun_hours: fv(result.courtyardSunHours),
    pv_yield_mwh: fv(result.pvYieldMwh),
  };
}

function windStreamlinesOutputs(inputs: Inputs): Record<string, PinValue> {
  const result = generateWindStreamlines({
    width: num(inputs, "width", 80),
    depth: num(inputs, "depth", 60),
    windDirDeg: num(inputs, "wind_dir_deg", 315),
    windSpeed: num(inputs, "wind_speed", 4.5),
    ribbonCount: int(inputs, "ribbon_count", 9),
    obstacles: geomsOf(inputs, "obstacles"),
  });
  return {
    geometry: { kind: "Geometry", value: result.mesh },
    curves: { kind: "CurveList", value: result.curves },
  };
}

function egressDijkstraOutputs(inputs: Inputs): Record<string, PinValue> {
  const report = computeEgressDijkstra({
    width: num(inputs, "width", 48),
    depth: num(inputs, "depth", 36),
    cols: int(inputs, "cols", 16),
    rows: int(inputs, "rows", 12),
    sprinklered: bool(inputs, "sprinklered", true),
    obstacles: geomsOf(inputs, "obstacles"),
  });
  return {
    distances_m: { kind: "FloatList", value: report.travelDistancesM },
    max_travel_m: fv(report.maxTravelM),
    ibc_compliant: bv(report.ibcCompliant),
    heatmap: { kind: "Geometry", value: report.heatmapMesh },
  };
}

function daylightDepthOutputs(inputs: Inputs): Record<string, PinValue> {
  const report = computeDaylightDepth({
    width: num(inputs, "width", 48),
    depth: num(inputs, "depth", 36),
    cols: int(inputs, "cols", 16),
    rows: int(inputs, "rows", 12),
    floorHeight: num(inputs, "floor_height", 4),
    obstacles: geomsOf(inputs, "obstacles"),
  });
  return {
    depths_m: { kind: "FloatList", value: report.depthsM },
    mean_depth_m: fv(report.meanDepthM),
    daylit_ratio: fv(report.daylitRatio),
    heatmap: { kind: "Geometry", value: report.heatmapMesh },
  };
}

function coreFloorplanOutputs(inputs: Inputs): Record<string, PinValue> {
  const result = generateCoreFloorplan({
    width: num(inputs, "width", 48),
    depth: num(inputs, "depth", 36),
    floors: int(inputs, "floors", 24),
    floorHeight: num(inputs, "floor_height", 4),
    leaseBays: int(inputs, "lease_bays", 8),
  });
  return {
    geometry: { kind: "Geometry", value: result.mesh },
    heatmap: { kind: "Geometry", value: result.heatmapMesh },
    corridors: { kind: "CurveList", value: result.corridorCurves },
    core_efficiency: fv(result.coreEfficiency),
    max_egress_m: fv(result.maxEgressM),
    daylit_ratio: fv(result.daylitRatio),
  };
}

function parkingLayoutOutputs(inputs: Inputs): Record<string, PinValue> {
  const result = generateParkingLayout({
    width: num(inputs, "width", 72),
    depth: num(inputs, "depth", 54),
    stallW: num(inputs, "stall_w", 2.5),
    stallD: num(inputs, "stall_d", 5.2),
    aisleW: num(inputs, "aisle_w", 6),
  });
  return {
    geometry: { kind: "Geometry", value: result.mesh },
    aisles: { kind: "CurveList", value: result.aisleCurves },
    stall_count: iv(result.stallCount),
    area_per_stall: fv(result.areaPerStallM2),
  };
}

function trussFea3dOutputs(inputs: Inputs): Record<string, PinValue> {
  const r = computeTrussFea3d({
    span: num(inputs, "span", 24),
    width: num(inputs, "width", 4),
    depth: num(inputs, "depth", 2.4),
    bays: int(inputs, "bays", 8),
    loadKn: num(inputs, "load_kn", 120),
    materialCode: int(inputs, "material_code", 0),
  });
  return {
    member_forces_kn: { kind: "FloatList", value: r.memberForcesKn },
    max_deflection_mm: fv(r.maxDeflectionMm),
    deflection_ratio: fv(r.deflectionRatio),
    max_utilization: fv(r.maxUtilization),
    total_mass_kg: fv(r.totalMassKg),
    embodied_carbon_kg: fv(r.embodiedCarbonKg),
    heatmap: { kind: "Geometry", value: r.heatmapMesh },
  };
}

function thrustNetworkVaultOutputs(inputs: Inputs): Record<string, PinValue> {
  const r = computeThrustNetworkVault({
    spanX: num(inputs, "span_x", 24),
    spanY: num(inputs, "span_y", 24),
    nx: int(inputs, "nx", 12),
    ny: int(inputs, "ny", 12),
    loadKnM2: num(inputs, "load_kn_m2", 6),
    forceDensity: num(inputs, "force_density", 18),
  });
  return {
    heights_m: { kind: "FloatList", value: r.heightsM },
    crown_height_m: fv(r.crownHeightM),
    horizontal_thrust_kn: fv(r.horizontalThrustKn),
    max_compression_mpa: fv(r.maxCompressionMpa),
    shell_volume_m3: fv(r.shellVolumeM3),
    heatmap: { kind: "Geometry", value: r.heatmapMesh },
  };
}

function embodiedCarbonLcaOutputs(inputs: Inputs): Record<string, PinValue> {
  const r = computeEmbodiedCarbonLca({
    gfaM2: num(inputs, "gfa_m2", 4800),
    floors: int(inputs, "floors", 6),
    spanM: num(inputs, "span_m", 9),
    systemCode: int(inputs, "system_code", 0),
  });
  return {
    carbon_intensity_kg_m2: fv(r.carbonIntensityKgM2),
    total_co2e_tonnes: fv(r.totalCo2eTonnes),
    timber_vs_rc_savings_pct: fv(r.timberVsRcSavingsPct),
    riba_2030_compliant: fv(r.riba2030Compliant ? 1 : 0),
    comparison_kg_m2: { kind: "FloatList", value: r.comparisonKgM2 },
  };
}

function funicularVaultShellOutputs(inputs: Inputs): Record<string, PinValue> {
  const r = generateFunicularVaultShell({
    spanX: num(inputs, "span_x", 28),
    spanY: num(inputs, "span_y", 24),
    nx: int(inputs, "nx", 14),
    ny: int(inputs, "ny", 12),
    loadKnM2: num(inputs, "load_kn_m2", 6.5),
    forceDensity: num(inputs, "force_density", 16),
    oculusRatio: num(inputs, "oculus_ratio", 0.18),
  });
  return {
    geometry: { kind: "Geometry", value: r.mesh },
    heatmap: { kind: "Geometry", value: r.heatmapMesh },
    ribs: { kind: "CurveList", value: r.ribCurves },
    crown_height_m: fv(r.crownHeightM),
    horizontal_thrust_kn: fv(r.horizontalThrustKn),
    embodied_carbon_kg: fv(r.embodiedCarbonKg),
  };
}

function timberGridshellOutputs(inputs: Inputs): Record<string, PinValue> {
  const r = generateTimberGridshell({
    spanX: num(inputs, "span_x", 32),
    spanY: num(inputs, "span_y", 22),
    rise: num(inputs, "rise", 6.5),
    gridU: int(inputs, "grid_u", 10),
    gridV: int(inputs, "grid_v", 8),
    sectionM: num(inputs, "section_m", 0.24),
  });
  return {
    geometry: { kind: "Geometry", value: r.mesh },
    heatmap: { kind: "Geometry", value: r.heatmapMesh },
    lamellas: { kind: "CurveList", value: r.lamellaCurves },
    max_deflection_mm: fv(r.maxDeflectionMm),
    timber_volume_m3: fv(r.timberVolumeM3),
    embodied_carbon_kg: fv(r.embodiedCarbonKg),
  };
}

function topoOptCantileverOutputs(inputs: Inputs): Record<string, PinValue> {
  const r = generateTopoOptCantilever({
    length: num(inputs, "length", 18),
    height: num(inputs, "height", 6),
    thickness: num(inputs, "thickness", 1.2),
    nx: int(inputs, "nx", 18),
    ny: int(inputs, "ny", 6),
    volumeFraction: num(inputs, "volume_fraction", 0.45),
  });
  return {
    geometry: { kind: "Geometry", value: r.mesh },
    heatmap: { kind: "Geometry", value: r.heatmapMesh },
    compliance_ratio: fv(r.complianceRatio),
    achieved_volume_fraction: fv(r.achievedVolumeFraction),
    mass_reduction_pct: fv(r.massReductionPct),
  };
}

function sabineEyringRt60Outputs(inputs: Inputs): Record<string, PinValue> {
  const r = computeSabineEyringRt60({
    volumeM3: num(inputs, "volume_m3", 15000),
    surfaceAreaM2: num(inputs, "surface_area_m2", 4200),
    meanAbsorption: num(inputs, "mean_absorption", 0.22),
    audienceCount: int(inputs, "audience_count", 1200),
    hallTypeCode: int(inputs, "hall_type_code", 0),
  });
  return {
    rt60_sabine_s: fv(r.rt60SabineS),
    rt60_eyring_s: fv(r.rt60EyringS),
    band_rt60_s: { kind: "FloatList", value: r.bandRt60S },
    optimal_deviation_s: fv(r.optimalDeviationS),
    iso3382_compliant: fv(r.iso3382Compliant ? 1 : 0),
  };
}

function auditoriumRaytraceOutputs(inputs: Inputs): Record<string, PinValue> {
  const r = computeAuditoriumRaytrace({
    length: num(inputs, "length", 42),
    width: num(inputs, "width", 26),
    height: num(inputs, "height", 16),
    cols: int(inputs, "cols", 14),
    rows: int(inputs, "rows", 10),
    canopyTiltDeg: num(inputs, "canopy_tilt_deg", 12),
  });
  return {
    clarity_c80_db: { kind: "FloatList", value: r.clarityC80Db },
    mean_c80_db: fv(r.meanC80Db),
    mean_sti: fv(r.meanSti),
    early_energy_ratio: fv(r.earlyEnergyRatio),
    heatmap: { kind: "Geometry", value: r.heatmapMesh },
    rays: { kind: "CurveList", value: r.rayCurves },
  };
}

function concertHallShellOutputs(inputs: Inputs): Record<string, PinValue> {
  const r = generateConcertHallShell({
    length: num(inputs, "length", 44),
    width: num(inputs, "width", 26),
    height: num(inputs, "height", 16),
    rakeDeg: num(inputs, "rake_deg", 10),
    canopyPanels: int(inputs, "canopy_panels", 7),
    canopyTiltDeg: num(inputs, "canopy_tilt_deg", 12),
  });
  return {
    geometry: { kind: "Geometry", value: r.mesh },
    heatmap: { kind: "Geometry", value: r.heatmapMesh },
    rays: { kind: "CurveList", value: r.rayCurves },
    rt60_eyring_s: fv(r.rt60EyringS),
    mean_c80_db: fv(r.meanC80Db),
    mean_sti: fv(r.meanSti),
    seat_count: iv(r.seatCount),
  };
}

function acousticCanopyArrayOutputs(inputs: Inputs): Record<string, PinValue> {
  const r = generateAcousticCanopyArray({
    spanX: num(inputs, "span_x", 22),
    spanY: num(inputs, "span_y", 18),
    mountHeight: num(inputs, "mount_height", 11.5),
    panelRows: int(inputs, "panel_rows", 5),
    panelCols: int(inputs, "panel_cols", 4),
    targetFocusY: num(inputs, "target_focus_y", 26),
  });
  return {
    geometry: { kind: "Geometry", value: r.mesh },
    heatmap: { kind: "Geometry", value: r.heatmapMesh },
    rays: { kind: "CurveList", value: r.rayCurves },
    coverage_uniformity: fv(r.coverageUniformity),
    mean_gain_db: fv(r.meanGainDb),
  };
}

function isochroneWalkshedOutputs(inputs: Inputs): Record<string, PinValue> {
  const r = computeIsochroneWalkshed({
    width: num(inputs, "width", 600),
    depth: num(inputs, "depth", 480),
    cols: int(inputs, "cols", 16),
    rows: int(inputs, "rows", 12),
    walkSpeedMps: num(inputs, "walk_speed_mps", 1.35),
    transitStops: int(inputs, "transit_stops", 2),
  });
  return {
    walk_time_min: { kind: "FloatList", value: r.walkTimeMin },
    pct_within_5min: fv(r.pctWithin5Min),
    pct_within_10min: fv(r.pctWithin10Min),
    pct_within_15min: fv(r.pctWithin15Min),
    mean_walk_min: fv(r.meanWalkMin),
    heatmap: { kind: "Geometry", value: r.heatmapMesh },
    contours: { kind: "CurveList", value: r.contourCurves },
  };
}

function landUseEntropyOutputs(inputs: Inputs): Record<string, PinValue> {
  const r = computeLandUseEntropy({
    residentialGfa: num(inputs, "residential_gfa", 45000),
    commercialGfa: num(inputs, "commercial_gfa", 18000),
    officeGfa: num(inputs, "office_gfa", 24000),
    civicGfa: num(inputs, "civic_gfa", 9000),
    parkAreaM2: num(inputs, "park_area_m2", 16000),
    siteAreaM2: num(inputs, "site_area_m2", 120000),
  });
  return {
    shannon_entropy: fv(r.shannonEntropy),
    jobs_housing_ratio: fv(r.jobsHousingRatio),
    net_far: fv(r.netFar),
    green_per_capita_m2: fv(r.greenPerCapitaM2),
    city15_score: fv(r.city15Score),
  };
}

function todDistrictMasterplanOutputs(inputs: Inputs): Record<string, PinValue> {
  const r = generateTodDistrictMasterplan({
    siteW: num(inputs, "site_w", 360),
    siteD: num(inputs, "site_d", 280),
    targetFar: num(inputs, "target_far", 3.2),
    gridCols: int(inputs, "grid_cols", 6),
    gridRows: int(inputs, "grid_rows", 4),
    parkRatio: num(inputs, "park_ratio", 0.22),
  });
  return {
    geometry: { kind: "Geometry", value: r.mesh },
    heatmap: { kind: "Geometry", value: r.heatmapMesh },
    greenways: { kind: "CurveList", value: r.greenwayCurves },
    achieved_far: fv(r.achievedFar),
    city15_score: fv(r.city15Score),
    pct_within_10min: fv(r.pctWithin10Min),
    total_gfa_m2: fv(r.totalGfaM2),
  };
}

function transitCorridorBlocksOutputs(inputs: Inputs): Record<string, PinValue> {
  const r = generateTransitCorridorBlocks({
    corridorLength: num(inputs, "corridor_length", 320),
    corridorWidth: num(inputs, "corridor_width", 140),
    stationSpacing: num(inputs, "station_spacing", 160),
    maxFloors: int(inputs, "max_floors", 18),
    streetWidth: num(inputs, "street_width", 24),
  });
  return {
    geometry: { kind: "Geometry", value: r.mesh },
    heatmap: { kind: "Geometry", value: r.heatmapMesh },
    corridor_axis: { kind: "CurveList", value: r.corridorCurves },
    mean_walk_min: fv(r.meanWalkMin),
    total_gfa_m2: fv(r.totalGfaM2),
    station_count: iv(r.stationCount),
  };
}

function adaptiveShadingSolarOutputs(inputs: Inputs): Record<string, PinValue> {
  const r = computeAdaptiveShadingSolar({
    facadeW: num(inputs, "facade_w", 48),
    facadeH: num(inputs, "facade_h", 36),
    cols: int(inputs, "cols", 12),
    rows: int(inputs, "rows", 9),
    sunAltDeg: num(inputs, "sun_alt_deg", 42),
    sunAzDeg: num(inputs, "sun_az_deg", 150),
    targetLux: num(inputs, "target_lux", 500),
  });
  return {
    louver_angles_deg: { kind: "FloatList", value: r.louverAnglesDeg },
    unshaded_shgc_kw: fv(r.unshadedShgcKw),
    shaded_shgc_kw: fv(r.shadedShgcKw),
    cooling_savings_pct: fv(r.coolingSavingsPct),
    daylight_autonomy_pct: fv(r.daylightAutonomyPct),
    heatmap: { kind: "Geometry", value: r.heatmapMesh },
  };
}

function roboticTimberToolpathOutputs(inputs: Inputs): Record<string, PinValue> {
  const r = computeRoboticTimberToolpath({
    spanM: num(inputs, "span_m", 18),
    bayCount: int(inputs, "bay_count", 8),
    beamDepth: num(inputs, "beam_depth", 0.32),
    kerfMm: num(inputs, "kerf_mm", 4.5),
    feedRateMmS: num(inputs, "feed_rate_mm_s", 65),
  });
  return {
    joint_count: iv(r.jointCount),
    total_cut_length_m: fv(r.totalCutLengthM),
    cycle_time_min: fv(r.cycleTimeMin),
    waste_ratio_pct: fv(r.wasteRatioPct),
    toolpaths: { kind: "CurveList", value: r.toolpaths },
  };
}

function kineticOrigamiFacadeOutputs(inputs: Inputs): Record<string, PinValue> {
  const r = generateKineticOrigamiFacade({
    facadeW: num(inputs, "facade_w", 42),
    facadeH: num(inputs, "facade_h", 28),
    cols: int(inputs, "cols", 10),
    rows: int(inputs, "rows", 7),
    sunAltDeg: num(inputs, "sun_alt_deg", 38),
    sunAzDeg: num(inputs, "sun_az_deg", 145),
  });
  return {
    geometry: { kind: "Geometry", value: r.mesh },
    heatmap: { kind: "Geometry", value: r.heatmapMesh },
    sun_rays: { kind: "CurveList", value: r.sunRays },
    cooling_savings_pct: fv(r.coolingSavingsPct),
    mean_aperture_ratio: fv(r.meanApertureRatio),
    panel_count: iv(r.panelCount),
  };
}

function roboticTimberPavilionOutputs(inputs: Inputs): Record<string, PinValue> {
  const r = generateRoboticTimberPavilion({
    spanX: num(inputs, "span_x", 22),
    spanY: num(inputs, "span_y", 16),
    rise: num(inputs, "rise", 5.8),
    rings: int(inputs, "rings", 4),
    sectors: int(inputs, "sectors", 12),
  });
  return {
    geometry: { kind: "Geometry", value: r.mesh },
    heatmap: { kind: "Geometry", value: r.heatmapMesh },
    toolpaths: { kind: "CurveList", value: r.toolpaths },
    cassette_count: iv(r.cassetteCount),
    total_cut_length_m: fv(r.totalCutLengthM),
    timber_volume_m3: fv(r.timberVolumeM3),
  };
}

function socialForceCrowdOutputs(inputs: Inputs): Record<string, PinValue> {
  const r = computeSocialForceCrowd({
    hallW: num(inputs, "hall_w", 40),
    hallD: num(inputs, "hall_d", 24),
    agentCount: int(inputs, "agent_count", 60),
    exitWidth: num(inputs, "exit_width", 4),
    steps: int(inputs, "steps", 50),
  });
  return {
    peak_density_p_m2: fv(r.peakDensityPM2),
    mean_speed_mps: fv(r.meanSpeedMps),
    evacuation_time_s: fv(r.evacuationTimeS),
    fruin_los_grade: iv(r.fruinLosGrade),
    heatmap: { kind: "Geometry", value: r.heatmapMesh },
    trajectories: { kind: "CurveList", value: r.trajectories },
  };
}

function fruinLosAuditOutputs(inputs: Inputs): Record<string, PinValue> {
  const r = computeFruinLosAudit({
    occupants: int(inputs, "occupants", 1800),
    corridorWidthM: num(inputs, "corridor_width_m", 6),
    exitCount: int(inputs, "exit_count", 4),
    exitWidthM: num(inputs, "exit_width_m", 2.2),
    concourseAreaM2: num(inputs, "concourse_area_m2", 2400),
  });
  return {
    density_p_m2: fv(r.densityPM2),
    specific_flow_p_m_min: fv(r.specificFlowPMMin),
    clearance_time_min: fv(r.clearanceTimeMin),
    fruin_los_code: iv(r.fruinLosCode),
    nfpa130_compliant: fv(r.nfpa130Compliant),
  };
}

function transitConcourseHubOutputs(inputs: Inputs): Record<string, PinValue> {
  const r = generateTransitConcourseHub({
    length: num(inputs, "length", 64),
    width: num(inputs, "width", 32),
    height: num(inputs, "height", 12),
    gateCount: int(inputs, "gate_count", 6),
    agentCount: int(inputs, "agent_count", 72),
  });
  return {
    geometry: { kind: "Geometry", value: r.mesh },
    heatmap: { kind: "Geometry", value: r.heatmapMesh },
    trajectories: { kind: "CurveList", value: r.trajectories },
    peak_density_p_m2: fv(r.peakDensityPM2),
    evacuation_time_s: fv(r.evacuationTimeS),
    fruin_los_grade: iv(r.fruinLosGrade),
  };
}

function stadiumVomitoryBowlOutputs(inputs: Inputs): Record<string, PinValue> {
  const r = generateStadiumVomitoryBowl({
    outerRadius: num(inputs, "outer_radius", 48),
    innerRadius: num(inputs, "inner_radius", 24),
    tiers: int(inputs, "tiers", 10),
    vomitories: int(inputs, "vomitories", 8),
    occupants: int(inputs, "occupants", 6000),
  });
  return {
    geometry: { kind: "Geometry", value: r.mesh },
    heatmap: { kind: "Geometry", value: r.heatmapMesh },
    flow_paths: { kind: "CurveList", value: r.flowPaths },
    clearance_time_min: fv(r.clearanceTimeMin),
    peak_density_p_m2: fv(r.peakDensityPM2),
    seat_count: iv(r.seatCount),
  };
}

export const V9_NODE_KINDS: ReadonlySet<string> = new Set([
  "solid.boolean_split", "solid.chamfer_edge", "solid.ellipsoid", "solid.fillet_edge",
  "solid.pyramid", "solid.shell", "solid.tcone", "solid.tube",
  "transform.bend", "transform.cage_edit", "transform.shear", "transform.stretch",
  "transform.taper",
  "curve.catenary", "curve.parabola", "curve.hyperbola", "curve.elmo_rebuild",
  "curve.inflate", "curve.stretch", "curve.fillet_corners", "curve.sub_curve",
  "curve.offset_normal", "curve.gcon",
  "solid.dev_loft", "solid.drape", "solid.paraboloid", "solid.truncated_pyramid",
  "solid.ribbon", "solid.tween_surfaces", "solid.variable_offset_srf",
  "solid.extrude_srf",
  "subd.multipipe", "subd.loft", "subd.sweep1", "subd.sweep2", "subd.radiate",
  "subd.quad_remesh",
  "solid.shrink_wrap", "curve.make2d", "curve.section", "curve.contour",
  "transform.maelstrom", "transform.soft_move", "math.clash_detect",
  "math.hydrostatics",
  "curve.project_to_srf", "curve.pull_to_srf", "curve.extract_isocurve",
  "curve.srf_srf_intersect", "solid.unroll_srf", "curve.nurbs_contour",
  "math.brep_mass_props", "solid.brep_split_plane", "math.srf_curvature",
  "curve.voronoi_2d", "solid.delaunay_mesh", "solid.convex_hull_3d", "solid.diagrid_frame",
  "solid.waffle_ribs", "math.attractor_field", "solid.geodesic_dome", "curve.hex_grid",
  "solid.spiral_stair", "solid.voxel_massing", "math.solar_incidence", "curve.mesh_short_path",
  "curve.isolines_2d",
  "curve.boolean_2d", "curve.offset_2d_miter", "math.section_props_2d",
  "curve.shadow_footprint", "solid.code_stair_run",
  "list.cull_pattern", "list.dispatch", "list.shift", "list.weave",
  "list.jitter", "list.sub_list", "math.sun_position",
  "solid.minimal_surface", "solid.tensile_membrane", "solid.space_frame",
  "solid.louvre_facade", "curve.streamlines_2d", "curve.medial_axis_2d",
  "math.viewshed_isovist", "math.daylight_factor",
  "math.una_reach_gravity", "math.una_betweenness", "math.una_closeness_straightness",
  "math.una_huff_patronage", "solid.commercial_cluster", "math.vga_analysis",
  "math.axial_analysis", "curve.syntax_agents", "solid.commercial_floorplan",
  "solid.heatmap_grid",
  "math.tregenza_sky_dome", "math.solar_radiation_grid", "math.wind_canyon",
  "math.utci_comfort", "solid.solar_courtyard", "solid.wind_streamlines",
  "math.egress_dijkstra", "math.daylight_depth_check", "solid.core_floorplan",
  "solid.parking_layout",
  "math.truss_fea_3d",
  "math.thrust_network_vault",
  "math.embodied_carbon_lca",
  "solid.funicular_vault_shell",
  "solid.timber_gridshell",
  "solid.topo_opt_cantilever",
  "math.sabine_eyring_rt60", "math.auditorium_raytrace",
  "solid.concert_hall_shell", "solid.acoustic_canopy_array",
  "math.isochrone_walkshed", "math.land_use_entropy",
  "solid.tod_district_masterplan", "solid.transit_corridor_blocks",
  "math.adaptive_shading_solar", "math.robotic_timber_toolpath",
  "solid.kinetic_origami_facade", "solid.robotic_timber_pavilion",
  "math.social_force_crowd", "math.fruin_los_audit",
  "solid.transit_concourse_hub", "solid.stadium_vomitory_bowl",
]);

export function evaluateV9Node(kind: string, inputs: Inputs): Record<string, PinValue> | null {
  inputs ??= {};
  if (!V9_NODE_KINDS.has(kind)) return null;
  switch (kind) {
    /* ---- 13 synced R6 nodes ---- */
    case "solid.ellipsoid":
      return geomOut(ellipsoidMesh(inputs));
    case "solid.tcone":
      return geomOut(tconeMesh(inputs));
    case "solid.pyramid":
      return geomOut(pyramidMesh(inputs));
    case "solid.tube":
      return geomOut(tubeMesh(inputs));
    case "solid.fillet_edge": {
      const mesh = geomOf(inputs, "geometry");
      const radius = finiteOr(num(inputs, "radius", 0.1), 0.1);
      const segments = clampInt(int(inputs, "segments", 3), 0, 16);
      return geomOut(edgeRoundMesh(mesh, radius, Math.max(1, segments), mesh.name || "Fillet Edge"));
    }
    case "solid.chamfer_edge": {
      const mesh = geomOf(inputs, "geometry");
      const distance = finiteOr(num(inputs, "distance", 0.1), 0.1);
      return geomOut(edgeRoundMesh(mesh, distance, 1, mesh.name || "Chamfer Edge"));
    }
    case "solid.shell": {
      const mesh = geomOf(inputs, "geometry");
      return geomOut(shellMesh(mesh, finiteOr(num(inputs, "thickness", 0.1), 0.1)));
    }
    case "solid.boolean_split": {
      const { outside, inside } = booleanSplitMeshes(geomOf(inputs, "a"), geomOf(inputs, "b"));
      return {
        outside: { kind: "Geometry", value: outside },
        inside: { kind: "Geometry", value: inside },
      };
    }
    case "transform.bend": {
      const mesh = geomOf(inputs, "geometry");
      const angleDeg = finiteOr(num(inputs, "angle_deg", 90), 90);
      const bounds = boundsOf(mesh);
      if (!bounds || Math.abs(angleDeg) < 1e-9) return geomOut(cloneMesh(mesh));
      const angleRad = (angleDeg * Math.PI) / 180;
      const lenX = Math.max((bounds.size[0] as number), 1e-9);
      const radius = lenX / angleRad;
      const minX = bounds.min[0] as number;
      const cy = bounds.center[1] as number;
      const bent = deformMesh(mesh, mesh.name || "Bend", (p) => {
        const s = (p[0] as number) - minX;
        const dy = (p[1] as number) - cy;
        const rr = radius + dy;
        if (Math.abs(rr) < 1e-6) return copyPt(p);
        const th = s / radius;
        return [
          minX + rr * Math.sin(th),
          cy + rr * Math.cos(th) - radius,
          p[2] as number,
        ] as Pt;
      });
      return geomOut(bent);
    }
    case "transform.taper": {
      const mesh = geomOf(inputs, "geometry");
      const topScale = finiteOr(num(inputs, "top_scale", 0.5), 0.5);
      const bounds = boundsOf(mesh);
      if (!bounds) return geomOut(cloneMesh(mesh));
      const zmin = bounds.min[2] as number;
      const zspan = Math.max(bounds.size[2] as number, 1e-12);
      const cx = bounds.center[0] as number;
      const cy = bounds.center[1] as number;
      return geomOut(deformMesh(mesh, mesh.name || "Taper", (p) => {
        const t = Math.min(1, Math.max(0, ((p[2] as number) - zmin) / zspan));
        const s = 1 + (topScale - 1) * t;
        return [cx + ((p[0] as number) - cx) * s, cy + ((p[1] as number) - cy) * s, p[2] as number] as Pt;
      }));
    }
    case "transform.stretch": {
      const mesh = geomOf(inputs, "geometry");
      const factor = finiteOr(num(inputs, "factor", 2), 2);
      const origin = toPt(vec(inputs, "origin"));
      const axis = normalizePt(toPt(vec(inputs, "axis", { x: 0, y: 0, z: 1 })), [0, 0, 1]);
      return geomOut(deformMesh(mesh, mesh.name || "Stretch", (p) => {
        const d = dotPt(subPt(p, origin), axis);
        return addPt(p, scalePt(axis, d * (factor - 1)));
      }));
    }
    case "transform.shear": {
      const mesh = geomOf(inputs, "geometry");
      const sx = finiteOr(num(inputs, "shear_x", 0.5), 0.5);
      const sy = finiteOr(num(inputs, "shear_y", 0), 0);
      const bounds = boundsOf(mesh);
      const zmin = bounds ? (bounds.min[2] as number) : 0;
      return geomOut(deformMesh(mesh, mesh.name || "Shear", (p) => [
        (p[0] as number) + sx * ((p[2] as number) - zmin),
        (p[1] as number) + sy * ((p[2] as number) - zmin),
        p[2] as number,
      ] as Pt));
    }
    case "transform.cage_edit": {
      const mesh = geomOf(inputs, "geometry");
      const displacements = vec3ListOf(inputs, "displacements").map(toPt);
      const dx = clampInt(int(inputs, "degree_x", 1), 0, 8);
      const dy = clampInt(int(inputs, "degree_y", 1), 0, 8);
      const dz = clampInt(int(inputs, "degree_z", 1), 0, 8);
      const expected = (dx + 1) * (dy + 1) * (dz + 1);
      if (displacements.length === 0) return geomOut(cloneMesh(mesh));
      const origin = vec(inputs, "origin", { x: -1, y: -1, z: -1 });
      const size = vec(inputs, "size", { x: 2, y: 2, z: 2 });
      const disps: Pt[] = Array.from({ length: expected }, (_, i) =>
        displacements[i % displacements.length] as Pt);
      return geomOut(deformMesh(mesh, mesh.name || "Cage Edit", (p) => {
        const u = size.x !== 0 ? ((p[0] as number) - origin.x) / size.x : -1;
        const v = size.y !== 0 ? ((p[1] as number) - origin.y) / size.y : -1;
        const w = size.z !== 0 ? ((p[2] as number) - origin.z) / size.z : -1;
        if (u < 0 || u > 1 || v < 0 || v > 1 || w < 0 || w > 1) return copyPt(p);
        let offset: Pt = [0, 0, 0];
        for (let i = 0; i <= dx; i += 1) {
          const bu = bernstein(dx, i, u);
          if (bu === 0) continue;
          for (let j = 0; j <= dy; j += 1) {
            const bv = bernstein(dy, j, v);
            if (bv === 0) continue;
            for (let k = 0; k <= dz; k += 1) {
              const bw = bernstein(dz, k, w);
              if (bw === 0) continue;
              const d = disps[i + (dx + 1) * (j + (dy + 1) * k)] as Pt;
              offset = addPt(offset, scalePt(d, bu * bv * bw));
            }
          }
        }
        return addPt(p, offset);
      }));
    }
    /* ---- Curve (V9) ---- */
    case "curve.catenary": {
      const from = toPt(vec(inputs, "from", { x: -5, y: 0, z: 0 }));
      const to = toPt(vec(inputs, "to", { x: 5, y: 0, z: 0 }));
      const pts = catenaryPoints(from, to, num(inputs, "sag", 2), clampInt(int(inputs, "samples", 33), 4, 512));
      return curveOut({ points: pts.map(toVec3), closed: false, kind: "Polyline" });
    }
    case "curve.parabola": {
      const center = toPt(vec(inputs, "center"));
      const axis = toPt(vec(inputs, "axis", { x: 1, y: 0, z: 0 }));
      const up = toPt(vec(inputs, "up", { x: 0, y: 0, z: 1 }));
      const pts = parabolaPoints(
        center, axis, up,
        positiveOr(num(inputs, "span", 10), 10),
        finiteOr(num(inputs, "height", 3), 3),
        clampInt(int(inputs, "samples", 33), 4, 512),
      );
      return curveOut({ points: pts.map(toVec3), closed: false, kind: "Nurbs" });
    }
    case "curve.hyperbola": {
      const center = toPt(vec(inputs, "center"));
      const axis = toPt(vec(inputs, "axis", { x: 1, y: 0, z: 0 }));
      const up = toPt(vec(inputs, "up", { x: 0, y: 0, z: 1 }));
      const pts = hyperbolaPoints(
        center, axis, up,
        positiveOr(num(inputs, "a", 2), 2),
        positiveOr(num(inputs, "b", 1.5), 1.5),
        clampInt(int(inputs, "samples", 33), 4, 512),
      );
      return curveOut({ points: pts.map(toVec3), closed: false, kind: "Nurbs" });
    }
    case "curve.elmo_rebuild": {
      const curve = curveOf(inputs, "curve");
      const ctrlCount = clampInt(int(inputs, "ctrl_count", 16), 2, 256);
      const samples = clampInt(int(inputs, "samples", 48), 4, 512);
      const degree = clampInt(int(inputs, "degree", 3), 1, 7);
      const ctrl = resampled(curve, ctrlCount);
      if (ctrl.length === 0) return curveOut(emptyCurveData());
      const faired = fairPolyline(ctrl, Math.max(1, degree), curve.closed);
      const perSeg = Math.max(1, Math.ceil(samples / Math.max(1, faired.length - 1)));
      let sampled = catmullRomSample(faired, perSeg, curve.closed);
      if (sampled.length > samples) sampled = sampled.slice(0, curve.closed ? samples : samples + 1);
      if (sampled.length < 2) sampled = faired;
      return curveOut({ points: sampled.map(toVec3), closed: curve.closed, kind: "Nurbs" });
    }
    case "curve.inflate": {
      const curve = curveOf(inputs, "curve");
      return curveOut(offsetAlongNormal(curve, num(inputs, "amount", 0.5), int(inputs, "samples", 48), "inflate", [0, 0, 1]));
    }
    case "curve.offset_normal": {
      const curve = curveOf(inputs, "curve");
      const hint = toPt(vec(inputs, "normal", { x: 0, y: 0, z: 1 }));
      return curveOut(offsetAlongNormal(curve, num(inputs, "distance", 0.5), int(inputs, "samples", 48), "normal", hint));
    }
    case "curve.stretch": {
      const curve = curveOf(inputs, "curve");
      const factor = finiteOr(num(inputs, "factor", 1.5), 1.5);
      const origin = toPt(vec(inputs, "origin"));
      const axis = normalizePt(toPt(vec(inputs, "axis", { x: 1, y: 0, z: 0 })), [1, 0, 0]);
      const pts = curvePts(curve).map((p) => {
        const d = dotPt(subPt(p, origin), axis);
        return addPt(p, scalePt(axis, d * (factor - 1)));
      });
      return curveOut({ points: pts.map(toVec3), closed: curve.closed, kind: curve.kind });
    }
    case "curve.fillet_corners": {
      const curve = curveOf(inputs, "curve");
      return curveOut(filletCornersCurve(curve, num(inputs, "radius", 1), int(inputs, "samples", 48)));
    }
    case "curve.sub_curve": {
      const curve = curveOf(inputs, "curve");
      const samples = clampInt(int(inputs, "samples", 48), 2, 512);
      const t0 = Math.min(1, Math.max(0, finiteOr(num(inputs, "t0", 0), 0)));
      const t1 = Math.min(1, Math.max(0, finiteOr(num(inputs, "t1", 1), 1)));
      const sampled = resampled(curve, samples);
      if (sampled.length === 0) return curveOut(emptyCurveData());
      const last = curve.closed ? sampled.length - 1 : sampled.length - 1;
      let i0 = Math.round(t0 * last);
      let i1 = Math.round(t1 * last);
      if (i1 <= i0) i1 = Math.min(last, i0 + 1);
      const slice = sampled.slice(i0, i1 + 1);
      return curveOut({
        points: slice.map(toVec3),
        closed: false,
        kind: curve.kind,
      });
    }
    case "curve.gcon": {
      const curve = curveOf(inputs, "curve");
      const samples = clampInt(int(inputs, "samples", 48), 4, 512);
      const fairness = Math.min(1, Math.max(0, finiteOr(num(inputs, "fairness", 0.5), 0.5)));
      const pts = resampled(curve, samples);
      if (pts.length === 0) return { ...curveOut(emptyCurveData()), length: fv(0) };
      const iterations = clampInt(Math.round(fairness * 12), 0, 24);
      const faired = iterations > 0 ? fairPolyline(pts, iterations, curve.closed) : pts;
      // G2-style endpoint-preserving fairing: blend fair result back at the ends.
      const blended = faired.map((p, i) => {
        if (curve.closed || faired.length < 3) return p;
        const edge = Math.min(i, faired.length - 1 - i);
        const wgt = Math.min(1, edge / 3);
        return addPt(scalePt(pts[i] as Pt, 1 - wgt), scalePt(p, wgt));
      });
      return {
        curve: { kind: "Curve", value: { points: blended.map(toVec3), closed: curve.closed, kind: "Nurbs" } },
        length: fv(polylineLength(blended, curve.closed)),
      };
    }
    /* ---- Solid / surface (V9) ---- */
    case "solid.dev_loft": {
      const curves = curvesOf(inputs, "curves").filter((c) => c.points.length > 0);
      const samples = clampInt(int(inputs, "samples", 32), 3, 256);
      const closed = curves.length > 0 ? (curves[0] as CurveData).closed : false;
      const rows = curves.map((c) => resampled(c, samples > 0 ? Math.max(...curves.map((x) => x.points.length), samples) : samples));
      if (rows.length < 2) {
        // Developable fallback: two default sections so the node is never empty.
        const a = ringAt({ x: 0, y: 0, z: 0 }, 3, 0, Math.max(3, samples));
        const b = ringAt({ x: 0, y: 0, z: 0 }, 2, 5, Math.max(3, samples));
        return geomOut(loftRows([a, b], "Developable Loft", bool(inputs, "cap", true), true));
      }
      return geomOut(loftRows(rows, "Developable Loft", bool(inputs, "cap", true), closed));
    }
    case "solid.drape":
      return geomOut(drapeMesh(inputs));
    case "solid.paraboloid":
      return geomOut(paraboloidMesh(inputs));
    case "solid.truncated_pyramid": {
      const base = vec(inputs, "base");
      const sides = clampInt(int(inputs, "sides", 4), 3, 64);
      const radius = positiveOr(num(inputs, "bottom_radius", 3), 3);
      const topRadius = Math.max(0, finiteOr(num(inputs, "top_radius", 1.5), 1.5));
      const height = positiveOr(num(inputs, "height", 4), 4);
      const rot = (finiteOr(num(inputs, "rotation_deg", 0), 0) * Math.PI) / 180;
      const v = clampInt(int(inputs, "v_steps", 4), 1, 32);
      const rows: Pt[][] = [];
      for (let j = 0; j <= v; j += 1) {
        const t = j / v;
        rows.push(ringAt(base, radius + (topRadius - radius) * t, base.z + height * t, sides, Math.PI / 2 + rot));
      }
      const mesh = loftRows(rows, "Truncated Pyramid", true, true);
      mesh.name = "Truncated Pyramid";
      return geomOut(mesh);
    }
    case "solid.ribbon":
      return geomOut(ribbonMesh(inputs));
    case "solid.tween_surfaces":
      return geomOut(tweenMesh(inputs));
    case "solid.variable_offset_srf":
      return geomOut(variableOffsetMesh(inputs));
    case "solid.extrude_srf":
      return geomOut(extrudeSrfMesh(inputs));
    /* ---- SubD (V9) ---- */
    case "subd.multipipe": {
      const curves = curvesOf(inputs, "curves");
      const paths = curves.map((c) => curvePts(c));
      const cage = createMultiPipeCage(paths, {
        radius: positiveOr(num(inputs, "radius", 0.8), 0.8),
        radialSegments: clampInt(int(inputs, "radial_segments", 8), 3, 24),
        capped: true,
      });
      return geomOut(subdToGeometry(cage, int(inputs, "level", 1), bool(inputs, "smooth", true), "MultiPipe"));
    }
    case "subd.loft": {
      const curves = curvesOf(inputs, "curves");
      const profiles = curves.map((c) => curvePts(c));
      const closed = curves.length > 0 ? (curves[0] as CurveData).closed : true;
      const cage = createSubDLoftCage(profiles, {
        closed,
        capped: bool(inputs, "cap", true),
        segments: clampInt(int(inputs, "segments", 0) || 8, 3, 48),
      });
      return geomOut(subdToGeometry(cage, int(inputs, "level", 1), bool(inputs, "smooth", true), "SubD Loft"));
    }
    case "subd.sweep1": {
      const rail = curvePts(curveOf(inputs, "rail"));
      const profile = curveOf(inputs, "profile");
      const cage = createSubDSweep1Cage(
        profile.points.length > 0 ? curvePts(profile) : [],
        rail,
        {
          radius: positiveOr(num(inputs, "radius", 1), 1),
          closedProfile: profile.closed,
          capped: bool(inputs, "cap", true),
        },
      );
      return geomOut(subdToGeometry(cage, int(inputs, "level", 1), bool(inputs, "smooth", true), "SubD Sweep1"));
    }
    case "subd.sweep2": {
      const rail1 = curveOf(inputs, "rail1");
      const rail2 = curveOf(inputs, "rail2");
      const profile = curveOf(inputs, "profile");
      const pathCount = clampInt(int(inputs, "path_segments", 8), 2, 64);
      const aPts = resampled(rail1, pathCount);
      const bPts = resampled(rail2, pathCount);
      const profPts = resampled(profile, clampInt(int(inputs, "profile_segments", 8), 2, 32));
      const fallbackA: Pt[] = aPts.length >= 2 ? aPts : [[-6, -3, 0], [0, -3, 4], [6, -3, 0]];
      const fallbackB: Pt[] = bPts.length >= 2 ? bPts : [[-6, 3, 0], [0, 3, 4], [6, 3, 0]];
      const n = Math.min(fallbackA.length, fallbackB.length);
      const prof = profPts.length >= 2 ? profPts : ringAt({ x: 0, y: 0, z: 0 }, 1, 0, 8);
      const profCen = centroidPt(prof);
      const offsets = prof.map((p) => subPt(p, profCen));
      const profSize = Math.max(...offsets.map((o) => lengthPt(o)), 1e-9);
      const rings: Pt[][] = [];
      let prevE1: Pt | null = null;
      for (let i = 0; i < n; i += 1) {
        const pa = fallbackA[i] as Pt;
        const pb = fallbackB[i] as Pt;
        const mid = scalePt(addPt(pa, pb), 0.5);
        const prevMid = i > 0 ? scalePt(addPt(fallbackA[i - 1] as Pt, fallbackB[i - 1] as Pt), 0.5) : pa;
        const nextMid = i + 1 < n ? scalePt(addPt(fallbackA[i + 1] as Pt, fallbackB[i + 1] as Pt), 0.5) : pb;
        const tangent = normalizePt(subPt(nextMid, prevMid), [1, 0, 0]);
        let e1 = normalizePt(subPt(subPt(pb, pa), scalePt(tangent, dotPt(subPt(pb, pa), tangent))), [0, 1, 0]);
        if (prevE1 && lengthPt(e1) < 1e-9) e1 = prevE1;
        if (lengthPt(e1) < 1e-9) e1 = perpOf(tangent);
        prevE1 = e1;
        const e2 = normalizePt(crossPt(tangent, e1), [0, 0, 1]);
        const sep = Math.max(lengthPt(subPt(pb, pa)), 1e-9);
        const scale = sep / (2 * profSize);
        rings.push(offsets.map((o) => addPt(
          addPt(mid, scalePt(e1, dotPt(o, e1) * scale * 2)),
          scalePt(e2, dotPt(o, e2) * scale * 2),
        )));
      }
      const cage = cageFromRingsLocal(rings, profile.closed, bool(inputs, "cap", true), "SubD Sweep2");
      return geomOut(subdToGeometry(cage, int(inputs, "level", 1), bool(inputs, "smooth", true), "SubD Sweep2"));
    }
    case "subd.radiate": {
      const center = vec(inputs, "center");
      const radius = positiveOr(num(inputs, "radius", 5), 5);
      const ringCount = clampInt(int(inputs, "rings", 4), 2, 32);
      const sides = clampInt(int(inputs, "sides", 8), 3, 64);
      const rise = finiteOr(num(inputs, "height_per_ring", 1), 1);
      const twist = (finiteOr(num(inputs, "twist_deg", 0), 0) * Math.PI) / 180;
      const rings: Pt[][] = [];
      for (let r = 1; r <= ringCount; r += 1) {
        const t = r / ringCount;
        rings.push(ringAt(
          { x: center.x, y: center.y, z: center.z + rise * r },
          radius * t,
          center.z + rise * r,
          sides,
          twist * t,
        ));
      }
      const cage = cageFromRingsLocal(rings, true, false, "Radiate");
      // Cap the centre with a fan to the first ring centre vertex.
      const mesh = subdToGeometry(cage, int(inputs, "level", 1), bool(inputs, "smooth", true), "Radiate");
      return geomOut(mesh);
    }
    case "subd.quad_remesh": {
      let mesh = geomOf(inputs, "geometry");
      if (mesh.positions.length === 0) mesh = makeBox(2, 2, 2, { x: 0, y: 0, z: 0 });
      const target = clampInt(int(inputs, "target_faces", 200), 4, 20000);
      const cage = QuadRemesh(mesh, { targetFaces: target });
      return geomOut(subdToGeometry(cage, int(inputs, "level", 1), bool(inputs, "smooth", true), "QuadRemesh"));
    }
    /* ---- Mesh / V8 / drafting / analysis (V9) ---- */
    case "solid.shrink_wrap": {
      const mesh = geomOf(inputs, "geometry");
      const wrapped = shrinkWrapMeshes(
        [mesh],
        positiveOr(num(inputs, "edge_length", 0.5), 0.5),
        finiteOr(num(inputs, "offset", 0), 0),
      );
      return geomOut(wrapped);
    }
    case "curve.make2d": {
      const mesh = geomOf(inputs, "geometry");
      const rawView = str(inputs, "view", "top").toLowerCase();
      const view: Make2DView = (["top", "front", "right", "perspective", "4view"] as string[]).includes(rawView)
        ? (rawView as Make2DView)
        : "top";
      const out = computeMake2D([mesh], [], view, bool(inputs, "include_hidden", false));
      return {
        ...curvesOut(out.curves),
        visible_count: iv(out.visibleCount),
        hidden_count: iv(out.hiddenCount),
      };
    }
    case "curve.section": {
      const mesh = geomOf(inputs, "geometry");
      const curves = computeSectionCurves(
        [mesh],
        vec(inputs, "origin"),
        vec(inputs, "normal", { x: 0, y: 0, z: 1 }),
      );
      return curvesOut(curves);
    }
    case "curve.contour": {
      const mesh = geomOf(inputs, "geometry");
      const curves = computeContourCurves(
        [mesh],
        positiveOr(num(inputs, "spacing", 0.5), 0.5),
        vec(inputs, "normal", { x: 0, y: 0, z: 1 }),
      );
      return curvesOut(curves);
    }
    case "transform.maelstrom": {
      const mesh = geomOf(inputs, "geometry");
      const center = vec(inputs, "center");
      const angleRad = (finiteOr(num(inputs, "angle_deg", 360), 360) * Math.PI) / 180;
      const strength = finiteOr(num(inputs, "strength", 1), 1);
      const bounds = boundsOf(mesh);
      const rMax = bounds ? Math.max(bounds.size[0] as number, bounds.size[1] as number, 1e-9) : 1;
      return geomOut(deformMesh(mesh, mesh.name || "Maelstrom", (p) => {
        const dx = (p[0] as number) - center.x;
        const dy = (p[1] as number) - center.y;
        const r = Math.hypot(dx, dy);
        const falloff = Math.exp(-r / rMax);
        const th = angleRad * strength * falloff;
        const cos = Math.cos(th);
        const sin = Math.sin(th);
        return [
          center.x + dx * cos - dy * sin,
          center.y + dx * sin + dy * cos,
          (p[2] as number) + strength * falloff * rMax * 0.05,
        ] as Pt;
      }));
    }
    case "transform.soft_move": {
      const mesh = geomOf(inputs, "geometry");
      const offset = toPt(vec(inputs, "offset", { x: 0, y: 0, z: 2 }));
      const center = toPt(vec(inputs, "center"));
      const radius = Math.max(1e-9, positiveOr(num(inputs, "radius", 5), 5));
      const falloffExp = Math.max(0.1, finiteOr(num(inputs, "falloff", 1), 1));
      return geomOut(deformMesh(mesh, mesh.name || "Soft Move", (p) => {
        const d = lengthPt(subPt(p, center));
        if (d >= radius) return copyPt(p);
        const w = Math.pow(0.5 + 0.5 * Math.cos(Math.PI * (d / radius)), falloffExp);
        return addPt(p, scalePt(offset, w));
      }));
    }
    case "math.clash_detect":
      return clashOutputs(inputs);
    case "math.hydrostatics":
      return hydrostaticsOutputs(inputs);
    /* ---- Wave Q-10: project / pull / extract iso curve ---- */
    case "curve.project_to_srf":
      return { curves: { kind: "CurveList", value: [projectCurveToSurface(inputs)] } };
    case "curve.pull_to_srf":
      return curveOut(pullCurveToSurface(inputs));
    case "curve.extract_isocurve":
      return curveOut(extractIsoCurveFromMesh(inputs));
    /* ---- Q-13A: SSI / unroll / contour ---- */
    case "curve.srf_srf_intersect":
      return { curves: { kind: "CurveList", value: surfaceSurfaceIntersectCurves(inputs) } };
    case "solid.unroll_srf": {
      const { geometry, distortion } = unrollSurface(inputs);
      return {
        geometry: { kind: "Geometry", value: geometry },
        distortion: fv(distortion),
      };
    }
    case "curve.nurbs_contour":
      return { curves: { kind: "CurveList", value: nurbsContourCurves(inputs) } };
    /* ---- Q-14B: B-Rep mass props / plane split / surface curvature ---- */
    case "math.brep_mass_props":
      return brepMassPropsOutputs(inputs);
    case "solid.brep_split_plane": {
      const { front, back } = brepSplitPlaneMeshes(inputs);
      return {
        front: { kind: "Geometry", value: front },
        back: { kind: "Geometry", value: back },
      };
    }
    case "math.srf_curvature":
      return srfCurvatureOutputs(inputs);
    /* ---- Q-15B: parametric architecture (200 nodes) ---- */
    case "curve.voronoi_2d":
      return { curves: { kind: "CurveList", value: voronoiCurves2D(inputs) } };
    case "solid.delaunay_mesh":
      return geomOut(delaunayMesh(inputs));
    case "solid.convex_hull_3d":
      return geomOut(convexHull3DMesh(inputs));
    case "solid.diagrid_frame":
      return geomOut(diagridFrameMesh(inputs));
    case "solid.waffle_ribs":
      return geomOut(waffleRibsMesh(inputs));
    case "math.attractor_field":
      return attractorFieldOutputs(inputs);
    case "solid.geodesic_dome":
      return geomOut(geodesicDomeMesh(inputs));
    case "curve.hex_grid":
      return { curves: { kind: "CurveList", value: hexGridCurves(inputs) } };
    case "solid.spiral_stair":
      return geomOut(spiralStairMesh(inputs));
    case "solid.voxel_massing":
      return geomOut(voxelMassingMesh(inputs));
    case "math.solar_incidence":
      return solarIncidenceOutputs(inputs);
    case "curve.mesh_short_path":
      return curveOut(meshShortPathCurve(inputs));
    case "curve.isolines_2d":
      return { curves: { kind: "CurveList", value: isolines2DCurves(inputs) } };
    /* ---- Q-19B: 205-node parity ---- */
    case "curve.boolean_2d":
      return { curves: { kind: "CurveList", value: boolean2DCurves(inputs) } };
    case "curve.offset_2d_miter": {
      const curve = curveOf(inputs, "curve");
      return curveOut(offset2DMiterCurve(
        curve,
        num(inputs, "distance", 0.5),
        num(inputs, "miter_limit", 4.0),
      ));
    }
    case "math.section_props_2d":
      return sectionProps2DOutputs(inputs);
    case "curve.shadow_footprint":
      return shadowFootprintOutputs(inputs);
    case "solid.code_stair_run":
      return codeStairRunOutputs(inputs);
    /* ---- Q-20B: Grasshopper list operators + solar position ---- */
    case "list.cull_pattern":
      return cullPatternOutputs(inputs);
    case "list.dispatch":
      return dispatchOutputs(inputs);
    case "list.shift":
      return shiftOutputs(inputs);
    case "list.weave":
      return weaveOutputs(inputs);
    case "list.jitter":
      return jitterOutputs(inputs);
    case "list.sub_list":
      return subListOutputs(inputs);
    case "math.sun_position":
      return sunPositionOutputs(inputs);
    /* ---- Q-21B: form-finding & spatial analysis (220-node parity) ---- */
    case "solid.minimal_surface":
      return geomOut(minimalSurfaceMesh(inputs));
    case "solid.tensile_membrane":
      return geomOut(tensileMembraneMesh(inputs));
    case "solid.space_frame":
      return geomOut(spaceFrameMesh(inputs));
    case "solid.louvre_facade":
      return geomOut(louvreFacadeMesh(inputs));
    case "curve.streamlines_2d":
      return { curves: { kind: "CurveList", value: streamlines2DCurves(inputs) } };
    case "curve.medial_axis_2d":
      return { curves: { kind: "CurveList", value: medialAxis2DCurves(inputs) } };
    case "math.viewshed_isovist":
      return viewshedIsovistOutputs(inputs);
    case "math.daylight_factor":
      return daylightFactorOutputs(inputs);
    /* ---- Q-24B: MIT UNA & UCL Space Syntax official plugins (230-node parity) ---- */
    case "math.una_reach_gravity":
      return unaReachGravityOutputs(inputs);
    case "math.una_betweenness":
      return unaBetweennessOutputs(inputs);
    case "math.una_closeness_straightness":
      return unaClosenessStraightnessOutputs(inputs);
    case "math.una_huff_patronage":
      return unaHuffOutputs(inputs);
    case "solid.commercial_cluster":
      return commercialClusterOutputs(inputs);
    case "math.vga_analysis":
      return vgaAnalysisOutputs(inputs);
    case "math.axial_analysis":
      return axialAnalysisOutputs(inputs);
    case "curve.syntax_agents":
      return syntaxAgentsOutputs(inputs);
    case "solid.commercial_floorplan":
      return commercialFloorplanOutputs(inputs);
    case "solid.heatmap_grid":
      return geomOut(heatmapGridMesh(inputs));
    /* ---- Q-26B1: Urban Microclimate & Solar (236-node parity) ---- */
    case "math.tregenza_sky_dome":
      return tregenzaSkyDomeOutputs(inputs);
    case "math.solar_radiation_grid":
      return solarRadiationGridOutputs(inputs);
    case "math.wind_canyon":
      return windCanyonOutputs(inputs);
    case "math.utci_comfort":
      return utciComfortOutputs(inputs);
    case "solid.solar_courtyard":
      return solarCourtyardOutputs(inputs);
    case "solid.wind_streamlines":
      return windStreamlinesOutputs(inputs);
    /* ---- Q-27B1: Building Core & Fire Egress Code (240-node parity) ---- */
    case "math.egress_dijkstra":
      return egressDijkstraOutputs(inputs);
    case "math.daylight_depth_check":
      return daylightDepthOutputs(inputs);
    case "solid.core_floorplan":
      return coreFloorplanOutputs(inputs);
    case "solid.parking_layout":
      return parkingLayoutOutputs(inputs);
    case "math.truss_fea_3d":
      return trussFea3dOutputs(inputs);
    case "math.thrust_network_vault":
      return thrustNetworkVaultOutputs(inputs);
    case "math.embodied_carbon_lca":
      return embodiedCarbonLcaOutputs(inputs);
    case "solid.funicular_vault_shell":
      return funicularVaultShellOutputs(inputs);
    case "solid.timber_gridshell":
      return timberGridshellOutputs(inputs);
    case "solid.topo_opt_cantilever":
      return topoOptCantileverOutputs(inputs);
    case "math.sabine_eyring_rt60":
      return sabineEyringRt60Outputs(inputs);
    case "math.auditorium_raytrace":
      return auditoriumRaytraceOutputs(inputs);
    case "solid.concert_hall_shell":
      return concertHallShellOutputs(inputs);
    case "solid.acoustic_canopy_array":
      return acousticCanopyArrayOutputs(inputs);
    /* ---- Q-30B-Core: 15-Minute City (254-node parity) ---- */
    case "math.isochrone_walkshed":
      return isochroneWalkshedOutputs(inputs);
    case "math.land_use_entropy":
      return landUseEntropyOutputs(inputs);
    case "solid.tod_district_masterplan":
      return todDistrictMasterplanOutputs(inputs);
    case "solid.transit_corridor_blocks":
      return transitCorridorBlocksOutputs(inputs);
    case "math.adaptive_shading_solar":
      return adaptiveShadingSolarOutputs(inputs);
    case "math.robotic_timber_toolpath":
      return roboticTimberToolpathOutputs(inputs);
    case "solid.kinetic_origami_facade":
      return kineticOrigamiFacadeOutputs(inputs);
    case "solid.robotic_timber_pavilion":
      return roboticTimberPavilionOutputs(inputs);
    /* ---- Q-32B-Core: Crowd PedSim (262-node parity) ---- */
    case "math.social_force_crowd":
      return socialForceCrowdOutputs(inputs);
    case "math.fruin_los_audit":
      return fruinLosAuditOutputs(inputs);
    case "solid.transit_concourse_hub":
      return transitConcourseHubOutputs(inputs);
    case "solid.stadium_vomitory_bowl":
      return stadiumVomitoryBowlOutputs(inputs);
    default:
      return null;
  }
}
