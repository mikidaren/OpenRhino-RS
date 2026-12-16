/*
 * Fallback pure-TS blueprint evaluator for the browser preview — mirrors
 * `tomo-blueprint` semantics. Extracted verbatim from
 * `apps/desktop/src/api/bridge.ts` (Sprint 6 modularization); the Tauri
 * desktop app evaluates through the Rust core instead.
 */
import { twiceAreaVector } from "../geometry/ringArea";
import { ALIGN_REFUSAL, alignRectangleCorners, mismatchedRectangleOrder } from "./loftCornerHint";
import { rectangleLoftRing } from "./rectangleLoftRing";
import { withPreviewSource, type PreviewSource } from "./bakeOwnership";
import type {
  BlueprintGraph,
  CurveData,
  EvalDiagnostic,
  EvaluationResult,
  NodeInstance,
  NodeSpec,
  NodeTiming,
  PinType,
  PinValue,
  Plane,
  TriMeshData,
  Vec3,
  Wire,
} from "../../types/blueprint";
import {
  addPt,
  centroidPt,
  clampInt,
  cloneCurve,
  cloneJson,
  cloneMesh,
  crossPt,
  dotPt,
  emptyCurveData,
  emptyMeshData,
  finiteOr,
  lengthPt,
  planeFromOriginNormal,
  positiveOr,
  scalePt,
  subPt,
  toPt,
  toVec3,
} from "../geometry/math";
import type { Pt } from "../geometry/math";
import { polyline4Loft } from "../geometry/polyline4Loft";
import { smoothSectionLoft } from "../geometry/smoothSectionLoft";
import {
  addEdge,
  addQuad,
  addQuadOriented,
  addTri,
  addTriOriented,
  circlePoints,
  extrudeCurveMesh,
  linearArrayMesh,
  loftTower,
  makeBox,
  makeCone,
  makeCylinder,
  makePlaneSurface,
  makeSphere,
  makeTorus,
  mergeMeshes,
  nurbsWaveCurve,
  pipeCurveMesh,
  polarArrayMesh,
  revolveCurveMesh,
  rotateZMesh,
  scaleMesh,
  translateMesh,
  twistMesh,
} from "../geometry/meshBuilders";
import { transformMeshLocal } from "../geometry/localOps";
import { meshCsg } from "../geometry/meshCsg";
import {
  cloneSubDCage,
  createSubDBoxCage,
  createSubDCylinderCage,
  createSubDSphereCage,
  createSubDTorusCage,
  extrudeSubDFace,
  subdCageToMesh,
} from "../geometry/subd";
import type { SubDCage } from "../geometry/subd";
import {
  buildCatalog,
  bv,
  emptyCurvePin,
  emptyGeometryPin,
  fv,
  iv,
  sv,
  vecPin,
} from "./catalog";
import { V9_NODE_KINDS, evaluateV9Node } from "./v9Eval";

/* ===================================================================== */
/* Browser graph evaluator (mirrors `tomo-blueprint` semantics)      */
/* ===================================================================== */

const MAX_EXEC_STEPS = 256;

function pinNumber(value: PinValue | undefined): number {
  if (value && (value.kind === "Float" || value.kind === "Int")) return value.value;
  return 0;
}
function pinBool(value: PinValue | undefined): boolean {
  return value?.kind === "Bool" ? value.value : false;
}
function pinString(value: PinValue | undefined): string {
  return value?.kind === "String" ? value.value : "";
}
function pinVec3(value: PinValue | undefined): Vec3 {
  if (value?.kind === "Vec3") return { x: value.value.x, y: value.value.y, z: value.value.z };
  return { x: 0, y: 0, z: 0 };
}
function pinCurve(value: PinValue | undefined): CurveData {
  if (value?.kind === "Curve") return cloneCurve(value.value);
  if (value?.kind === "CurveList" && value.value.length > 0) return cloneCurve(value.value[0]);
  return emptyCurveData();
}
function pinGeometry(value: PinValue | undefined): TriMeshData {
  if (value?.kind === "Geometry") return value.value;
  if (value?.kind === "GeometryList") return mergeMeshes(value.value);
  return emptyMeshData("");
}
/** R6-1e: scalar-list coercions mirroring Rust `in_float_list` / vec3-list getters. */
function pinFloatListLocal(value: PinValue | undefined): number[] {
  if (value?.kind === "FloatList") return [...value.value];
  if (value?.kind === "Float" || value?.kind === "Int") return [value.value];
  return [];
}
function pinVec3ListLocal(value: PinValue | undefined): Vec3[] {
  if (value?.kind === "Vec3List") {
    return value.value.map((p) => ({ x: p.x, y: p.y, z: p.z }));
  }
  if (value?.kind === "Vec3") return [{ x: value.value.x, y: value.value.y, z: value.value.z }];
  return [];
}
function pinGeometryListLocal(value: PinValue | undefined): TriMeshData[] {
  if (value?.kind === "GeometryList") return [...value.value];
  if (value?.kind === "Geometry") return [value.value];
  return [];
}

/* ===================================================================== */
/* Wave-A nodes (pow/lerp/clamp, *_plane curves, polyline/NURBS points,  */
/* axis rotation, beam/sweep/loft) — ports of tomo-geom semantics.  */
/* ===================================================================== */

const F64_EPSILON = 2.220446049250313e-16;

function pinPlane(value: PinValue | undefined): Plane {
  if (value?.kind === "Plane") {
    return {
      origin: { ...value.value.origin },
      x_axis: { ...value.value.x_axis },
      y_axis: { ...value.value.y_axis },
      normal: { ...value.value.normal },
    };
  }
  return {
    origin: { x: 0, y: 0, z: 0 },
    x_axis: { x: 1, y: 0, z: 0 },
    y_axis: { x: 0, y: 1, z: 0 },
    normal: { x: 0, y: 0, z: 1 },
  };
}

/* ---- Wave-E browser parity: arch primitives, louvers, color ---- */

function colorChannelLocal(value: number, fallback: number): number {
  const v = finiteOr(value, fallback);
  return Math.min(255, Math.max(0, Math.round(v)));
}

function isDefaultMeshColor(c: [number, number, number]): boolean {
  return (
    (c[0] === 190 && c[1] === 195 && c[2] === 205) ||
    (c[0] === 192 && c[1] === 192 && c[2] === 192)
  );
}

function pushBoxLocal(
  mesh: TriMeshData,
  x0: number, x1: number, y0: number, y1: number, z0: number, z1: number,
): void {
  const c: Pt[] = [
    [x0, y0, z0], [x1, y0, z0], [x1, y1, z0], [x0, y1, z0],
    [x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1],
  ];
  addQuad(mesh, c[0]!, c[3]!, c[2]!, c[1]!); // bottom -Z
  addQuad(mesh, c[4]!, c[5]!, c[6]!, c[7]!); // top +Z
  addQuad(mesh, c[0]!, c[1]!, c[5]!, c[4]!); // front -Y
  addQuad(mesh, c[2]!, c[3]!, c[7]!, c[6]!); // back +Y
  addQuad(mesh, c[3]!, c[0]!, c[4]!, c[7]!); // left -X
  addQuad(mesh, c[1]!, c[2]!, c[6]!, c[5]!); // right +X
}

function boxFrameMeshLocal(
  width: number, depth: number, height: number, wallT: number, slabT: number,
  backWall: boolean, origin: Vec3,
): TriMeshData {
  const mesh = emptyMeshData("Box Frame");
  const w = positiveOr(width, 3.6);
  const d = positiveOr(depth, 2);
  const h = positiveOr(height, 3);
  const wallX = Math.min(Math.max(finiteOr(wallT, 0.25), 0), w * 0.5);
  const wallBack = Math.min(Math.max(finiteOr(wallT, 0.25), 0), d);
  const slab = Math.min(Math.max(finiteOr(slabT, 0.25), 0), h * 0.5);
  const x0 = origin.x - w / 2;
  const x1 = origin.x + w / 2;
  const y0 = origin.y - d / 2;
  const y1 = origin.y + d / 2;
  const z0 = origin.z;
  const z1 = z0 + h;
  const iz0 = z0 + slab;
  const iz1 = z1 - slab;
  pushBoxLocal(mesh, x0, x1, y0, y1, z0, z0 + slab);
  pushBoxLocal(mesh, x0, x1, y0, y1, z1 - slab, z1);
  pushBoxLocal(mesh, x0, x0 + wallX, y0, y1, iz0, iz1);
  pushBoxLocal(mesh, x1 - wallX, x1, y0, y1, iz0, iz1);
  if (backWall) {
    pushBoxLocal(mesh, x0 + wallX, x1 - wallX, y1 - wallBack, y1, iz0, iz1);
  }
  return mesh;
}

function windowBayMeshesLocal(
  width: number, height: number, recessDepth: number, frameWIn: number,
  colsIn: number, rowsIn: number, mullionW: number, origin: Vec3,
): { frame: TriMeshData; glass: TriMeshData } {
  const frame = emptyMeshData("Window Frame");
  const glass = emptyMeshData("Window Glass");
  const w = positiveOr(width, 3);
  const h = positiveOr(height, 3.2);
  const recess = positiveOr(recessDepth, 0.45);
  const frameW = Math.min(Math.max(finiteOr(frameWIn, 0.12), 0), Math.min(w, h) * 0.5);
  const mw = positiveOr(mullionW, 0.06);
  const cols = Math.max(1, colsIn);
  const rows = Math.max(1, rowsIn);
  const x0 = origin.x - w / 2;
  const x1 = origin.x + w / 2;
  const y0 = origin.y - recess / 2;
  const y1 = origin.y + recess / 2;
  const z0 = origin.z;
  const z1 = z0 + h;
  const ix0 = x0 + frameW;
  const ix1 = x1 - frameW;
  const iz0 = z0 + frameW;
  const iz1 = z1 - frameW;
  pushBoxLocal(frame, x0, x1, y0, y1, z0, z0 + frameW);
  pushBoxLocal(frame, x0, x1, y0, y1, z1 - frameW, z1);
  pushBoxLocal(frame, x0, ix0, y0, y1, iz0, iz1);
  pushBoxLocal(frame, ix1, x1, y0, y1, iz0, iz1);
  const mullionDepth = recess * 0.55;
  const my0 = origin.y - mullionDepth / 2;
  const my1 = origin.y + mullionDepth / 2;
  for (let i = 1; i < cols; i += 1) {
    const cx = x0 + (w * i) / cols;
    pushBoxLocal(frame, cx - mw / 2, cx + mw / 2, my0, my1, iz0, iz1);
  }
  for (let j = 1; j < rows; j += 1) {
    const cz = z0 + (h * j) / rows;
    pushBoxLocal(frame, ix0, ix1, my0, my1, cz - mw / 2, cz + mw / 2);
  }
  const glassT = Math.max(recess * 0.12, 0.02);
  if (ix1 > ix0 && iz1 > iz0) {
    pushBoxLocal(glass, ix0, ix1, y1 - glassT, y1, iz0, iz1);
  }
  return { frame, glass };
}

function extrudeProfileMeshLocal(
  name: string, profile: [number, number][], z0: number, height: number,
): TriMeshData {
  const mesh = emptyMeshData(name);
  const n = profile.length;
  if (n < 3 || !(height > 0)) return mesh;
  const z1 = z0 + height;
  const bot: Pt[] = profile.map(([x, y]) => [x, y, z0]);
  const top: Pt[] = profile.map(([x, y]) => [x, y, z1]);
  const cen2: [number, number] = [
    profile.reduce((s, p) => s + p[0], 0) / n,
    profile.reduce((s, p) => s + p[1], 0) / n,
  ];
  const cenBot: Pt = [cen2[0], cen2[1], z0];
  const cenTop: Pt = [cen2[0], cen2[1], z1];
  for (let i = 0; i < n; i += 1) {
    const j = (i + 1) % n;
    addQuad(mesh, bot[i]!, bot[j]!, top[j]!, top[i]!);
    addTri(mesh, cenTop, top[i]!, top[j]!);
    addTri(mesh, cenBot, bot[j]!, bot[i]!);
  }
  return mesh;
}

function flutedPierMeshLocal(
  width: number, depth: number, height: number, fluteDepthIn: number,
  segmentsIn: number, origin: Vec3,
): TriMeshData {
  const w = positiveOr(width, 0.85);
  const d = positiveOr(depth, 0.65);
  const h = positiveOr(height, 3.8);
  const hw = w / 2;
  const hd = d / 2;
  const shoulder = w * 0.12;
  const fluteW = w - 2 * shoulder;
  const fluteDepth = Math.min(Math.max(finiteOr(fluteDepthIn, 0.22), 0), d * 0.95);
  const segments = Math.max(6, segmentsIn);
  const profile: [number, number][] = [[origin.x - hw, origin.y - hd]];
  for (let i = 0; i <= segments; i += 1) {
    const t = i / segments;
    const x = -hw + shoulder + t * fluteW;
    const u = 2 * t - 1;
    profile.push([origin.x + x, origin.y - hd + fluteDepth * (1 - u * u)]);
  }
  profile.push([origin.x + hw, origin.y - hd]);
  profile.push([origin.x + hw, origin.y + hd]);
  profile.push([origin.x - hw, origin.y + hd]);
  return extrudeProfileMeshLocal("Fluted Pier", profile, origin.z, h);
}

function taperedPilotiMeshLocal(
  bottomW: number, bottomD: number, topW: number, topD: number,
  height: number, origin: Vec3,
): TriMeshData {
  const bw = positiveOr(bottomW, 0.9);
  const bd = positiveOr(bottomD, 1.2);
  const tw = positiveOr(topW, 1.6);
  const td = positiveOr(topD, 2.2);
  const h = positiveOr(height, 7);
  const b: Pt[] = [
    [origin.x - bw / 2, origin.y - bd / 2, origin.z],
    [origin.x + bw / 2, origin.y - bd / 2, origin.z],
    [origin.x + bw / 2, origin.y + bd / 2, origin.z],
    [origin.x - bw / 2, origin.y + bd / 2, origin.z],
  ];
  const t: Pt[] = b.map((p, i) => {
    const sx = i === 1 || i === 2 ? 1 : -1;
    const sy = i >= 2 ? 1 : -1;
    void p;
    return [origin.x + (sx * tw) / 2, origin.y + (sy * td) / 2, origin.z + h];
  });
  const mesh = emptyMeshData("Tapered Piloti");
  const cenB: Pt = [origin.x, origin.y, origin.z];
  const cenT: Pt = [origin.x, origin.y, origin.z + h];
  for (let i = 0; i < 4; i += 1) {
    const j = (i + 1) % 4;
    addQuad(mesh, b[i]!, b[j]!, t[j]!, t[i]!);
    addTri(mesh, cenT, t[i]!, t[j]!);
    addTri(mesh, cenB, b[j]!, b[i]!);
  }
  return mesh;
}

function resampleSectionLocal(curve: CurveData, count: number): Pt[] {
  const raw = effectivePointsVec(curve.points, curve.closed).map(toPt);
  if (raw.length === 0) return [];
  const closed = curve.closed && raw.length > 1;
  const cols = closed ? count + 1 : count;
  const out: Pt[] = [];
  for (let i = 0; i < cols; i += 1) {
    const t = closed ? i / count : count <= 1 ? 0 : i / (count - 1);
    let a: Pt;
    let b: Pt;
    let f: number;
    if (closed) {
      const pos = (((t * raw.length) % raw.length) + raw.length) % raw.length;
      const i0 = Math.floor(pos);
      a = raw[i0]!;
      b = raw[(i0 + 1) % raw.length]!;
      f = pos - i0;
    } else if (raw.length === 1) {
      a = raw[0]!;
      b = raw[0]!;
      f = 0;
    } else {
      const pos = Math.min(t * (raw.length - 1), raw.length - 1);
      const i0 = Math.min(Math.floor(pos), raw.length - 2);
      a = raw[i0]!;
      b = raw[i0 + 1]!;
      f = pos - i0;
    }
    out.push([
      a[0] + (b[0] - a[0]) * f,
      a[1] + (b[1] - a[1]) * f,
      a[2] + (b[2] - a[2]) * f,
    ]);
  }
  return out;
}

function louversMeshLocal(
  curves: CurveData[], uDivsIn: number, vDivsIn: number, bladeDIn: number,
  bladeTIn: number, openAngleDeg: number, alongU: boolean,
  radiusIn: number, heightIn: number, center: Vec3,
): TriMeshData {
  const mesh = emptyMeshData("Panel Louvers");
  const uDivs = Math.max(1, uDivsIn);
  const vDivs = Math.max(1, vDivsIn);
  const bladeD = positiveOr(bladeDIn, 0.65);
  const bladeT = Math.max(0.001, finiteOr(bladeTIn, 0.06));
  const sections: Pt[][] = [];
  const usable = curves.filter((c) => c.points.length > 0);
  if (usable.length >= 2) {
    for (const curve of usable) {
      const pts = resampleSectionLocal(curve, uDivs);
      if (pts.length >= 2) sections.push(pts);
    }
  }
  if (sections.length < 2) {
    sections.length = 0;
    const radius = positiveOr(radiusIn, 18);
    const height = positiveOr(heightIn, 12);
    for (let j = 0; j <= vDivs; j += 1) {
      const ring: Pt[] = [];
      for (let i = 0; i <= uDivs; i += 1) {
        const a = (i / uDivs) * Math.PI * 2;
        ring.push([
          center.x + radius * Math.cos(a),
          center.y + radius * Math.sin(a),
          center.z + (height * j) / vDivs,
        ]);
      }
      sections.push(ring);
    }
  }
  if (sections.length < 2) return mesh;
  const cols = Math.min(...sections.map((s) => s.length)) - 1;
  const rows = sections.length - 1;
  if (cols < 1 || rows < 1) return mesh;
  const rad = (finiteOr(openAngleDeg, 35) * Math.PI) / 180;
  const cosA = Math.cos(rad);
  const sinA = Math.sin(rad);
  for (let j = 0; j < rows; j += 1) {
    for (let i = 0; i < cols; i += 1) {
      const p00 = sections[j]![i]!;
      const p10 = sections[j]![i + 1]!;
      const p01 = sections[j + 1]![i]!;
      const p11 = sections[j + 1]![i + 1]!;
      const centerPt: Pt = [
        (p00[0] + p10[0] + p01[0] + p11[0]) / 4,
        (p00[1] + p10[1] + p01[1] + p11[1]) / 4,
        (p00[2] + p10[2] + p01[2] + p11[2]) / 4,
      ];
      const uRaw = addPt(subPt(p10, p00), subPt(p11, p01));
      const vRaw = addPt(subPt(p01, p00), subPt(p11, p10));
      const uLen = lengthPt(uRaw) / 2;
      const vLen = lengthPt(vRaw) / 2;
      let span: Pt;
      let chordBase: Pt;
      let spanLen: number;
      let otherLen: number;
      if (alongU) {
        span = uLen > 1e-9 ? normalizePtExact(uRaw) : arbitraryPerpendicularPt(vRaw);
        chordBase = vLen > 1e-9 ? normalizePtExact(vRaw) : arbitraryPerpendicularPt(span);
        spanLen = uLen;
        otherLen = vLen;
      } else {
        span = vLen > 1e-9 ? normalizePtExact(vRaw) : arbitraryPerpendicularPt(uRaw);
        chordBase = uLen > 1e-9 ? normalizePtExact(uRaw) : arbitraryPerpendicularPt(span);
        spanLen = vLen;
        otherLen = uLen;
      }
      const n0raw = crossPt(span, chordBase);
      const n0 = lengthPt(n0raw) > 1e-9
        ? normalizePtExact(n0raw)
        : arbitraryPerpendicularPt(span);
      const chordDir = normalizePtExact(
        addPt(scalePt(chordBase, cosA), scalePt(n0, sinA)),
      );
      const nRaw = crossPt(span, chordDir);
      const nrm = lengthPt(nRaw) > 1e-9 ? normalizePtExact(nRaw) : n0;
      const halfL = Math.max(spanLen * 0.92, 1e-4) / 2;
      const chord = otherLen > 1e-9 ? Math.min(bladeD, otherLen * 2.2) : bladeD;
      const halfD = Math.max(chord, 1e-4) / 2;
      const halfT = bladeT / 2;
      const corner = (su: number, sw: number, sn: number): Pt => addPt(
        centerPt,
        addPt(
          addPt(scalePt(span, su * halfL), scalePt(chordDir, sw * halfD)),
          scalePt(nrm, sn * halfT),
        ),
      );
      const a = corner(-1, -1, -1);
      const b = corner(1, -1, -1);
      const c = corner(1, 1, -1);
      const d = corner(-1, 1, -1);
      const e = corner(-1, -1, 1);
      const f = corner(1, -1, 1);
      const g = corner(1, 1, 1);
      const h = corner(-1, 1, 1);
      addQuad(mesh, d, c, b, a);
      addQuad(mesh, e, f, g, h);
      addQuad(mesh, a, b, f, e);
      addQuad(mesh, c, d, h, g);
      addQuad(mesh, d, a, e, h);
      addQuad(mesh, b, c, g, f);
    }
  }
  return mesh;
}

/** Rodrigues rotation of a free vector; degenerate axis is a no-op (Rust). */
function rotateVectorAxis(v: Pt, axis: Pt, angleRad: number): Pt {
  const len = lengthPt(axis);
  if (!Number.isFinite(len) || len < 1e-12) return [v[0], v[1], v[2]];
  const a: Pt = [axis[0] / len, axis[1] / len, axis[2] / len];
  const cos = Math.cos(angleRad);
  const sin = Math.sin(angleRad);
  const term1 = scalePt(v, cos);
  const term2 = scalePt(crossPt(a, v), sin);
  const term3 = scalePt(a, dotPt(a, v) * (1 - cos));
  return addPt(addPt(term1, term2), term3);
}

function rotatePointAxis(p: Pt, origin: Pt, axis: Pt, angleRad: number): Pt {
  return addPt(origin, rotateVectorAxis(subPt(p, origin), axis, angleRad));
}

function planePoint(plane: Plane, u: number, v: number): Vec3 {
  const o = toPt(plane.origin);
  const x = toPt(plane.x_axis);
  const y = toPt(plane.y_axis);
  return toVec3(addPt(o, addPt(scalePt(x, u), scalePt(y, v))));
}

function arcOnPlaneLocal(
  plane: Plane, radius: number, startDeg: number, endDeg: number, segments: number,
): CurveData {
  const seg = Math.max(1, segments);
  const points: Vec3[] = [];
  for (let i = 0; i <= seg; i += 1) {
    const angle = ((startDeg + ((endDeg - startDeg) * i) / seg) * Math.PI) / 180;
    points.push(planePoint(plane, radius * Math.cos(angle), radius * Math.sin(angle)));
  }
  return { points, closed: false, kind: "Arc" };
}

function circleOnPlaneLocal(plane: Plane, radius: number, segments: number): CurveData {
  const seg = Math.max(3, segments);
  const points: Vec3[] = [];
  for (let i = 0; i < seg; i += 1) {
    const angle = (i / seg) * Math.PI * 2;
    points.push(planePoint(plane, radius * Math.cos(angle), radius * Math.sin(angle)));
  }
  return { points, closed: true, kind: "Circle" };
}

function rectangleOnPlaneLocal(plane: Plane, width: number, depth: number): CurveData {
  const hw = width * 0.5;
  const hd = depth * 0.5;
  return {
    points: [
      planePoint(plane, -hw, -hd),
      planePoint(plane, hw, -hd),
      planePoint(plane, hw, hd),
      planePoint(plane, -hw, hd),
    ],
    closed: true,
    kind: "Rectangle",
  };
}

/** Drops a duplicated closing point (`first == last`) for closed loops. */
function effectivePointsVec(points: Vec3[], closed: boolean): Vec3[] {
  if (closed && points.length > 1) {
    const first = points[0] as Vec3;
    const last = points[points.length - 1] as Vec3;
    const dist = Math.hypot(first.x - last.x, first.y - last.y, first.z - last.z);
    if (dist < 1e-9) return points.slice(0, -1);
  }
  return points.map((p) => ({ x: p.x, y: p.y, z: p.z }));
}

type ParsePointsResult = { points: Vec3[] } | { error: string };

function parsePointsJson(text: string): ParsePointsResult {
  let parsed: unknown;
  try {
    parsed = JSON.parse(text) as unknown;
  } catch (e) {
    return { error: `invalid points_json: ${e instanceof Error ? e.message : String(e)}` };
  }
  if (!Array.isArray(parsed)) {
    return { error: "points_json must be a JSON array of points" };
  }
  const points: Vec3[] = [];
  const finiteCoord = (v: unknown): number | null =>
    typeof v === "number" && Number.isFinite(v) ? v : null;
  for (let index = 0; index < parsed.length; index += 1) {
    const item = parsed[index] as unknown;
    if (Array.isArray(item)) {
      if (item.length < 3) {
        return { error: `points_json point ${index} must have at least 3 coordinates` };
      }
      const coords: number[] = [];
      for (let axis = 0; axis < 3; axis += 1) {
        const c = finiteCoord(item[axis]);
        if (c === null) {
          return { error: `points_json point ${index} has a non-finite coordinate` };
        }
        coords.push(c);
      }
      points.push({ x: coords[0] as number, y: coords[1] as number, z: coords[2] as number });
    } else if (item !== null && typeof item === "object") {
      const map = item as Record<string, unknown>;
      const coords: number[] = [];
      let badKey: string | null = null;
      for (const key of ["x", "y", "z"]) {
        const c = finiteCoord(map[key]);
        if (c === null) {
          badKey = key;
          break;
        }
        coords.push(c);
      }
      if (badKey !== null) {
        return { error: `points_json point ${index} must have a finite "${badKey}"` };
      }
      points.push({ x: coords[0] as number, y: coords[1] as number, z: coords[2] as number });
    } else {
      return {
        error: `points_json point ${index} must be an [x,y,z] array or an {x,y,z} object`,
      };
    }
  }
  return { points };
}

function clampedUniformKnots(controlCount: number, degree: number): number[] {
  const knots = new Array<number>(controlCount + degree + 1).fill(0);
  if (controlCount > degree + 1) {
    for (let i = degree + 1; i < controlCount; i += 1) {
      knots[i] = (i - degree) / (controlCount - degree);
    }
  }
  for (let i = controlCount; i < controlCount + degree + 1; i += 1) knots[i] = 1;
  return knots;
}

function deBoorPt(knots: number[], control: Pt[], degreeIn: number, tIn: number): Pt {
  const n = control.length;
  if (n === 0) return [0, 0, 0];
  if (n === 1) return [...(control[0] as Pt)] as Pt;
  const degree = Math.min(degreeIn, n - 1);
  const t = Math.min(1, Math.max(0, tIn));
  let span = n - 1;
  for (let k = degree; k < n; k += 1) {
    if (t < (knots[k + 1] as number)) {
      span = k;
      break;
    }
  }
  if (t >= (knots[n] as number)) span = n - 1;
  const first = span - degree;
  const d: Pt[] = control.slice(first, span + 1).map((p) => [...p] as Pt);
  for (let r = 1; r <= degree; r += 1) {
    for (let i = span; i >= first + r; i -= 1) {
      const j = i - first;
      const denom = (knots[i + degree - r + 1] as number) - (knots[i] as number);
      const alpha = Math.abs(denom) < F64_EPSILON ? 0 : (t - (knots[i] as number)) / denom;
      const prev = d[j - 1] as Pt;
      const curr = d[j] as Pt;
      d[j] = [
        prev[0] * (1 - alpha) + curr[0] * alpha,
        prev[1] * (1 - alpha) + curr[1] * alpha,
        prev[2] * (1 - alpha) + curr[2] * alpha,
      ];
    }
  }
  return d[degree] as Pt;
}

function periodicCubicPt(control: Pt[], u: number): Pt {
  const n = control.length;
  const segment = Math.floor(u);
  const t = u - segment;
  const at = (index: number): Pt => control[(((index % n) + n) % n)] as Pt;
  const p0 = at(segment - 1);
  const p1 = at(segment);
  const p2 = at(segment + 1);
  const p3 = at(segment + 2);
  const t2 = t * t;
  const t3 = t2 * t;
  const w0 = (1 - 3 * t + 3 * t2 - t3) / 6;
  const w1 = (3 * t3 - 6 * t2 + 4) / 6;
  const w2 = (-3 * t3 + 3 * t2 + 3 * t + 1) / 6;
  const w3 = t3 / 6;
  return [
    p0[0] * w0 + p1[0] * w1 + p2[0] * w2 + p3[0] * w3,
    p0[1] * w0 + p1[1] * w1 + p2[1] * w2 + p3[1] * w3,
    p0[2] * w0 + p1[2] * w1 + p2[2] * w2 + p3[2] * w3,
  ];
}

/** Port of Rust `Curve::nurbs_cubic` (clamped De Boor / periodic cubic). */
function nurbsCubicCurve(controlPoints: Vec3[], samples: number, closed: boolean): CurveData {
  if (controlPoints.length === 0 || samples === 0) {
    return { points: [], closed, kind: "Nurbs" };
  }
  if (controlPoints.length === 1) {
    const p = controlPoints[0] as Vec3;
    return {
      points: Array.from({ length: samples }, () => ({ x: p.x, y: p.y, z: p.z })),
      closed,
      kind: "Nurbs",
    };
  }
  const control = controlPoints.map(toPt);
  let pts: Pt[];
  if (closed && control.length >= 4) {
    const n = control.length;
    pts = Array.from({ length: samples }, (_, i) => periodicCubicPt(control, (i / samples) * n));
  } else if (closed) {
    const degree = Math.min(control.length - 1, 3);
    const knots = clampedUniformKnots(control.length, degree);
    pts = Array.from({ length: samples }, (_, i) => deBoorPt(knots, control, degree, i / samples));
  } else {
    const degree = Math.min(control.length - 1, 3);
    const knots = clampedUniformKnots(control.length, degree);
    pts =
      samples === 1
        ? [deBoorPt(knots, control, degree, 0)]
        : Array.from({ length: samples }, (_, i) =>
            deBoorPt(knots, control, degree, i / (samples - 1)),
          );
  }
  return { points: pts.map(toVec3), closed, kind: "Nurbs" };
}

function rotateCurveAxisLocal(
  curve: CurveData, origin: Vec3, axis: Vec3, angleDeg: number,
): CurveData {
  const rad = (angleDeg * Math.PI) / 180;
  const o = toPt(origin);
  const a = toPt(axis);
  return {
    points: curve.points.map((p) => toVec3(rotatePointAxis(toPt(p), o, a, rad))),
    closed: curve.closed,
    kind: curve.kind,
  };
}

/* ===================================================================== */
/* Wave-O NURBS nodes: ports of tomo-nurbs ops.rs fillet / planar   */
/* offset / surface iso-curve / surface curvature over a grid surface    */
/* built from a CurveList (rows = curves across v, cols = along u).      */
/* ===================================================================== */

function isFiniteVecLocal(value: Vec3): boolean {
  return Number.isFinite(value.x) && Number.isFinite(value.y) && Number.isFinite(value.z);
}

function pinCurveListLocal(value: PinValue | undefined): CurveData[] {
  if (value?.kind === "CurveList") return value.value;
  if (value?.kind === "Curve") return [value.value];
  return [];
}

/** Port of Rust `nurbs_fillet_corner`: exact tangent points + rational
 * quadratic Bezier arc (weights [1, cos(theta/2), 1]), or null. */
function filletCornerLocal(
  p0: Vec3, corner: Vec3, p1: Vec3, radius: number, samplesIn: number,
): { curve: CurveData; t0: Vec3; t1: Vec3 } | null {
  if (!Number.isFinite(radius) || radius <= 0) return null;
  if (!isFiniteVecLocal(p0) || !isFiniteVecLocal(corner) || !isFiniteVecLocal(p1)) return null;
  const c = toPt(corner);
  const v0 = subPt(toPt(p0), c);
  const v1 = subPt(toPt(p1), c);
  const len0 = lengthPt(v0);
  const len1 = lengthPt(v1);
  if (!Number.isFinite(len0) || !Number.isFinite(len1) || len0 < 1e-12 || len1 < 1e-12) return null;
  const u0 = scalePt(v0, 1 / len0);
  const u1 = scalePt(v1, 1 / len1);
  const sinAlpha = lengthPt(crossPt(u0, u1));
  if (!Number.isFinite(sinAlpha) || sinAlpha < 1e-12) return null;
  const alpha = Math.acos(Math.min(1, Math.max(-1, dotPt(u0, u1))));
  if (!(alpha > 1e-12) || !(Math.PI - alpha > 1e-12)) return null;
  const tanHalf = Math.tan(0.5 * alpha);
  if (!Number.isFinite(tanHalf) || tanHalf <= 0) return null;
  const dist = radius / tanHalf;
  if (!Number.isFinite(dist) || dist <= 0 || dist > len0 || dist > len1) return null;
  const t0Pt = addPt(c, scalePt(u0, dist));
  const t1Pt = addPt(c, scalePt(u1, dist));
  const wMid = Math.cos(0.5 * (Math.PI - alpha));
  if (!Number.isFinite(wMid) || wMid <= 0) return null;
  const n = clampInt(samplesIn, 2, 512);
  const points: Vec3[] = [];
  for (let i = 0; i < n; i += 1) {
    const t = i / (n - 1);
    const mt = 1 - t;
    const a = mt * mt;
    const b = 2 * wMid * mt * t;
    const cc = t * t;
    const w = a + b + cc;
    points.push(toVec3(scalePt(addPt(addPt(scalePt(t0Pt, a), scalePt(c, b)), scalePt(t1Pt, cc)), 1 / w)));
  }
  return {
    curve: { points, closed: false, kind: "Nurbs" },
    t0: toVec3(t0Pt),
    t1: toVec3(t1Pt),
  };
}

/** Port of Rust `nurbs_offset_planar_curve`: XY left-normal
 * (-t_y, t_x, 0) offset (unit-X fallback), resampled polyline. */
function offsetCurveLocal(curve: CurveData, distanceIn: number, samplesIn: number): CurveData {
  if (curve.points.length === 0) return emptyCurveData();
  const distance = finiteOr(distanceIn, 0);
  const sampled = sampleCurveData(curve, clampInt(samplesIn, 2, 512));
  if (sampled.length === 0) return emptyCurveData();
  const points: Vec3[] = sampled.map((point, index) => {
    const prev = curve.closed
      ? sampled[(index - 1 + sampled.length) % sampled.length] as Vec3
      : sampled[Math.max(0, index - 1)] as Vec3;
    const next = curve.closed
      ? sampled[(index + 1) % sampled.length] as Vec3
      : sampled[Math.min(sampled.length - 1, index + 1)] as Vec3;
    const tx = next.x - prev.x;
    const ty = next.y - prev.y;
    const xyLen = Math.hypot(tx, ty);
    const usable = Number.isFinite(xyLen) && xyLen > 1e-14;
    const nx = usable ? -ty / xyLen : 1;
    const ny = usable ? tx / xyLen : 0;
    return { x: point.x + nx * distance, y: point.y + ny * distance, z: point.z };
  });
  return { points, closed: curve.closed, kind: curve.kind };
}

/** Grid over a CurveList: one resampled row (33 cols along u) per curve. */
function gridSurfaceLocal(curves: CurveData[]): Pt[][] | null {
  const rows: Pt[][] = [];
  for (const curve of curves) {
    if (curve.points.length === 0) continue;
    const pts = resampleSectionLocal(curve, 33);
    if (pts.length >= 2) rows.push(pts);
  }
  return rows.length >= 2 ? rows : null;
}

function catmullRomPtLocal(p0: Pt, p1: Pt, p2: Pt, p3: Pt, t: number): Pt {
  const t2 = t * t;
  const t3 = t2 * t;
  const component = (a: number, b: number, c: number, d: number): number =>
    0.5 * (2 * b + (-a + c) * t + (2 * a - 5 * b + 4 * c - d) * t2 + (-a + 3 * b - 3 * c + d) * t3);
  return [
    component(p0[0], p1[0], p2[0], p3[0]),
    component(p0[1], p1[1], p2[1], p3[1]),
    component(p0[2], p1[2], p2[2], p3[2]),
  ];
}

/** Bicubic Catmull-Rom evaluation of the grid surface at (u, v) in [0,1]^2. */
function evalGridSurfaceLocal(grid: Pt[][], uIn: number, vIn: number): Pt {
  const rows = grid.length;
  const cols = (grid[0] as Pt[]).length;
  const u = Math.min(1, Math.max(0, finiteOr(uIn, 0.5)));
  const v = Math.min(1, Math.max(0, finiteOr(vIn, 0.5)));
  const clampIndex = (index: number, maxIndex: number): number =>
    Math.min(maxIndex, Math.max(0, index));
  const colPos = u * (cols - 1);
  const rowPos = v * (rows - 1);
  const ci = Math.min(Math.floor(colPos), cols - 2);
  const ri = Math.min(Math.floor(rowPos), rows - 2);
  const ct = colPos - ci;
  const rt = rowPos - ri;
  const rowPoints: Pt[] = [];
  for (let rowOffset = -1; rowOffset <= 2; rowOffset += 1) {
    const row = grid[clampIndex(ri + rowOffset, rows - 1)] as Pt[];
    rowPoints.push(catmullRomPtLocal(
      row[clampIndex(ci - 1, cols - 1)] as Pt,
      row[ci] as Pt,
      row[ci + 1] as Pt,
      row[clampIndex(ci + 2, cols - 1)] as Pt,
      ct,
    ));
  }
  return catmullRomPtLocal(
    rowPoints[0] as Pt, rowPoints[1] as Pt, rowPoints[2] as Pt, rowPoints[3] as Pt, rt,
  );
}

/** Port of Rust `nurbs_surface_iso_curve` over the CurveList grid surface. */
function isoCurveLocal(
  curves: CurveData[], alongU: boolean, paramIn: number, samplesIn: number,
): CurveData {
  const grid = gridSurfaceLocal(curves);
  if (!grid) return emptyCurveData();
  const param = Math.min(1, Math.max(0, finiteOr(paramIn, 0.5)));
  const n = clampInt(samplesIn, 2, 512);
  const points: Vec3[] = [];
  for (let i = 0; i < n; i += 1) {
    const t = i / (n - 1);
    points.push(toVec3(alongU
      ? evalGridSurfaceLocal(grid, t, param)
      : evalGridSurfaceLocal(grid, param, t)));
  }
  return { points, closed: false, kind: "Nurbs" };
}

/** Port of Rust `nurbs_surface_curvature`: finite differences (h = 1e-4,
 * central interior / one-sided edges) of the CurveList grid surface. */
function curvatureSampleLocal(
  curves: CurveData[], uIn: number, vIn: number,
): { point: Vec3; normal: Vec3; gaussian: number; mean: number } | null {
  const grid = gridSurfaceLocal(curves);
  if (!grid) return null;
  const u = Math.min(1, Math.max(0, finiteOr(uIn, 0.5)));
  const v = Math.min(1, Math.max(0, finiteOr(vIn, 0.5)));
  const h = 1e-4;
  const s = (uu: number, vv: number): Pt => evalGridSurfaceLocal(grid, uu, vv);
  const firstU = (uu: number, vv: number): Pt => {
    if (uu - h >= 0 && uu + h <= 1) return scalePt(subPt(s(uu + h, vv), s(uu - h, vv)), 1 / (2 * h));
    if (uu - h < 0) {
      return scalePt(
        addPt(scalePt(s(uu, vv), -3), addPt(scalePt(s(uu + h, vv), 4), scalePt(s(uu + 2 * h, vv), -1))),
        1 / (2 * h),
      );
    }
    return scalePt(
      addPt(scalePt(s(uu, vv), 3), addPt(scalePt(s(uu - h, vv), -4), scalePt(s(uu - 2 * h, vv), 1))),
      1 / (2 * h),
    );
  };
  const firstV = (uu: number, vv: number): Pt => {
    if (vv - h >= 0 && vv + h <= 1) return scalePt(subPt(s(uu, vv + h), s(uu, vv - h)), 1 / (2 * h));
    if (vv - h < 0) {
      return scalePt(
        addPt(scalePt(s(uu, vv), -3), addPt(scalePt(s(uu, vv + h), 4), scalePt(s(uu, vv + 2 * h), -1))),
        1 / (2 * h),
      );
    }
    return scalePt(
      addPt(scalePt(s(uu, vv), 3), addPt(scalePt(s(uu, vv - h), -4), scalePt(s(uu, vv - 2 * h), 1))),
      1 / (2 * h),
    );
  };
  const secondU = (uu: number, vv: number): Pt => {
    if (uu - h >= 0 && uu + h <= 1) {
      return scalePt(addPt(addPt(s(uu + h, vv), s(uu - h, vv)), scalePt(s(uu, vv), -2)), 1 / (h * h));
    }
    if (uu - h < 0) {
      return scalePt(
        addPt(scalePt(s(uu, vv), 1), addPt(scalePt(s(uu + h, vv), -2), s(uu + 2 * h, vv))),
        1 / (h * h),
      );
    }
    return scalePt(
      addPt(scalePt(s(uu, vv), 1), addPt(scalePt(s(uu - h, vv), -2), s(uu - 2 * h, vv))),
      1 / (h * h),
    );
  };
  const secondV = (uu: number, vv: number): Pt => {
    if (vv - h >= 0 && vv + h <= 1) {
      return scalePt(addPt(addPt(s(uu, vv + h), s(uu, vv - h)), scalePt(s(uu, vv), -2)), 1 / (h * h));
    }
    if (vv - h < 0) {
      return scalePt(
        addPt(scalePt(s(uu, vv), 1), addPt(scalePt(s(uu, vv + h), -2), s(uu, vv + 2 * h))),
        1 / (h * h),
      );
    }
    return scalePt(
      addPt(scalePt(s(uu, vv), 1), addPt(scalePt(s(uu, vv - h), -2), s(uu, vv - 2 * h))),
      1 / (h * h),
    );
  };
  const mixedUv = (): Pt => {
    if (v - h >= 0 && v + h <= 1) return scalePt(subPt(firstU(u, v + h), firstU(u, v - h)), 1 / (2 * h));
    if (v - h < 0) {
      return scalePt(
        addPt(scalePt(firstU(u, v), -3), addPt(scalePt(firstU(u, v + h), 4), scalePt(firstU(u, v + 2 * h), -1))),
        1 / (2 * h),
      );
    }
    return scalePt(
      addPt(scalePt(firstU(u, v), 3), addPt(scalePt(firstU(u, v - h), -4), scalePt(firstU(u, v - 2 * h), 1))),
      1 / (2 * h),
    );
  };
  const su = firstU(u, v);
  const sv = firstV(u, v);
  const cross = crossPt(su, sv);
  const crossLen = lengthPt(cross);
  const normalPt: Pt = Number.isFinite(crossLen) && crossLen > 0 ? scalePt(cross, 1 / crossLen) : [0, 0, 1];
  const point = toVec3(s(u, v));
  const normal = toVec3(normalPt);
  const e = dotPt(su, su);
  const f = dotPt(su, sv);
  const g = dotPt(sv, sv);
  const det = e * g - f * f;
  if (!Number.isFinite(det) || Math.abs(det) <= 1e-300 || !Number.isFinite(e) || !Number.isFinite(g)) {
    return { point, normal, gaussian: 0, mean: 0 };
  }
  const l = dotPt(secondU(u, v), normalPt);
  const m = dotPt(mixedUv(), normalPt);
  const nn = dotPt(secondV(u, v), normalPt);
  const gaussian = (l * nn - m * m) / det;
  const mean = (e * nn - 2 * f * m + g * l) / (2 * det);
  return {
    point,
    normal,
    gaussian: Number.isFinite(gaussian) ? gaussian : 0,
    mean: Number.isFinite(mean) ? mean : 0,
  };
}

function rotateMeshAxisLocal(
  mesh: TriMeshData, origin: Vec3, axis: Vec3, angleDeg: number,
): TriMeshData {
  const result = cloneMesh(mesh);
  const rad = (angleDeg * Math.PI) / 180;
  const o = toPt(origin);
  const a = toPt(axis);
  result.positions = result.positions.map((p) => rotatePointAxis(p, o, a, rad));
  result.normals = result.normals.map((p) => rotateVectorAxis(p, a, rad));
  result.edges = result.edges.map((p) => rotatePointAxis(p, o, a, rad));
  return result;
}

function isFinitePt(p: Pt): boolean {
  return Number.isFinite(p[0]) && Number.isFinite(p[1]) && Number.isFinite(p[2]);
}

function distPt(a: Pt, b: Pt): number {
  return Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]);
}

function normalizePtExact(a: Pt): Pt {
  const len = lengthPt(a);
  if (len === 0 || !Number.isFinite(len)) return [0, 0, 0];
  return [a[0] / len, a[1] / len, a[2] / len];
}

function arbitraryPerpendicularPt(tangent: Pt): Pt {
  const helper: Pt = Math.abs(dotPt(tangent, [0, 0, 1])) < 0.9 ? [0, 0, 1] : [1, 0, 0];
  const perp = normalizePtExact(crossPt(helper, tangent));
  return perp[0] === 0 && perp[1] === 0 && perp[2] === 0 ? [1, 0, 0] : perp;
}

type MeshBuildResult = { mesh: TriMeshData } | { error: string };

function resolveEndDimension(value: number, fallback: number): number | string {
  if (value > 0 && Number.isFinite(value)) return value;
  if (value <= 0) return fallback;
  return "beam end dimensions must be positive, <= 0, or finite";
}

/** Port of Rust `beam_between` (watertight tapered box-beam). */
function beamBetweenMesh(
  start: Vec3, end: Vec3, width: number, depth: number,
  endWidthIn: number, endDepthIn: number,
): MeshBuildResult {
  const s = toPt(start);
  const e = toPt(end);
  if (!isFinitePt(s) || !isFinitePt(e)) return { error: "beam endpoints must be finite" };
  if (!Number.isFinite(width) || width <= 0 || !Number.isFinite(depth) || depth <= 0) {
    return { error: "beam width and depth must be positive and finite" };
  }
  const endWidth = resolveEndDimension(endWidthIn, width);
  if (typeof endWidth === "string") return { error: endWidth };
  const endDepth = resolveEndDimension(endDepthIn, depth);
  if (typeof endDepth === "string") return { error: endDepth };
  const axis = subPt(e, s);
  const length = lengthPt(axis);
  if (!Number.isFinite(length) || length < 1e-12) {
    return { error: "beam endpoints must be distinct" };
  }
  const tangent: Pt = [axis[0] / length, axis[1] / length, axis[2] / length];
  const upHint: Pt = Math.abs(dotPt(tangent, [0, 0, 1])) > 0.9 ? [1, 0, 0] : [0, 0, 1];
  const side = normalizePtExact(crossPt(upHint, tangent));
  const up = crossPt(tangent, side);
  const corners = (center: Pt, w: number, d: number): Pt[] => {
    const hw = w * 0.5;
    const hd = d * 0.5;
    return [
      subPt(subPt(center, scalePt(side, hw)), scalePt(up, hd)),
      subPt(addPt(center, scalePt(side, hw)), scalePt(up, hd)),
      addPt(addPt(center, scalePt(side, hw)), scalePt(up, hd)),
      addPt(subPt(center, scalePt(side, hw)), scalePt(up, hd)),
    ];
  };
  const c = corners(s, width, depth);
  const en = corners(e, endWidth, endDepth);
  const mesh = emptyMeshData("Beam");
  addQuad(mesh, c[0] as Pt, c[1] as Pt, en[1] as Pt, en[0] as Pt);
  addQuad(mesh, c[1] as Pt, c[2] as Pt, en[2] as Pt, en[1] as Pt);
  addQuad(mesh, c[2] as Pt, c[3] as Pt, en[3] as Pt, en[2] as Pt);
  addQuad(mesh, c[3] as Pt, c[0] as Pt, en[0] as Pt, en[3] as Pt);
  addQuad(mesh, c[0] as Pt, c[3] as Pt, c[2] as Pt, c[1] as Pt);
  addQuad(mesh, en[0] as Pt, en[1] as Pt, en[2] as Pt, en[3] as Pt);
  for (let i = 0; i < 4; i += 1) {
    const next = (i + 1) % 4;
    addEdge(mesh, c[i] as Pt, c[next] as Pt);
    addEdge(mesh, en[i] as Pt, en[next] as Pt);
    addEdge(mesh, c[i] as Pt, en[i] as Pt);
  }
  return { mesh };
}

function dedupeConsecutivePt(points: Pt[], closed: boolean): Pt[] {
  const out: Pt[] = [];
  for (const point of points) {
    const last = out[out.length - 1];
    if (!last || distPt(last, point) > 1e-12) out.push(point);
  }
  if (closed) {
    while (out.length > 1 && distPt(out[0] as Pt, out[out.length - 1] as Pt) <= 1e-12) {
      out.pop();
    }
  }
  return out;
}

/** Port of Rust `sweep_rect_along_curve` (parallel-transport frames). */
function sweepRectMesh(
  curve: CurveData, width: number, depth: number, upHintVec: Vec3,
): MeshBuildResult {
  if (!Number.isFinite(width) || width <= 0 || !Number.isFinite(depth) || depth <= 0) {
    return { error: "sweep width and depth must be positive and finite" };
  }
  const upHint = toPt(upHintVec);
  if (!isFinitePt(upHint)) return { error: "sweep up hint must be finite" };
  const rawVec = effectivePointsVec(curve.points, curve.closed);
  const raw = rawVec.map(toPt);
  if (raw.length === 0 || raw.some((p) => !isFinitePt(p))) {
    return { error: "sweep curve points must be finite and non-empty" };
  }
  const spine = dedupeConsecutivePt(raw, curve.closed);
  const closedLoop = curve.closed && spine.length >= 3;
  if (curve.closed && !closedLoop) {
    return { error: "closed sweep curve needs at least 3 distinct points" };
  }
  if (spine.length < 2) return { error: "sweep curve needs at least 2 distinct points" };
  const count = spine.length;
  let totalLength = 0;
  for (let i = 0; i + 1 < count; i += 1) {
    totalLength += distPt(spine[i] as Pt, spine[i + 1] as Pt);
  }
  if (closedLoop) totalLength += distPt(spine[count - 1] as Pt, spine[0] as Pt);
  if (!Number.isFinite(totalLength) || totalLength < 1e-12) {
    return { error: "sweep curve must have positive length" };
  }
  const tangents: Pt[] = [];
  for (let i = 0; i < count; i += 1) {
    const prev = closedLoop
      ? (spine[(i + count - 1) % count] as Pt)
      : (spine[Math.max(0, i - 1)] as Pt);
    const next = closedLoop
      ? (spine[(i + 1) % count] as Pt)
      : (spine[Math.min(count - 1, i + 1)] as Pt);
    let tangent = normalizePtExact(subPt(next, prev));
    if (tangent[0] === 0 && tangent[1] === 0 && tangent[2] === 0) {
      tangent = tangents[tangents.length - 1] ?? [0, 0, 1];
    }
    tangents.push(tangent);
  }
  const seedHint: Pt =
    lengthPt(upHint) < 1e-12 ? [0, 0, 1] : normalizePtExact(upHint);
  const t0 = tangents[0] as Pt;
  const projected = subPt(seedHint, scalePt(t0, dotPt(seedHint, t0)));
  const up0 =
    lengthPt(projected) > 1e-12 ? normalizePtExact(projected) : arbitraryPerpendicularPt(t0);
  const side0 = normalizePtExact(crossPt(up0, t0));
  const sides: Pt[] = [side0];
  const ups: Pt[] = [crossPt(t0, side0)];
  for (let i = 1; i < count; i += 1) {
    const prevT = tangents[i - 1] as Pt;
    const currT = tangents[i] as Pt;
    const axis = crossPt(prevT, currT);
    const sin = lengthPt(axis);
    const cos = Math.min(1, Math.max(-1, dotPt(prevT, currT)));
    const prevSide = sides[i - 1] as Pt;
    const transported = sin > 1e-8 ? rotateVectorAxis(prevSide, axis, Math.atan2(sin, cos)) : prevSide;
    const orthogonal = subPt(transported, scalePt(currT, dotPt(transported, currT)));
    const side = lengthPt(orthogonal) > 1e-8 ? normalizePtExact(orthogonal) : arbitraryPerpendicularPt(currT);
    sides.push(side);
    ups.push(crossPt(currT, side));
  }
  const hw = width * 0.5;
  const hd = depth * 0.5;
  const rings: Pt[][] = spine.map((point, i) => {
    const side = sides[i] as Pt;
    const up = ups[i] as Pt;
    return [
      subPt(subPt(point, scalePt(side, hw)), scalePt(up, hd)),
      subPt(addPt(point, scalePt(side, hw)), scalePt(up, hd)),
      addPt(addPt(point, scalePt(side, hw)), scalePt(up, hd)),
      addPt(subPt(point, scalePt(side, hw)), scalePt(up, hd)),
    ];
  });
  const steps: Array<[number, number]> = closedLoop
    ? Array.from({ length: count }, (_, i) => [i, (i + 1) % count] as [number, number])
    : Array.from({ length: count - 1 }, (_, i) => [i, i + 1] as [number, number]);
  const mesh = emptyMeshData("Sweep");
  for (const [sIdx, tIdx] of steps) {
    const rs = rings[sIdx] as Pt[];
    const rt = rings[tIdx] as Pt[];
    for (let j = 0; j < 4; j += 1) {
      const next = (j + 1) % 4;
      addQuad(mesh, rs[j] as Pt, rs[next] as Pt, rt[next] as Pt, rt[j] as Pt);
    }
  }
  if (!closedLoop) {
    const first = rings[0] as Pt[];
    const last = rings[count - 1] as Pt[];
    addQuad(mesh, first[0] as Pt, first[3] as Pt, first[2] as Pt, first[1] as Pt);
    addQuad(mesh, last[0] as Pt, last[1] as Pt, last[2] as Pt, last[3] as Pt);
  }
  for (const [sIdx, tIdx] of steps) {
    const rs = rings[sIdx] as Pt[];
    const rt = rings[tIdx] as Pt[];
    for (let j = 0; j < 4; j += 1) addEdge(mesh, rs[j] as Pt, rt[j] as Pt);
  }
  for (const ring of rings) {
    for (let j = 0; j < 4; j += 1) addEdge(mesh, ring[j] as Pt, ring[(j + 1) % 4] as Pt);
  }
  return { mesh };
}

/** Port of Rust `Curve::sample` (arc-length resampling). */
function sampleCurveData(curve: CurveData, count: number): Vec3[] {
  const pts = effectivePointsVec(curve.points, curve.closed);
  if (pts.length === 0 || count === 0) return [];
  const first = pts[0] as Vec3;
  if (count === 1 || pts.length === 1) {
    return Array.from({ length: count }, () => ({ x: first.x, y: first.y, z: first.z }));
  }
  const segs: Array<[Vec3, Vec3]> = [];
  for (let i = 0; i + 1 < pts.length; i += 1) segs.push([pts[i] as Vec3, pts[i + 1] as Vec3]);
  if (curve.closed && pts.length >= 3) segs.push([pts[pts.length - 1] as Vec3, first]);
  const segLen = (s: [Vec3, Vec3]): number =>
    Math.hypot(s[1].x - s[0].x, s[1].y - s[0].y, s[1].z - s[0].z);
  const total = segs.reduce((acc, s) => acc + segLen(s), 0);
  if (total <= F64_EPSILON) {
    return Array.from({ length: count }, () => ({ x: first.x, y: first.y, z: first.z }));
  }
  const starts: number[] = [];
  let acc = 0;
  for (const s of segs) {
    starts.push(acc);
    acc += segLen(s);
  }
  const out: Vec3[] = [];
  for (let i = 0; i < count; i += 1) {
    const target = curve.closed ? (total * i) / count : (total * i) / (count - 1);
    let sIdx = segs.length - 1;
    for (let idx = 0; idx < segs.length; idx += 1) {
      if (target <= (starts[idx] as number) + segLen(segs[idx] as [Vec3, Vec3]) || idx === segs.length - 1) {
        sIdx = idx;
        break;
      }
    }
    const seg = segs[sIdx] as [Vec3, Vec3];
    const len = segLen(seg);
    if (len <= F64_EPSILON) {
      out.push({ x: seg[0].x, y: seg[0].y, z: seg[0].z });
    } else {
      const t = Math.min(1, Math.max(0, (target - (starts[sIdx] as number)) / len));
      out.push({
        x: seg[0].x + (seg[1].x - seg[0].x) * t,
        y: seg[0].y + (seg[1].y - seg[0].y) * t,
        z: seg[0].z + (seg[1].z - seg[0].z) * t,
      });
    }
  }
  return out;
}

function addCapFanLocal(mesh: TriMeshData, ring: Pt[], flip: boolean): void {
  if (ring.length < 3) return;
  const center = centroidPt(ring);
  for (let i = 0; i < ring.length; i += 1) {
    const a = ring[i] as Pt;
    const b = ring[(i + 1) % ring.length] as Pt;
    if (flip) addTri(mesh, center, b, a);
    else addTri(mesh, center, a, b);
  }
}

/** Port of Rust `loft_sections` (index-matched or arc-length-resampled). */
function loftSectionsMesh(sections: CurveData[], capEnds: boolean, preserveRectangles = false): MeshBuildResult {
  if (sections.length < 2) return { error: "loft needs at least two sections" };
  for (const section of sections) {
    if (
      section.points.length === 0 ||
      section.points.some((p) => !Number.isFinite(p.x) || !Number.isFinite(p.y) || !Number.isFinite(p.z))
    ) {
      return { error: "loft section points must be finite and non-empty" };
    }
  }
  const allClosed = sections.every((c) => c.closed);
  const anyClosed = sections.some((c) => c.closed);
  if (allClosed !== anyClosed) {
    return { error: "loft sections must be all open or all closed" };
  }
  const rawRings: Vec3[][] = sections.map((c) => effectivePointsVec(c.points, c.closed));
  for (const ring of rawRings) {
    if (allClosed && ring.length < 3) {
      return { error: "closed loft sections need at least 3 points" };
    }
    if (!allClosed && ring.length < 2) {
      return { error: "open loft sections need at least 2 points" };
    }
  }
  const uniformCount = rawRings.every((ring) => ring.length === (rawRings[0] as Vec3[]).length);
  const ringsVec: Vec3[][] = uniformCount
    ? rawRings
    : sections.map((c, i) => {
        const n = Math.max(...rawRings.map(r => r.length));
        return (preserveRectangles ? rectangleLoftRing(c, rawRings[i], n) : null) ?? sampleCurveData(c, n);
      });
  const target = (ringsVec[0] as Vec3[]).length;
  if (target === 0 || ringsVec.some((ring) => ring.length !== target)) {
    return { error: "loft sections could not be resampled to a common count" };
  }
  const rings: Pt[][] = ringsVec.map((ring) => ring.map(toPt));
  const centroidOf = (ring: Pt[]): Pt => centroidPt(ring);
  let flip = false;
  if (allClosed) {
    const firstNormal = twiceAreaVector(rings[0] as Pt[]);
    if (lengthPt(firstNormal) < 1e-12) {
      return { error: "first loft section is degenerate" };
    }
    const loftDir = subPt(
      centroidOf(rings[rings.length - 1] as Pt[]),
      centroidOf(rings[0] as Pt[]),
    );
    if (lengthPt(loftDir) < 1e-12) {
      return { error: "loft first and last sections coincide" };
    }
    flip = dotPt(firstNormal, loftDir) < 0;
  }
  const pairs: Array<[number, number]> = allClosed
    ? Array.from({ length: target }, (_, i) => [i, (i + 1) % target] as [number, number])
    : Array.from({ length: target - 1 }, (_, i) => [i, i + 1] as [number, number]);
  const mesh = emptyMeshData("Loft");
  for (let band = 0; band + 1 < rings.length; band += 1) {
    const ra = rings[band] as Pt[];
    const rb = rings[band + 1] as Pt[];
    for (const [i, j] of pairs) {
      const a = ra[i] as Pt;
      const b = ra[j] as Pt;
      const cPt = rb[j] as Pt;
      const dPt = rb[i] as Pt;
      if (flip) addQuad(mesh, a, dPt, cPt, b);
      else addQuad(mesh, a, b, cPt, dPt);
    }
  }
  if (allClosed && capEnds) {
    const bottom = rings[0] as Pt[];
    const top = rings[rings.length - 1] as Pt[];
    if (flip) {
      addCapFanLocal(mesh, bottom, false);
      addCapFanLocal(mesh, top, true);
    } else {
      addCapFanLocal(mesh, bottom, true);
      addCapFanLocal(mesh, top, false);
    }
  }
  for (const ring of rings) {
    for (const [i, j] of pairs) addEdge(mesh, ring[i] as Pt, ring[j] as Pt);
  }
  for (let band = 0; band + 1 < rings.length; band += 1) {
    const ra = rings[band] as Pt[];
    const rb = rings[band + 1] as Pt[];
    for (let k = 0; k < target; k += 1) addEdge(mesh, ra[k] as Pt, rb[k] as Pt);
  }
  if (mesh.indices.length === 0) return { error: "loft produced no triangles" };
  return { mesh };
}

/* ---- Wave-J browser parity: PBR material, booleans, slice, sweep, ---- */
/* ---- glass curtain and block instance arrays.                     ---- */

function clamp01Local(value: number, fallback: number): number {
  return Math.min(1, Math.max(0, finiteOr(value, fallback)));
}

/** Copies PBR fields (opacity/roughness/metalness) when the source defines them. */
function copyPbrLocal(source: TriMeshData, target: TriMeshData): void {
  if (source.opacity !== undefined) target.opacity = source.opacity;
  if (source.roughness !== undefined) target.roughness = source.roughness;
  if (source.metalness !== undefined) target.metalness = source.metalness;
}

function applyPbrLocal(
  mesh: TriMeshData, opacity: number, roughness: number, metalness: number,
): TriMeshData {
  mesh.opacity = clamp01Local(opacity, 1);
  mesh.roughness = clamp01Local(roughness, 0.55);
  mesh.metalness = clamp01Local(metalness, 0);
  return mesh;
}

type BBoxLocal = { min: Pt; max: Pt };

function meshBBoxLocal(mesh: TriMeshData): BBoxLocal | null {
  if (mesh.positions.length === 0) return null;
  const min: Pt = [Infinity, Infinity, Infinity];
  const max: Pt = [-Infinity, -Infinity, -Infinity];
  for (const p of mesh.positions) {
    for (let axis = 0; axis < 3; axis += 1) {
      const v = p[axis] as number;
      if (v < (min[axis] as number)) min[axis] = v;
      if (v > (max[axis] as number)) max[axis] = v;
    }
  }
  return { min, max };
}

function centroidInBBoxLocal(c: Pt, bbox: BBoxLocal): boolean {
  return (
    c[0] >= bbox.min[0] && c[0] <= bbox.max[0] &&
    c[1] >= bbox.min[1] && c[1] <= bbox.max[1] &&
    c[2] >= bbox.min[2] && c[2] <= bbox.max[2]
  );
}

/** Browser CSG fallback: keep source triangles whose centroid is in/out of bbox. */
function filterTrianglesByBBoxLocal(
  source: TriMeshData, bbox: BBoxLocal | null, keepInside: boolean,
): TriMeshData {
  const mesh = emptyMeshData(source.name);
  mesh.color = [...source.color] as [number, number, number];
  copyPbrLocal(source, mesh);
  if (!bbox) return mesh;
  for (let i = 0; i + 2 < source.indices.length; i += 3) {
    const a = source.positions[source.indices[i] as number];
    const b = source.positions[source.indices[i + 1] as number];
    const c = source.positions[source.indices[i + 2] as number];
    if (!a || !b || !c) continue;
    const centroid: Pt = [
      (a[0] + b[0] + c[0]) / 3,
      (a[1] + b[1] + c[1]) / 3,
      (a[2] + b[2] + c[2]) / 3,
    ];
    if (centroidInBBoxLocal(centroid, bbox) === keepInside) addTri(mesh, a, b, c);
  }
  return mesh;
}

function booleanFallbackLocal(
  a: TriMeshData, b: TriMeshData, op: "union" | "difference" | "intersection",
): TriMeshData {
  const meshOp = op === "union" ? "Union" : op === "difference" ? "Difference" : "Intersection";
  return meshCsg(meshOp, a, b);
}

function clipPolygonByPlaneLocal(
  polygon: Pt[], origin: Pt, normal: Pt, keepPositive: boolean,
): Pt[] {
  if (polygon.length === 0) return [];
  const signed = (p: Pt): number => dotPt(subPt(p, origin), normal);
  const inside = (p: Pt): boolean => (keepPositive ? signed(p) >= 0 : signed(p) <= 0);
  const out: Pt[] = [];
  let prev = polygon[polygon.length - 1] as Pt;
  let prevIn = inside(prev);
  let prevD = signed(prev);
  for (const curr of polygon) {
    const currIn = inside(curr);
    const currD = signed(curr);
    if (currIn !== prevIn) {
      const denom = prevD - currD;
      const t = Math.abs(denom) > 1e-30 ? prevD / denom : 0;
      out.push([
        prev[0] + (curr[0] - prev[0]) * t,
        prev[1] + (curr[1] - prev[1]) * t,
        prev[2] + (curr[2] - prev[2]) * t,
      ]);
    }
    if (currIn) out.push(curr);
    prev = curr;
    prevIn = currIn;
    prevD = currD;
  }
  return out;
}

/** Clips every triangle by (origin, normal) into front (normal side) / back. */
function slicePlaneMeshesLocal(
  source: TriMeshData, originVec: Vec3, normalVec: Vec3, cap: boolean,
): { front: TriMeshData; back: TriMeshData } {
  const origin = toPt(originVec);
  const rawNormal = toPt(normalVec);
  const len = lengthPt(rawNormal);
  if (!Number.isFinite(len) || len < 1e-12 || !isFinitePt(origin)) {
    const front = cloneMesh(source);
    const back = emptyMeshData(source.name);
    back.color = [...source.color] as [number, number, number];
    copyPbrLocal(source, back);
    return { front, back };
  }
  const normal: Pt = [rawNormal[0] / len, rawNormal[1] / len, rawNormal[2] / len];
  const front = emptyMeshData(source.name ? `${source.name} Front` : "Slice Front");
  const back = emptyMeshData(source.name ? `${source.name} Back` : "Slice Back");
  for (const mesh of [front, back]) {
    mesh.color = [...source.color] as [number, number, number];
    copyPbrLocal(source, mesh);
  }
  const capPoints: Pt[] = [];
  const pushCapPoint = (p: Pt): void => {
    if (!capPoints.some((q) => distPt(q, p) > 1e-9)) capPoints.push(p);
  };
  for (let i = 0; i + 2 < source.indices.length; i += 3) {
    const a = source.positions[source.indices[i] as number];
    const b = source.positions[source.indices[i + 1] as number];
    const c = source.positions[source.indices[i + 2] as number];
    if (!a || !b || !c) continue;
    const tri: Pt[] = [a, b, c];
    for (let e = 0; e < 3; e += 1) {
      const p = tri[e] as Pt;
      const q = tri[(e + 1) % 3] as Pt;
      const dp = dotPt(subPt(p, origin), normal);
      const dq = dotPt(subPt(q, origin), normal);
      if ((dp > 0 && dq < 0) || (dp < 0 && dq > 0)) {
        const t = dp / (dp - dq);
        pushCapPoint([
          p[0] + (q[0] - p[0]) * t,
          p[1] + (q[1] - p[1]) * t,
          p[2] + (q[2] - p[2]) * t,
        ]);
      }
    }
    const frontPoly = clipPolygonByPlaneLocal(tri, origin, normal, true);
    for (let k = 1; k + 1 < frontPoly.length; k += 1) {
      addTri(front, frontPoly[0] as Pt, frontPoly[k] as Pt, frontPoly[k + 1] as Pt);
    }
    const backPoly = clipPolygonByPlaneLocal(tri, origin, normal, false);
    for (let k = 1; k + 1 < backPoly.length; k += 1) {
      addTri(back, backPoly[0] as Pt, backPoly[k] as Pt, backPoly[k + 1] as Pt);
    }
  }
  if (cap && capPoints.length >= 3) {
    const centerRaw = centroidPt(capPoints);
    const off = dotPt(subPt(centerRaw, origin), normal);
    const center: Pt = subPt(centerRaw, scalePt(normal, off));
    const uAxis = arbitraryPerpendicularPt(normal);
    const vAxis = crossPt(normal, uAxis);
    const sorted = [...capPoints].sort((p, q) => {
      const ap = Math.atan2(dotPt(subPt(p, center), vAxis), dotPt(subPt(p, center), uAxis));
      const aq = Math.atan2(dotPt(subPt(q, center), vAxis), dotPt(subPt(q, center), uAxis));
      return ap - aq;
    });
    for (let k = 0; k < sorted.length; k += 1) {
      const p = sorted[k] as Pt;
      const q = sorted[(k + 1) % sorted.length] as Pt;
      addTri(front, center, p, q);
      addTri(back, center, q, p);
    }
  }
  return { front, back };
}

function parseProfileJsonLocal(text: string): { profile: [number, number][] } | { error: string } {
  let parsed: unknown;
  try {
    parsed = JSON.parse(text) as unknown;
  } catch (e) {
    return { error: `invalid profile_xy_json: ${e instanceof Error ? e.message : String(e)}` };
  }
  if (!Array.isArray(parsed)) return { error: "profile_xy_json must be a JSON array of [x,y] points" };
  const profile: [number, number][] = [];
  const finiteCoord = (v: unknown): number | null =>
    typeof v === "number" && Number.isFinite(v) ? v : null;
  for (let index = 0; index < parsed.length; index += 1) {
    const item = parsed[index] as unknown;
    if (Array.isArray(item)) {
      const x = finiteCoord(item[0]);
      const y = finiteCoord(item[1]);
      if (x === null || y === null) {
        return { error: `profile_xy_json point ${index} must have finite x and y coordinates` };
      }
      profile.push([x, y]);
    } else if (item !== null && typeof item === "object") {
      const map = item as Record<string, unknown>;
      const x = finiteCoord(map.x);
      const y = finiteCoord(map.y);
      if (x === null || y === null) {
        return { error: `profile_xy_json point ${index} must have finite "x" and "y"` };
      }
      profile.push([x, y]);
    } else {
      return { error: `profile_xy_json point ${index} must be an [x,y] array or an {x,y} object` };
    }
  }
  return { profile };
}

/**
 * Mirrors Rust `sweep_profile_along_path`: the 2D profile is swept along the
 * path with parallel-transport frames, horizontal miter scaling at corners
 * (1 / cos(half-angle) along the corner bisector) and fan end caps.
 */
function sweepProfileMeshLocal(
  profile: [number, number][], pathInput: Pt[], closedPath: boolean, upVec: Vec3,
): MeshBuildResult {
  if (profile.length < 2 || profile.some(([x, y]) => !Number.isFinite(x) || !Number.isFinite(y))) {
    return { error: "sweep profile needs at least 2 finite [x,y] points" };
  }
  if (pathInput.some((p) => !isFinitePt(p))) {
    return { error: "sweep path points must be finite" };
  }
  const spine = dedupeConsecutivePt(pathInput, closedPath);
  const closedLoop = closedPath && spine.length >= 3;
  if (closedPath && !closedLoop) return { error: "closed sweep path needs at least 3 distinct points" };
  if (spine.length < 2) return { error: "sweep path needs at least 2 distinct points" };
  const count = spine.length;
  const tangents: Pt[] = [];
  for (let i = 0; i < count; i += 1) {
    const prev = closedLoop ? (spine[(i + count - 1) % count] as Pt) : (spine[Math.max(0, i - 1)] as Pt);
    const next = closedLoop ? (spine[(i + 1) % count] as Pt) : (spine[Math.min(count - 1, i + 1)] as Pt);
    let tangent = normalizePtExact(subPt(next, prev));
    if (tangent[0] === 0 && tangent[1] === 0 && tangent[2] === 0) {
      tangent = tangents[tangents.length - 1] ?? [0, 0, 1];
    }
    tangents.push(tangent);
  }
  const upHintRaw = toPt(upVec);
  const seedHint: Pt = lengthPt(upHintRaw) < 1e-12 ? [0, 0, 1] : normalizePtExact(upHintRaw);
  const t0 = tangents[0] as Pt;
  const projected = subPt(seedHint, scalePt(t0, dotPt(seedHint, t0)));
  const up0 = lengthPt(projected) > 1e-12 ? normalizePtExact(projected) : arbitraryPerpendicularPt(t0);
  const side0 = normalizePtExact(crossPt(up0, t0));
  const sides: Pt[] = [side0];
  const ups: Pt[] = [crossPt(t0, side0)];
  for (let i = 1; i < count; i += 1) {
    const prevT = tangents[i - 1] as Pt;
    const currT = tangents[i] as Pt;
    const axis = crossPt(prevT, currT);
    const sin = lengthPt(axis);
    const cos = Math.min(1, Math.max(-1, dotPt(prevT, currT)));
    const prevSide = sides[i - 1] as Pt;
    const transported = sin > 1e-8 ? rotateVectorAxis(prevSide, axis, Math.atan2(sin, cos)) : prevSide;
    const orthogonal = subPt(transported, scalePt(currT, dotPt(transported, currT)));
    const side = lengthPt(orthogonal) > 1e-8 ? normalizePtExact(orthogonal) : arbitraryPerpendicularPt(currT);
    sides.push(side);
    ups.push(crossPt(currT, side));
  }
  const rings: Pt[][] = spine.map((point, i) => {
    let miter = 1;
    const isCorner = closedLoop || (i > 0 && i < count - 1);
    if (isCorner) {
      const prevPt = spine[(i + count - 1) % count] as Pt;
      const inDir = normalizePtExact(subPt(point, prevPt));
      const cosHalf = dotPt(tangents[i] as Pt, inDir);
      if (cosHalf > 1e-6) miter = Math.min(1 / cosHalf, 4);
    }
    const side = sides[i] as Pt;
    const upFrame = ups[i] as Pt;
    return profile.map(([px, py]) =>
      addPt(point, addPt(scalePt(side, px * miter), scalePt(upFrame, py * miter))));
  });
  const steps: Array<[number, number]> = closedLoop
    ? Array.from({ length: count }, (_, i) => [i, (i + 1) % count] as [number, number])
    : Array.from({ length: count - 1 }, (_, i) => [i, i + 1] as [number, number]);
  const mesh = emptyMeshData("Sweep Profile");
  const ringSize = profile.length;
  for (const [sIdx, tIdx] of steps) {
    const rs = rings[sIdx] as Pt[];
    const rt = rings[tIdx] as Pt[];
    for (let j = 0; j < ringSize; j += 1) {
      const next = (j + 1) % ringSize;
      addQuad(mesh, rs[j] as Pt, rs[next] as Pt, rt[next] as Pt, rt[j] as Pt);
    }
  }
  if (!closedLoop && ringSize >= 3) {
    addCapFanLocal(mesh, rings[0] as Pt[], true);
    addCapFanLocal(mesh, rings[count - 1] as Pt[], false);
  }
  for (const [sIdx, tIdx] of steps) {
    const rs = rings[sIdx] as Pt[];
    const rt = rings[tIdx] as Pt[];
    for (let j = 0; j < ringSize; j += 1) addEdge(mesh, rs[j] as Pt, rt[j] as Pt);
  }
  for (const ring of rings) {
    for (let j = 0; j < ringSize; j += 1) addEdge(mesh, ring[j] as Pt, ring[(j + 1) % ringSize] as Pt);
  }
  if (mesh.indices.length === 0) return { error: "sweep profile produced no triangles" };
  return { mesh };
}

function addBeamBoxLocal(
  mesh: TriMeshData, center: Pt, dirA: Pt, halfA: number,
  dirB: Pt, halfB: number, dirC: Pt, halfC: number,
): void {
  const corner = (sa: number, sb: number, sc: number): Pt => addPt(
    center,
    addPt(
      addPt(scalePt(dirA, sa * halfA), scalePt(dirB, sb * halfB)),
      scalePt(dirC, sc * halfC),
    ),
  );
  const a = corner(-1, -1, -1);
  const b = corner(1, -1, -1);
  const c = corner(1, 1, -1);
  const d = corner(-1, 1, -1);
  const e = corner(-1, -1, 1);
  const f = corner(1, -1, 1);
  const g = corner(1, 1, 1);
  const h = corner(-1, 1, 1);
  addQuad(mesh, d, c, b, a);
  addQuad(mesh, e, f, g, h);
  addQuad(mesh, a, b, f, e);
  addQuad(mesh, c, d, h, g);
  addQuad(mesh, d, a, e, h);
  addQuad(mesh, b, c, g, f);
}

/**
 * Mirrors Rust `arch.glass_curtain`: lofts the section curves into a grid,
 * emits inset translucent glass panes and a metallic mullion beam grid.
 */
function glassCurtainMeshesLocal(
  curves: CurveData[], uDivsIn: number, mullionWIn: number, mullionDIn: number,
  glassOpacityIn: number,
  glassR: number, glassG: number, glassB: number,
  frameR: number, frameG: number, frameB: number,
): { frames: TriMeshData; glass: TriMeshData } {
  const frames = emptyMeshData("Glass Curtain Frames");
  const glass = emptyMeshData("Glass Curtain Glass");
  frames.color = [colorChannelLocal(frameR, 52), colorChannelLocal(frameG, 58), colorChannelLocal(frameB, 66)];
  applyPbrLocal(frames, 1, 0.28, 0.65);
  glass.color = [colorChannelLocal(glassR, 148), colorChannelLocal(glassG, 198), colorChannelLocal(glassB, 228)];
  applyPbrLocal(glass, clamp01Local(glassOpacityIn, 0.42), 0.08, 0.08);
  const uDivs = Math.max(1, Math.trunc(uDivsIn));
  const mullionW = positiveOr(mullionWIn, 0.08);
  const mullionD = positiveOr(mullionDIn, 0.15);
  const sections: Pt[][] = [];
  for (const curve of curves) {
    if (curve.points.length === 0) continue;
    const pts = resampleSectionLocal(curve, uDivs);
    if (pts.length >= 2) sections.push(pts);
  }
  if (sections.length < 2) return { frames, glass };
  const cols = Math.min(...sections.map((s) => s.length)) - 1;
  const rows = sections.length - 1;
  if (cols < 1 || rows < 1) return { frames, glass };
  const gridPt = (j: number, i: number): Pt => sections[j]![i] as Pt;
  const midPt = (a: Pt, b: Pt): Pt => [
    (a[0] + b[0]) / 2, (a[1] + b[1]) / 2, (a[2] + b[2]) / 2,
  ];
  for (let j = 0; j < rows; j += 1) {
    for (let i = 0; i < cols; i += 1) {
      const p00 = gridPt(j, i);
      const p10 = gridPt(j, i + 1);
      const p01 = gridPt(j + 1, i);
      const p11 = gridPt(j + 1, i + 1);
      const centerPt: Pt = [
        (p00[0] + p10[0] + p01[0] + p11[0]) / 4,
        (p00[1] + p10[1] + p01[1] + p11[1]) / 4,
        (p00[2] + p10[2] + p01[2] + p11[2]) / 4,
      ];
      const inset = (p: Pt): Pt => addPt(p, scalePt(subPt(centerPt, p), 0.08));
      addQuad(glass, inset(p00), inset(p10), inset(p11), inset(p01));
      addQuad(glass, inset(p01), inset(p11), inset(p10), inset(p00));
    }
  }
  for (let j = 0; j <= rows; j += 1) {
    for (let i = 0; i < cols; i += 1) {
      const a = gridPt(j, i);
      const b = gridPt(j, i + 1);
      const seg = subPt(b, a);
      const segLen = lengthPt(seg);
      if (segLen < 1e-9) continue;
      const other = j === 0
        ? subPt(gridPt(1, i), gridPt(0, i))
        : subPt(gridPt(j, i), gridPt(j - 1, i));
      const otherLen = lengthPt(other);
      const dirV = otherLen > 1e-9 ? normalizePtExact(other) : arbitraryPerpendicularPt(seg);
      const dirU = normalizePtExact(seg);
      const nRaw = crossPt(dirU, dirV);
      const nrm = lengthPt(nRaw) > 1e-9 ? normalizePtExact(nRaw) : arbitraryPerpendicularPt(dirU);
      addBeamBoxLocal(frames, midPt(a, b), dirU, segLen / 2, dirV, mullionW / 2, nrm, mullionD / 2);
    }
  }
  for (let j = 0; j < rows; j += 1) {
    for (let i = 0; i <= cols; i += 1) {
      const a = gridPt(j, i);
      const b = gridPt(j + 1, i);
      const seg = subPt(b, a);
      const segLen = lengthPt(seg);
      if (segLen < 1e-9) continue;
      const other = i === 0
        ? subPt(gridPt(j, 1), gridPt(j, 0))
        : subPt(gridPt(j, i), gridPt(j, i - 1));
      const otherLen = lengthPt(other);
      const dirU = otherLen > 1e-9 ? normalizePtExact(other) : arbitraryPerpendicularPt(seg);
      const dirV = normalizePtExact(seg);
      const nRaw = crossPt(dirU, dirV);
      const nrm = lengthPt(nRaw) > 1e-9 ? normalizePtExact(nRaw) : arbitraryPerpendicularPt(dirV);
      addBeamBoxLocal(frames, midPt(a, b), dirV, segLen / 2, dirU, mullionW / 2, nrm, mullionD / 2);
    }
  }
  return { frames, glass };
}

type InstanceTransformLocal = { pos: Pt; rotDeg: number; scale: Pt };

function parseInstanceTransformsLocal(
  text: string,
): { transforms: InstanceTransformLocal[] } | { error: string } {
  let parsed: unknown;
  try {
    parsed = JSON.parse(text) as unknown;
  } catch (e) {
    return { error: `invalid transforms_json: ${e instanceof Error ? e.message : String(e)}` };
  }
  if (!Array.isArray(parsed) || parsed.length === 0) {
    return { error: "transforms_json must be a non-empty JSON array of transforms" };
  }
  const finiteCoord = (v: unknown): number | null =>
    typeof v === "number" && Number.isFinite(v) ? v : null;
  const vecFrom = (v: unknown): Pt | null => {
    if (Array.isArray(v)) {
      const x = finiteCoord(v[0]);
      const y = finiteCoord(v[1]);
      const z = finiteCoord(v[2]);
      return x !== null && y !== null && z !== null ? [x, y, z] : null;
    }
    if (v !== null && typeof v === "object") {
      const map = v as Record<string, unknown>;
      const x = finiteCoord(map.x);
      const y = finiteCoord(map.y);
      const z = finiteCoord(map.z);
      return x !== null && y !== null && z !== null ? [x, y, z] : null;
    }
    return null;
  };
  const transforms: InstanceTransformLocal[] = [];
  for (let index = 0; index < parsed.length; index += 1) {
    const item = parsed[index] as unknown;
    if (Array.isArray(item)) {
      const pos = vecFrom(item);
      if (!pos) return { error: `transforms_json entry ${index} must start with finite [x,y,z]` };
      const rotDeg = item.length >= 4 ? finiteCoord(item[3]) : 0;
      if (rotDeg === null) return { error: `transforms_json entry ${index} rot_z must be finite` };
      let scale: Pt = [1, 1, 1];
      if (item.length >= 7) {
        const s = vecFrom(item.slice(4, 7));
        if (!s) return { error: `transforms_json entry ${index} scale must be finite [sx,sy,sz]` };
        scale = s;
      }
      transforms.push({ pos, rotDeg, scale });
    } else if (item !== null && typeof item === "object") {
      const map = item as Record<string, unknown>;
      const pos = vecFrom(map.pos ?? map.position ?? map.translation) ?? [0, 0, 0];
      const rotRaw = finiteCoord(map.rot_z ?? map.rot_z_deg ?? map.rotation_z ?? map.rotation ?? 0);
      if (rotRaw === null) return { error: `transforms_json entry ${index} rot_z must be finite` };
      let scale: Pt = [1, 1, 1];
      const scaleRaw = map.scale;
      if (typeof scaleRaw === "number") {
        if (!Number.isFinite(scaleRaw)) return { error: `transforms_json entry ${index} scale must be finite` };
        scale = [scaleRaw, scaleRaw, scaleRaw];
      } else if (scaleRaw !== undefined) {
        const s = vecFrom(scaleRaw);
        if (!s) return { error: `transforms_json entry ${index} scale must be [sx,sy,sz]` };
        scale = s;
      }
      transforms.push({ pos, rotDeg: rotRaw, scale });
    } else {
      return { error: `transforms_json entry ${index} must be an array or an object` };
    }
  }
  return { transforms };
}

/** Mirrors Rust `block.instance_array`: scale -> rotateZ -> translate per entry. */
function instanceArrayMeshLocal(
  source: TriMeshData, transforms: InstanceTransformLocal[],
): TriMeshData {
  if (source.positions.length === 0) return cloneMesh(source);
  const copies = transforms.slice(0, 512).map((tr) => {
    const copy = cloneMesh(source);
    const rad = (tr.rotDeg * Math.PI) / 180;
    const cos = Math.cos(rad);
    const sin = Math.sin(rad);
    const place = (p: Pt): Pt => {
      const sx = p[0] * tr.scale[0];
      const sy = p[1] * tr.scale[1];
      const sz = p[2] * tr.scale[2];
      return [
        tr.pos[0] + sx * cos - sy * sin,
        tr.pos[1] + sx * sin + sy * cos,
        tr.pos[2] + sz,
      ];
    };
    copy.positions = copy.positions.map(place);
    copy.edges = copy.edges.map(place);
    copy.normals = copy.normals.map((n) => {
      const rotated: Pt = [n[0] * cos - n[1] * sin, n[0] * sin + n[1] * cos, n[2]];
      const len = lengthPt(rotated);
      return len > 1e-12 && Number.isFinite(len)
        ? [rotated[0] / len, rotated[1] / len, rotated[2] / len]
        : rotated;
    });
    if (tr.scale[0] * tr.scale[1] * tr.scale[2] < 0) {
      for (let i = 0; i + 2 < copy.indices.length; i += 3) {
        const tmp = copy.indices[i + 1] as number;
        copy.indices[i + 1] = copy.indices[i + 2] as number;
        copy.indices[i + 2] = tmp;
      }
    }
    return copy;
  });
  const merged = mergeMeshes(copies);
  merged.color = [...source.color] as [number, number, number];
  if (source.name) merged.name = source.name;
  copyPbrLocal(source, merged);
  return merged;
}

/* ===================================================================== */
/* R6-1e: browser-preview ports for the remaining Rust catalog nodes      */
/* (math.graph_mapper, list.*, nurbs.*, panel.*, arch.*, subd.*,          */
/* transform.color_pattern/orient, solid.chamfer_box). Exact-kernel B-Rep */
/* outputs have no TS PinType, so these emit tessellated previews.        */
/* ===================================================================== */

const R6_MAX_LIST_COUNT = 100_000;
const R6_MAX_EXPR_DEPTH = 100;

/** `math.graph_mapper` shape curves (port of Rust `GraphShape::map`). */
function graphMapperShapeLocal(kind: string, t: number, p0: number, p1: number): number | null {
  switch (kind) {
    case "bezier": {
      const a = Math.min(1, Math.max(0, p0));
      const b = Math.min(1, Math.max(0, p1));
      const xAt = (s: number) => {
        const u = 1 - s;
        return 3 * u * u * s * a + 3 * u * s * s * b + s * s * s;
      };
      const yAt = (s: number) => {
        const u = 1 - s;
        return 3 * u * s * s + s * s * s;
      };
      let lo = 0;
      let hi = 1;
      for (let i = 0; i < 40; i += 1) {
        const mid = 0.5 * (lo + hi);
        if (xAt(mid) < t) lo = mid;
        else hi = mid;
      }
      return yAt(0.5 * (lo + hi));
    }
    case "gaussian": {
      const sigma = Math.abs(p1) < 1e-9 ? 1e-9 : Math.abs(p1);
      return Math.exp(-((t - p0) * (t - p0)) / (2 * sigma * sigma));
    }
    case "sine":
      return Math.sin(Math.PI * (p1 * t + p0));
    case "power": {
      const blend = Math.min(1, Math.abs(p1));
      return (1 - blend) * Math.pow(t, p0) + blend * t;
    }
    default:
      return null;
  }
}

function graphMapperLocal(
  values: number[], kindText: string, p0In: number, p1In: number,
): { values: number[]; unknownKind: boolean } {
  const kind = kindText.trim() === "" ? "bezier" : kindText.trim().toLowerCase();
  const p0 = finiteOr(p0In, 0.5);
  const p1 = finiteOr(p1In, 0.5);
  let lo = Infinity;
  let hi = -Infinity;
  for (const v of values) {
    if (Number.isFinite(v)) {
      lo = Math.min(lo, v);
      hi = Math.max(hi, v);
    }
  }
  const span = hi - lo;
  const normalized = values.map((v) =>
    !Number.isFinite(v) || !(span > 0) ? 0 : Math.min(1, Math.max(0, (v - lo) / span)),
  );
  const probe = graphMapperShapeLocal(kind, 0, p0, p1);
  if (probe === null) {
    return { values: values.map((v) => finiteOr(v, 0)), unknownKind: true };
  }
  return {
    values: normalized.map((t) => finiteOr(graphMapperShapeLocal(kind, t, p0, p1) ?? 0, 0)),
    unknownKind: false,
  };
}

/** Linear remap identical to Rust `remap_value` (collapsed range -> out_min). */
function remapFloatLocal(
  value: number, inMin: number, inMax: number, outMin: number, outMax: number,
): number {
  const range = inMax - inMin;
  const mapped = range === 0 ? outMin : outMin + ((value - inMin) / range) * (outMax - outMin);
  return finiteOr(mapped, outMin);
}

/** Rust `broadcast_float`: empty reads 0, short lists clamp to their last element. */
function broadcastFloatLocal(values: number[], index: number): number {
  if (values.length === 0) return 0;
  return values[Math.min(index, values.length - 1)] as number;
}

/* ---- list.eval_expr: safe expression language (port of lists.rs) ---- */

type ExprTokenLocal =
  | { kind: "num"; value: number }
  | { kind: "ident"; name: string }
  | { kind: "op"; op: string }
  | { kind: "lparen" }
  | { kind: "rparen" }
  | { kind: "comma" };

type ExprNodeLocal =
  | { type: "num"; value: number }
  | { type: "var"; name: string }
  | { type: "neg"; arg: ExprNodeLocal }
  | { type: "bin"; op: string; left: ExprNodeLocal; right: ExprNodeLocal }
  | { type: "call"; name: string; args: ExprNodeLocal[] };

function tokenizeExprLocal(text: string): ExprTokenLocal[] {
  const tokens: ExprTokenLocal[] = [];
  let pos = 0;
  const isDigit = (c: string | undefined) => c !== undefined && c >= "0" && c <= "9";
  while (pos < text.length) {
    const ch = text[pos] as string;
    if (/\s/.test(ch)) {
      pos += 1;
      continue;
    }
    if ("+-*/%^".includes(ch)) {
      tokens.push({ kind: "op", op: ch });
      pos += 1;
      continue;
    }
    if (ch === "(") {
      tokens.push({ kind: "lparen" });
      pos += 1;
      continue;
    }
    if (ch === ")") {
      tokens.push({ kind: "rparen" });
      pos += 1;
      continue;
    }
    if (ch === ",") {
      tokens.push({ kind: "comma" });
      pos += 1;
      continue;
    }
    if (isDigit(ch) || (ch === "." && isDigit(text[pos + 1]))) {
      const start = pos;
      while (pos < text.length && isDigit(text[pos])) pos += 1;
      if (text[pos] === ".") {
        pos += 1;
        while (pos < text.length && isDigit(text[pos])) pos += 1;
      }
      if (text[pos] === "e" || text[pos] === "E") {
        const save = pos;
        pos += 1;
        if (text[pos] === "+" || text[pos] === "-") pos += 1;
        if (isDigit(text[pos])) {
          while (pos < text.length && isDigit(text[pos])) pos += 1;
        } else {
          pos = save;
        }
      }
      const numText = text.slice(start, pos);
      const value = Number.parseFloat(numText);
      if (!Number.isFinite(value) && Number.isNaN(value)) {
        throw new Error(`invalid number '${numText}'`);
      }
      tokens.push({ kind: "num", value });
      continue;
    }
    if (/[A-Za-z_]/.test(ch)) {
      const start = pos;
      while (pos < text.length && /[A-Za-z0-9_]/.test(text[pos] as string)) pos += 1;
      tokens.push({ kind: "ident", name: text.slice(start, pos).toLowerCase() });
      continue;
    }
    throw new Error(`unexpected character '${ch}'`);
  }
  return tokens;
}

class ExprParserLocal {
  private pos = 0;

  constructor(private readonly tokens: ExprTokenLocal[]) {}

  parseAll(): ExprNodeLocal {
    const expr = this.parseAdd(0);
    if (this.pos !== this.tokens.length) {
      throw new Error("unexpected trailing tokens in expression");
    }
    return expr;
  }

  private peek(): ExprTokenLocal | undefined {
    return this.tokens[this.pos];
  }

  private bump(): ExprTokenLocal | undefined {
    const tok = this.tokens[this.pos];
    if (tok !== undefined) this.pos += 1;
    return tok;
  }

  private checkDepth(depth: number): void {
    if (depth > R6_MAX_EXPR_DEPTH) throw new Error("expression is nested too deeply");
  }

  private parseAdd(depth: number): ExprNodeLocal {
    this.checkDepth(depth);
    let left = this.parseMul(depth);
    for (;;) {
      const tok = this.peek();
      if (tok?.kind !== "op" || (tok.op !== "+" && tok.op !== "-")) break;
      this.bump();
      const right = this.parseMul(depth);
      left = { type: "bin", op: tok.op, left, right };
    }
    return left;
  }

  private parseMul(depth: number): ExprNodeLocal {
    let left = this.parseUnary(depth);
    for (;;) {
      const tok = this.peek();
      let op: string;
      if (tok?.kind === "op" && (tok.op === "*" || tok.op === "/" || tok.op === "%")) {
        this.bump();
        op = tok.op;
      } else if (tok?.kind === "num" || tok?.kind === "ident" || tok?.kind === "lparen") {
        op = "*"; // implicit multiplication: 2t, 3(t + 1), (a)(b)
      } else {
        break;
      }
      const right = this.parseUnary(depth);
      left = { type: "bin", op, left, right };
    }
    return left;
  }

  private parseUnary(depth: number): ExprNodeLocal {
    this.checkDepth(depth);
    const tok = this.peek();
    if (tok?.kind === "op" && tok.op === "-") {
      this.bump();
      return { type: "neg", arg: this.parseUnary(depth + 1) };
    }
    if (tok?.kind === "op" && tok.op === "+") {
      this.bump();
      return this.parseUnary(depth + 1);
    }
    return this.parsePow(depth);
  }

  private parsePow(depth: number): ExprNodeLocal {
    const base = this.parsePrimary(depth);
    const tok = this.peek();
    if (tok?.kind === "op" && tok.op === "^") {
      this.bump();
      const exponent = this.parseUnary(depth + 1); // right-associative
      return { type: "bin", op: "^", left: base, right: exponent };
    }
    return base;
  }

  private parsePrimary(depth: number): ExprNodeLocal {
    const tok = this.bump();
    if (tok === undefined) throw new Error("unexpected end of expression");
    if (tok.kind === "num") return { type: "num", value: tok.value };
    if (tok.kind === "ident") {
      if (this.peek()?.kind === "lparen") {
        this.bump();
        const args: ExprNodeLocal[] = [];
        if (this.peek()?.kind !== "rparen") {
          for (;;) {
            args.push(this.parseAdd(depth + 1));
            if (this.peek()?.kind === "comma") {
              this.bump();
              continue;
            }
            break;
          }
        }
        if (this.bump()?.kind !== "rparen") {
          throw new Error(`expected ')' after arguments to '${tok.name}'`);
        }
        return { type: "call", name: tok.name, args };
      }
      return { type: "var", name: tok.name };
    }
    if (tok.kind === "lparen") {
      const expr = this.parseAdd(depth + 1);
      if (this.bump()?.kind !== "rparen") throw new Error("expected ')' in expression");
      return expr;
    }
    throw new Error("unexpected token in expression");
  }
}

function applyExprFunctionLocal(name: string, args: number[]): number {
  const arity = (want: number) => {
    if (args.length !== want) throw new Error(`${name} expects ${want} arguments, got ${args.length}`);
  };
  switch (name) {
    case "pow":
      arity(2);
      return Math.pow(args[0] as number, args[1] as number);
    case "atan2":
      arity(2);
      return Math.atan2(args[0] as number, args[1] as number);
    case "min":
      if (args.length === 0) throw new Error("min expects at least 1 argument");
      return args.reduce((a, b) => Math.min(a, b), Infinity);
    case "max":
      if (args.length === 0) throw new Error("max expects at least 1 argument");
      return args.reduce((a, b) => Math.max(a, b), -Infinity);
    case "clamp": {
      arity(3);
      const lo = Math.min(args[1] as number, args[2] as number);
      const hi = Math.max(args[1] as number, args[2] as number);
      return Math.max(lo, Math.min(hi, args[0] as number));
    }
    case "lerp":
      arity(3);
      return (args[0] as number) + ((args[1] as number) - (args[0] as number)) * (args[2] as number);
    default:
      break;
  }
  if (args.length !== 1) throw new Error(`${name} expects 1 argument, got ${args.length}`);
  const v = args[0] as number;
  switch (name) {
    case "sin": return Math.sin(v);
    case "cos": return Math.cos(v);
    case "tan": return Math.tan(v);
    case "asin": return Math.asin(v);
    case "acos": return Math.acos(v);
    case "atan": return Math.atan(v);
    case "abs": return Math.abs(v);
    case "sqrt": return Math.sqrt(v);
    case "exp": return Math.exp(v);
    case "ln":
    case "log": return Math.log(v);
    case "log2": return Math.log2(v);
    case "log10": return Math.log10(v);
    case "floor": return Math.floor(v);
    case "ceil": return Math.ceil(v);
    case "round": return Math.round(v);
    case "sign": return v > 0 ? 1 : v < 0 ? -1 : 0;
    default:
      throw new Error(`unknown function '${name}'`);
  }
}

function evalExprLocal(node: ExprNodeLocal, t: number, index: number, count: number): number {
  switch (node.type) {
    case "num":
      return node.value;
    case "var":
      switch (node.name) {
        case "t":
        case "x":
        case "v":
          return t;
        case "i":
          return index;
        case "n":
          return count;
        case "pi":
          return Math.PI;
        case "e":
          return Math.E;
        case "tau":
          return Math.PI * 2;
        default:
          throw new Error(`unknown variable '${node.name}'`);
      }
    case "neg":
      return -evalExprLocal(node.arg, t, index, count);
    case "bin": {
      const l = evalExprLocal(node.left, t, index, count);
      const r = evalExprLocal(node.right, t, index, count);
      switch (node.op) {
        case "+": return l + r;
        case "-": return l - r;
        case "*": return l * r;
        case "/":
          if (r === 0) throw new Error("division by zero");
          return l / r;
        case "%":
          if (r === 0) throw new Error("modulo by zero");
          return l % r;
        case "^": return Math.pow(l, r);
        default: throw new Error(`unknown operator '${node.op}'`);
      }
    }
    case "call":
      return applyExprFunctionLocal(
        node.name,
        node.args.map((a) => evalExprLocal(a, t, index, count)),
      );
  }
}

function evalExprListLocal(
  text: string, values: number[],
): { values: number[]; hadError: boolean } | { error: string } {
  let ast: ExprNodeLocal;
  try {
    const tokens = tokenizeExprLocal(text);
    if (tokens.length === 0) throw new Error("expression is empty");
    ast = new ExprParserLocal(tokens).parseAll();
  } catch (e) {
    return { error: e instanceof Error ? e.message : String(e) };
  }
  let hadError = false;
  const out = values.map((t, index) => {
    try {
      const v = evalExprLocal(ast, t, index, values.length);
      if (!Number.isFinite(v)) {
        hadError = true;
        return 0;
      }
      return v;
    } catch {
      hadError = true;
      return 0;
    }
  });
  return { values: out, hadError };
}

/* ---- Weighted NURBS curves, 2-view, blends, rebuild, perp frames ---- */

/** 4D (homogeneous) de Boor, mirroring `deBoorPt`'s span logic. */
function deBoor4Local(knots: number[], control: number[][], degreeIn: number, tIn: number): number[] {
  const n = control.length;
  if (n === 0) return [0, 0, 0, 1];
  if (n === 1) return [...(control[0] as number[])];
  const degree = Math.min(degreeIn, n - 1);
  const t = Math.min(1, Math.max(0, tIn));
  let span = n - 1;
  for (let k = degree; k < n; k += 1) {
    if (t < (knots[k + 1] as number)) {
      span = k;
      break;
    }
  }
  if (t >= (knots[n] as number)) span = n - 1;
  const first = span - degree;
  const d: number[][] = control.slice(first, span + 1).map((p) => [...p]);
  for (let r = 1; r <= degree; r += 1) {
    for (let i = span; i >= first + r; i -= 1) {
      const j = i - first;
      const denom = (knots[i + degree - r + 1] as number) - (knots[i] as number);
      const alpha = Math.abs(denom) < F64_EPSILON ? 0 : (t - (knots[i] as number)) / denom;
      const prev = d[j - 1] as number[];
      const curr = d[j] as number[];
      d[j] = [
        prev[0] * (1 - alpha) + curr[0] * alpha,
        prev[1] * (1 - alpha) + curr[1] * alpha,
        prev[2] * (1 - alpha) + curr[2] * alpha,
        prev[3] * (1 - alpha) + curr[3] * alpha,
      ];
    }
  }
  return d[degree] as number[];
}

/** Browser port of `NurbsCurve::from_weighted_points` sampling (48 samples in Rust). */
function nurbsWeightedCurveLocal(
  points: Vec3[], weights: number[], degreeIn: number, closed: boolean, samplesIn: number,
): { curve: CurveData } | { error: string } {
  if (points.length < 2) return { error: "at least two points are required" };
  const degreeReq = Math.max(1, Math.trunc(finiteOr(degreeIn, 3)));
  let pts = points;
  let wts = weights;
  if (closed) {
    pts = [points[points.length - 1] as Vec3, ...points, points[0] as Vec3];
    wts = [weights[weights.length - 1] as number, ...weights, weights[0] as number];
  }
  const degree = Math.min(degreeReq, pts.length - 1);
  const knots = clampedUniformKnots(pts.length, degree);
  const control4 = pts.map((p, i) => {
    const w = wts[i] as number;
    return [p.x * w, p.y * w, p.z * w, w];
  });
  const samples = clampInt(Math.trunc(samplesIn), 2, 512);
  const out: Vec3[] = [];
  for (let i = 0; i < samples; i += 1) {
    const h = deBoor4Local(knots, control4, degree, i / (samples - 1));
    const w = h[3] as number;
    out.push(w === 0
      ? { x: 0, y: 0, z: 0 }
      : { x: (h[0] as number) / w, y: (h[1] as number) / w, z: (h[2] as number) / w });
  }
  return { curve: { points: out, closed, kind: "Nurbs" } };
}

/** Parses `weights_json`: empty text -> null (unit weights). */
function parseWeightsJsonLocal(text: string): { weights: number[] | null } | { error: string } {
  if (text.trim() === "") return { weights: null };
  let parsed: unknown;
  try {
    parsed = JSON.parse(text) as unknown;
  } catch (e) {
    return { error: `invalid weights_json: ${e instanceof Error ? e.message : String(e)}` };
  }
  if (!Array.isArray(parsed)) return { error: "weights_json must be a JSON array of numbers" };
  const weights: number[] = [];
  for (let i = 0; i < parsed.length; i += 1) {
    const v = parsed[i];
    if (typeof v !== "number" || !Number.isFinite(v)) {
      return { error: `weights_json entry ${i} must be a finite number` };
    }
    weights.push(v);
  }
  return { weights };
}

/** Browser port of `nurbs_crv_2view`: plan XY + elevation Z (nearest-horizontal). */
function crv2ViewLocal(
  plan: CurveData, elev: CurveData, samplesIn: number,
): { curve: CurveData } | { error: string } {
  if (plan.points.length < 2 || elev.points.length < 2) {
    return { error: "plan and elevation curves must each have at least two finite points" };
  }
  const samples = clampInt(Math.trunc(samplesIn), 2, 512);
  const planPts = sampleCurveData(plan, samples);
  const elevPts = sampleCurveData(elev, 1025);
  let minX = Infinity;
  let maxX = -Infinity;
  let minY = Infinity;
  let maxY = -Infinity;
  for (const p of elevPts) {
    minX = Math.min(minX, p.x);
    maxX = Math.max(maxX, p.x);
    minY = Math.min(minY, p.y);
    maxY = Math.max(maxY, p.y);
  }
  const useX = maxX - minX >= maxY - minY;
  const horiz = (p: Vec3) => (useX ? p.x : p.y);
  const points: Vec3[] = planPts.map((p) => {
    const target = horiz(p);
    let best = elevPts[0] as Vec3;
    let bestGap = Infinity;
    for (const ep of elevPts) {
      const gap = Math.abs(horiz(ep) - target);
      if (gap < bestGap) {
        bestGap = gap;
        best = ep;
      }
    }
    return { x: p.x, y: p.y, z: best.z };
  });
  return { curve: nurbsCubicCurve(points, samples, false) };
}

/** Cubic/quintic Hermite blend from c0's end to c1's start (browser preview). */
function blendCurvesLocal(
  c0: CurveData, c1: CurveData, g2: boolean, bulge0In: number, bulge1In: number,
): { curve: CurveData } | { error: string } {
  const aPts = effectivePointsVec(c0.points, c0.closed);
  const bPts = effectivePointsVec(c1.points, c1.closed);
  if (aPts.length < 2 || bPts.length < 2) {
    return { error: "c0 and c1 must each have at least two finite points" };
  }
  const pEnd = toPt(aPts[aPts.length - 1] as Vec3);
  const pPrev = toPt(aPts[aPts.length - 2] as Vec3);
  const pStart = toPt(bPts[0] as Vec3);
  const pNext = toPt(bPts[1] as Vec3);
  const chord = distPt(pEnd, pStart);
  if (!(chord > 1e-12) || !Number.isFinite(chord)) {
    return { error: "blend endpoints must be distinct" };
  }
  const t0 = scalePt(normalizePtExact(subPt(pEnd, pPrev)), finiteOr(bulge0In, 1));
  const t1 = scalePt(normalizePtExact(subPt(pNext, pStart)), finiteOr(bulge1In, 1));
  const m0 = scalePt(t0, chord);
  const m1 = scalePt(t1, chord);
  const samples = 64;
  const points: Vec3[] = [];
  for (let i = 0; i < samples; i += 1) {
    const t = i / (samples - 1);
    let p: Pt;
    if (!g2) {
      const t2 = t * t;
      const t3 = t2 * t;
      const h00 = 2 * t3 - 3 * t2 + 1;
      const h10 = t3 - 2 * t2 + t;
      const h01 = -2 * t3 + 3 * t2;
      const h11 = t3 - t2;
      p = addPt(
        addPt(scalePt(pEnd, h00), scalePt(m0, h10)),
        addPt(scalePt(pStart, h01), scalePt(m1, h11)),
      );
    } else {
      // Quintic Hermite with zero end accelerations (preview G2 blend).
      const t2 = t * t;
      const t3 = t2 * t;
      const t4 = t3 * t;
      const t5 = t4 * t;
      const h0 = 1 - 10 * t3 + 15 * t4 - 6 * t5;
      const h1 = t - 6 * t3 + 8 * t4 - 3 * t5;
      const h3 = 10 * t3 - 15 * t4 + 6 * t5;
      const h4 = -4 * t3 + 7 * t4 - 3 * t5;
      p = addPt(
        addPt(scalePt(pEnd, h0), scalePt(m0, h1)),
        addPt(scalePt(pStart, h3), scalePt(m1, h4)),
      );
    }
    points.push(toVec3(p));
  }
  return { curve: { points, closed: false, kind: "Nurbs" } };
}

/** Arc-length resample + clamped B-spline rebuild (browser preview of `nurbs_rebuild_curve`). */
function rebuildCurveLocal(
  curve: CurveData, degreeIn: number, ctrlCountIn: number,
): { curve: CurveData } | { error: string } {
  if (curve.points.length < 2) return { error: "curve must have at least two finite points" };
  const ctrlCount = clampInt(Math.trunc(ctrlCountIn), 2, 1024);
  const ctrl = sampleCurveData(curve, ctrlCount).map(toPt);
  const degree = Math.min(Math.max(1, Math.trunc(finiteOr(degreeIn, 3))), ctrl.length - 1);
  const knots = clampedUniformKnots(ctrl.length, degree);
  const samples = 64;
  const points: Vec3[] = [];
  for (let i = 0; i < samples; i += 1) {
    points.push(toVec3(deBoorPt(knots, ctrl, degree, i / (samples - 1))));
  }
  return { curve: { points, closed: curve.closed, kind: "Nurbs" } };
}

/** Parallel-transport frames along a resampled curve (`nurbs.perp_frames` preview). */
function perpFramesLocal(
  curve: CurveData, countIn: number,
): { points: Vec3[]; tangents: Vec3[]; normals: Vec3[]; binormals: Vec3[] } | { error: string } {
  if (curve.points.length < 2) return { error: "curve must have at least two finite points" };
  const count = clampInt(Math.trunc(countIn), 0, 1024);
  if (count === 0) return { points: [], tangents: [], normals: [], binormals: [] };
  const pts = sampleCurveData(curve, count);
  const tangents: Pt[] = [];
  for (let i = 0; i < pts.length; i += 1) {
    const prev = pts[Math.max(0, i - 1)] as Vec3;
    const next = pts[Math.min(pts.length - 1, i + 1)] as Vec3;
    const d = subPt(toPt(next), toPt(prev));
    tangents.push(lengthPt(d) > 1e-12 ? normalizePtExact(d) : (tangents[i - 1] ?? [1, 0, 0]));
  }
  const normals: Pt[] = [];
  let currentNormal = arbitraryPerpendicularPt(tangents[0] as Pt);
  for (let i = 0; i < pts.length; i += 1) {
    const t = tangents[i] as Pt;
    const projected = subPt(currentNormal, scalePt(t, dotPt(currentNormal, t)));
    currentNormal = lengthPt(projected) > 1e-12
      ? normalizePtExact(projected)
      : arbitraryPerpendicularPt(t);
    normals.push(currentNormal);
  }
  return {
    points: pts,
    tangents: tangents.map(toVec3),
    normals: normals.map(toVec3),
    binormals: tangents.map((t, i) => toVec3(crossPt(t, normals[i] as Pt))),
  };
}

/* ---- solid.chamfer_box (port of Rust `chamfer_box_mesh`) ---- */

function chamferBoxMeshLocal(
  widthIn: number, depthIn: number, heightIn: number, bevelIn: number, center: Vec3,
): TriMeshData {
  const mesh = emptyMeshData("ChamferBox");
  const width = positiveOr(widthIn, 2);
  const depth = positiveOr(depthIn, 2);
  const height = positiveOr(heightIn, 2);
  const hx = width * 0.5;
  const hy = depth * 0.5;
  const hz = height * 0.5;
  const maxBevel = Math.min(width, depth, height) * 0.45;
  let bevel = Math.min(maxBevel, Math.max(0, finiteOr(bevelIn, 0.15)));
  bevel = bevel > 1e-9 ? bevel : Math.min(maxBevel, 1e-4);
  const cx = center.x;
  const cy = center.y;
  const cz = center.z;
  const pts: Pt[] = [];
  for (const sx of [-1, 1]) {
    for (const sy of [-1, 1]) {
      for (const sz of [-1, 1]) {
        pts.push([cx + sx * hx, cy + sy * (hy - bevel), cz + sz * (hz - bevel)]);
        pts.push([cx + sx * (hx - bevel), cy + sy * hy, cz + sz * (hz - bevel)]);
        pts.push([cx + sx * (hx - bevel), cy + sy * (hy - bevel), cz + sz * hz]);
      }
    }
  }
  const vertex = (sx: number, sy: number, sz: number, axis: number): number =>
    (((sx < 0 ? 0 : 1) * 2 + (sy < 0 ? 0 : 1)) * 2 + (sz < 0 ? 0 : 1)) * 3 + axis;
  const face = (indices: number[], outward: Pt) => {
    const a = pts[indices[0] as number] as Pt;
    const b = pts[indices[1] as number] as Pt;
    const c = pts[indices[2] as number] as Pt;
    const normal = crossPt(subPt(b, a), subPt(c, a));
    const order = dotPt(normal, outward) < 0 ? [...indices].reverse() : indices;
    const p0 = pts[order[0] as number] as Pt;
    for (let k = 1; k + 1 < order.length; k += 1) {
      addTri(mesh, p0, pts[order[k] as number] as Pt, pts[order[k + 1] as number] as Pt);
    }
  };
  for (const sx of [-1, 1]) {
    face([vertex(sx, 1, 1, 0), vertex(sx, -1, 1, 0), vertex(sx, -1, -1, 0), vertex(sx, 1, -1, 0)], [sx, 0, 0]);
  }
  for (const sy of [-1, 1]) {
    face([vertex(1, sy, 1, 1), vertex(1, sy, -1, 1), vertex(-1, sy, -1, 1), vertex(-1, sy, 1, 1)], [0, sy, 0]);
  }
  for (const sz of [-1, 1]) {
    face([vertex(1, 1, sz, 2), vertex(-1, 1, sz, 2), vertex(-1, -1, sz, 2), vertex(1, -1, sz, 2)], [0, 0, sz]);
  }
  for (const sy of [-1, 1]) {
    for (const sz of [-1, 1]) {
      face([vertex(-1, sy, sz, 1), vertex(1, sy, sz, 1), vertex(1, sy, sz, 2), vertex(-1, sy, sz, 2)], [0, sy, sz]);
    }
  }
  for (const sx of [-1, 1]) {
    for (const sz of [-1, 1]) {
      face([vertex(sx, -1, sz, 0), vertex(sx, 1, sz, 0), vertex(sx, 1, sz, 2), vertex(sx, -1, sz, 2)], [sx, 0, sz]);
    }
  }
  for (const sx of [-1, 1]) {
    for (const sy of [-1, 1]) {
      face([vertex(sx, sy, -1, 0), vertex(sx, sy, 1, 0), vertex(sx, sy, 1, 1), vertex(sx, sy, -1, 1)], [sx, sy, 0]);
    }
  }
  for (const sx of [-1, 1]) {
    for (const sy of [-1, 1]) {
      for (const sz of [-1, 1]) {
        face([vertex(sx, sy, sz, 0), vertex(sx, sy, sz, 1), vertex(sx, sy, sz, 2)], [sx, sy, sz]);
      }
    }
  }
  return mesh;
}

/* ---- arch.wall_openings / stair_flight / extrude_profile ---- */

/** Port of Rust `parse_wall_openings` (`x,z,w,h` tuples separated by ';'). */
function parseWallOpeningsLocal(text: string): { openings: Array<[number, number, number, number]>; skipped: number } {
  const openings: Array<[number, number, number, number]> = [];
  let skipped = 0;
  for (const rawTuple of text.split(";")) {
    const tuple = rawTuple.trim();
    if (tuple === "") continue;
    const parts = tuple.split(",");
    let parsed: [number, number, number, number] | null = null;
    if (parts.length === 4) {
      const values: number[] = [];
      let ok = true;
      for (const part of parts) {
        const v = Number(part.trim());
        if (part.trim() === "" || !Number.isFinite(v)) {
          ok = false;
          break;
        }
        values.push(v);
      }
      if (ok) parsed = [values[0] as number, values[1] as number, values[2] as number, values[3] as number];
    }
    if (parsed) openings.push(parsed);
    else skipped += 1;
  }
  return { openings, skipped };
}

function uniqueSortedLocal(values: number[]): number[] {
  const sorted = [...values].sort((a, b) => a - b);
  const out: number[] = [];
  for (const v of sorted) {
    if (out.length === 0 || Math.abs(v - (out[out.length - 1] as number)) > 1e-12) out.push(v);
  }
  return out;
}

/** Port of Rust `make_wall_with_openings` (cell grid minus opening rects). */
function wallOpeningsMeshLocal(
  lengthIn: number, thicknessIn: number, heightIn: number,
  openings: Array<[number, number, number, number]>, origin: Vec3,
): TriMeshData {
  const mesh = emptyMeshData("Wall");
  const length = positiveOr(lengthIn, 10);
  const thickness = positiveOr(thicknessIn, 0.3);
  const height = positiveOr(heightIn, 3.2);
  const rects: Array<[number, number, number, number]> = [];
  for (const [xs, zs, ow, oh] of openings) {
    if (![xs, zs, ow, oh].every(Number.isFinite) || ow <= 0 || oh <= 0) continue;
    const x0 = Math.min(length, Math.max(0, xs));
    const x1 = Math.min(length, Math.max(0, xs + ow));
    const z0 = Math.min(height, Math.max(0, zs));
    const z1 = Math.min(height, Math.max(0, zs + oh));
    if (x1 > x0 && z1 > z0) rects.push([x0, z0, x1, z1]);
  }
  const xsVals: number[] = [0, length];
  const zsVals: number[] = [0, height];
  for (const [x0, z0, x1, z1] of rects) {
    xsVals.push(x0, x1);
    zsVals.push(z0, z1);
  }
  const xs = uniqueSortedLocal(xsVals);
  const zs = uniqueSortedLocal(zsVals);
  const y0 = origin.y - thickness * 0.5;
  const y1 = origin.y + thickness * 0.5;
  for (let i = 0; i + 1 < xs.length; i += 1) {
    for (let j = 0; j + 1 < zs.length; j += 1) {
      const cx = ((xs[i] as number) + (xs[i + 1] as number)) * 0.5;
      const cz = ((zs[j] as number) + (zs[j + 1] as number)) * 0.5;
      const inside = rects.some(([ox0, oz0, ox1, oz1]) => cx >= ox0 && cx <= ox1 && cz >= oz0 && cz <= oz1);
      if (inside) continue;
      pushBoxLocal(
        mesh,
        origin.x + (xs[i] as number), origin.x + (xs[i + 1] as number),
        y0, y1,
        origin.z + (zs[j] as number), origin.z + (zs[j + 1] as number),
      );
    }
  }
  return mesh;
}

/** Port of Rust `make_stair_flight` (solid stepped flight along +Y/+Z). */
function stairFlightMeshLocal(
  widthIn: number, riseIn: number, runIn: number, stepsIn: number, origin: Vec3,
): TriMeshData {
  const mesh = emptyMeshData("Stair Flight");
  const width = positiveOr(widthIn, 2.4);
  const rise = positiveOr(riseIn, 0.17);
  const run = positiveOr(runIn, 0.3);
  const steps = Math.max(0, Math.trunc(stepsIn));
  if (steps === 0) return mesh;
  const x0 = origin.x;
  const x1 = x0 + width;
  const y0 = origin.y;
  const z0 = origin.z;
  const totalY = steps * run;
  const totalZ = steps * rise;
  addQuad(mesh, [x0, y0, z0], [x0, y0 + totalY, z0], [x1, y0 + totalY, z0], [x1, y0, z0]);
  addQuad(mesh, [x1, y0 + totalY, z0], [x0, y0 + totalY, z0], [x0, y0 + totalY, z0 + totalZ], [x1, y0 + totalY, z0 + totalZ]);
  for (let i = 0; i < steps; i += 1) {
    const yLow = y0 + i * run;
    const yHigh = yLow + run;
    const zTop = z0 + (i + 1) * rise;
    const zPrev = z0 + i * rise;
    addQuad(mesh, [x0, yLow, zTop], [x1, yLow, zTop], [x1, yHigh, zTop], [x0, yHigh, zTop]);
    addQuad(mesh, [x0, yLow, zPrev], [x1, yLow, zPrev], [x1, yLow, zTop], [x0, yLow, zTop]);
    addQuad(mesh, [x0, yHigh, z0], [x0, yLow, z0], [x0, yLow, zTop], [x0, yHigh, zTop]);
    addQuad(mesh, [x1, yLow, z0], [x1, yHigh, z0], [x1, yHigh, zTop], [x1, yLow, zTop]);
  }
  return mesh;
}

/** Port of Rust `make_extruded_profile` (XY profile from origin, extruded +Z). */
function extrudeProfilePointsMeshLocal(points: Vec3[], heightIn: number, origin: Vec3): TriMeshData {
  if (points.length < 3) return emptyMeshData("Extruded Profile");
  const curve: CurveData = {
    points: points.map((p) => ({ x: origin.x + p.x, y: origin.y + p.y, z: origin.z })),
    closed: true,
    kind: "Polygon",
  };
  const mesh = extrudeCurveMesh(curve, { x: 0, y: 0, z: positiveOr(heightIn, 3) }, true);
  mesh.name = "Extruded Profile";
  return mesh;
}

/* ---- transform.color_pattern palette + arch.level_stack levels ---- */

const DEFAULT_COLOR_PALETTE_LOCAL: Array<[number, number, number]> = [
  [204, 62, 52], [226, 182, 52], [46, 98, 168], [58, 138, 88],
];

/** Port of Rust `parse_color_palette` (`r,g,b` triples separated by ';'). */
function parseColorPaletteLocal(text: string): Array<[number, number, number]> {
  const palette: Array<[number, number, number]> = [];
  for (const rawTuple of text.split(";")) {
    const tuple = rawTuple.trim();
    if (tuple === "") continue;
    const parts = tuple.split(",");
    if (parts.length !== 3) continue;
    const color: [number, number, number] = [0, 0, 0];
    let ok = true;
    for (let i = 0; i < 3; i += 1) {
      const part = (parts[i] as string).trim();
      const v = Number(part);
      if (part === "" || !Number.isFinite(v)) {
        ok = false;
        break;
      }
      color[i] = colorChannelLocal(v, 0);
    }
    if (ok) palette.push(color);
  }
  return palette.length > 0 ? palette : DEFAULT_COLOR_PALETTE_LOCAL.map(([r, g, b]) => [r, g, b] as [number, number, number]);
}

/** Port of Rust `parse_levels` (comma-separated Z elevations, default [0]). */
function parseLevelsLocal(text: string): number[] {
  const levels: number[] = [];
  for (const part of text.split(",")) {
    const trimmed = part.trim();
    if (trimmed === "") continue;
    const v = Number(trimmed);
    if (Number.isFinite(v)) levels.push(v);
  }
  return levels.length > 0 ? levels : [0];
}

/* ---- mesh offset / shell / planar face / projection previews ---- */

/** Offset every vertex along its normal (browser preview of offset shells). */
function offsetMeshLocal(mesh: TriMeshData, dist: number): TriMeshData {
  const out = cloneMesh(mesh);
  out.positions = out.positions.map((p, i) => {
    const n = out.normals[i] ?? ([0, 0, 1] as Pt);
    return addPt(p, scalePt(n, dist));
  });
  out.edges = out.edges.map((p) => addPt(p, scalePt([0, 0, 1] as Pt, dist)));
  return out;
}

/** Two-sided offset shell preview (no rim stitching). */
function shellPreviewMeshLocal(mesh: TriMeshData, thickness: number): TriMeshData {
  const merged = mergeMeshes([
    offsetMeshLocal(mesh, thickness * 0.5),
    offsetMeshLocal(mesh, -thickness * 0.5),
  ]);
  if (mesh.name) merged.name = mesh.name;
  return merged;
}

/** Planar trimmed face preview: fan triangulation, or extruded when thickened. */
function planarTrimmedMeshLocal(
  outer: CurveData, thickness: number, name: string,
): { mesh: TriMeshData } | { error: string } {
  const pts: Pt[] = [];
  for (const p of effectivePointsVec(outer.points, true)) {
    const pt = toPt(p);
    if (pts.length === 0 || distPt(pts[pts.length - 1] as Pt, pt) > 1e-12) pts.push(pt);
  }
  while (pts.length > 1 && distPt(pts[0] as Pt, pts[pts.length - 1] as Pt) <= 1e-12) pts.pop();
  if (Number.isFinite(thickness) && Math.abs(thickness) >= 1e-12) {
    const curve: CurveData = { points: pts.map(toVec3), closed: true, kind: "Polygon" };
    const mesh = extrudeCurveMesh(curve, { x: 0, y: 0, z: thickness }, true);
    mesh.name = name;
    return { mesh };
  }
  if (pts.length < 3) return { error: "outer boundary must have at least three points" };
  const mesh = emptyMeshData(name);
  addCapFanLocal(mesh, pts, false);
  addCapFanLocal(mesh, pts, true);
  return { mesh };
}

/** Closest point on a triangle (Ericson), for `nurbs.project_curve` preview. */
function closestPtOnTriLocal(p: Pt, a: Pt, b: Pt, c: Pt): Pt {
  const ab = subPt(b, a);
  const ac = subPt(c, a);
  const ap = subPt(p, a);
  const d1 = dotPt(ab, ap);
  const d2 = dotPt(ac, ap);
  if (d1 <= 0 && d2 <= 0) return [...a] as Pt;
  const bp = subPt(p, b);
  const d3 = dotPt(ab, bp);
  const d4 = dotPt(ac, bp);
  if (d3 >= 0 && d4 <= d3) return [...b] as Pt;
  const vc = d1 * d4 - d3 * d2;
  if (vc <= 0 && d1 >= 0 && d3 <= 0) {
    const v = d1 / (d1 - d3);
    return addPt(a, scalePt(ab, v));
  }
  const cp = subPt(p, c);
  const d5 = dotPt(ab, cp);
  const d6 = dotPt(ac, cp);
  if (d6 >= 0 && d5 <= d6) return [...c] as Pt;
  const vb = d5 * d2 - d1 * d6;
  if (vb <= 0 && d2 >= 0 && d6 <= 0) {
    const w = d2 / (d2 - d6);
    return addPt(a, scalePt(ac, w));
  }
  const va = d3 * d6 - d5 * d4;
  if (va <= 0 && d4 - d3 >= 0 && d5 - d6 >= 0) {
    const w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
    return addPt(b, scalePt(subPt(c, b), w));
  }
  const denom = 1 / (va + vb + vc);
  const v = vb * denom;
  const w = vc * denom;
  return addPt(a, addPt(scalePt(ab, v), scalePt(ac, w)));
}

/** Pull a resampled curve onto the nearest points of a tessellated surface. */
function projectOntoMeshLocal(curve: CurveData, mesh: TriMeshData, samplesIn: number): CurveData {
  const tris: Array<[Pt, Pt, Pt]> = [];
  const push3 = (i: number, j: number, k: number) => {
    const a = mesh.positions[i];
    const b = mesh.positions[j];
    const c = mesh.positions[k];
    if (a && b && c) tris.push([a, b, c]);
  };
  if (mesh.indices.length >= 3) {
    for (let i = 0; i + 2 < mesh.indices.length; i += 3) {
      push3(mesh.indices[i] as number, mesh.indices[i + 1] as number, mesh.indices[i + 2] as number);
    }
  } else {
    for (let i = 0; i + 2 < mesh.positions.length; i += 3) push3(i, i + 1, i + 2);
  }
  const stride = Math.max(1, Math.ceil(tris.length / 4000));
  const sampled = sampleCurveData(curve, clampInt(Math.trunc(samplesIn), 2, 512));
  const points: Vec3[] = sampled.map((v) => {
    const p = toPt(v);
    let best: Pt = p;
    let bestDist = Infinity;
    for (let ti = 0; ti < tris.length; ti += stride) {
      const [a, b, c] = tris[ti] as [Pt, Pt, Pt];
      const q = closestPtOnTriLocal(p, a, b, c);
      const d = distPt(p, q);
      if (d < bestDist) {
        bestDist = d;
        best = q;
      }
    }
    return toVec3(best);
  });
  return { points, closed: curve.closed, kind: "Nurbs" };
}

/* ---- sweep1 / revolve / sweep2 / network surface previews ---- */

/** Parallel-transport sweep of a profile along a rail (`NurbsSurface::sweep1` preview). */
function sweep1MeshLocal(rail: CurveData, profile: CurveData): MeshBuildResult {
  const railPtsAll = effectivePointsVec(rail.points, rail.closed).map(toPt);
  const profPts = effectivePointsVec(profile.points, profile.closed).map(toPt);
  if (railPtsAll.length < 2 || profPts.length < 1) {
    return { error: "rail and profile must each have at least two finite points" };
  }
  for (const p of [...railPtsAll, ...profPts]) {
    if (!isFinitePt(p)) return { error: "rail and profile must each have at least two finite points" };
  }
  const stations = clampInt(railPtsAll.length * 2 + 1, 9, 33);
  const railPts = sampleCurveData(rail, stations).map(toPt);
  const tangentAt = (i: number): Pt => {
    const prev = railPts[Math.max(0, i - 1)] as Pt;
    const next = railPts[Math.min(railPts.length - 1, i + 1)] as Pt;
    const d = subPt(next, prev);
    return lengthPt(d) > 1e-12 ? normalizePtExact(d) : [0, 0, 1];
  };
  const t0 = tangentAt(0);
  const e10 = arbitraryPerpendicularPt(t0);
  const e20 = crossPt(t0, e10);
  const start = railPts[0] as Pt;
  const comps = profPts.map((p) => {
    const rel = subPt(p, start);
    return [dotPt(rel, e10), dotPt(rel, e20), dotPt(rel, t0)] as [number, number, number];
  });
  const sections: CurveData[] = [];
  let prevE1 = e10;
  let prevT = t0;
  for (let i = 0; i < railPts.length; i += 1) {
    let t = tangentAt(i);
    if (lengthPt(t) < 1e-12) t = prevT;
    let e1 = subPt(prevE1, scalePt(t, dotPt(prevE1, t)));
    e1 = lengthPt(e1) > 1e-12 ? normalizePtExact(e1) : arbitraryPerpendicularPt(t);
    const e2 = crossPt(t, e1);
    const centre = railPts[i] as Pt;
    const pts = comps.map(([a, b, c]) =>
      addPt(centre, addPt(addPt(scalePt(e1, a), scalePt(e2, b)), scalePt(t, c))),
    );
    sections.push({ points: pts.map(toVec3), closed: profile.closed, kind: "Nurbs" });
    prevE1 = e1;
    prevT = t;
  }
  return loftSectionsMesh(sections, false);
}

/** Revolve a profile around an arbitrary axis (`NurbsSurface::revolve` preview). */
function revolveArbitraryMeshLocal(
  curve: CurveData, axisOrigin: Vec3, axisDir: Vec3,
  angleDegIn: number, uStepsIn: number, vStepsIn: number,
): MeshBuildResult {
  const axis = toPt(axisDir);
  if (lengthPt(axis) < 1e-12 || !isFinitePt(axis)) return { error: "revolve axis must be non-zero" };
  const profile = sampleCurveData(curve, clampInt(Math.trunc(vStepsIn), 2, 128)).map(toPt);
  if (profile.length < 2) return { error: "curve must have at least two finite points" };
  const u = clampInt(Math.trunc(uStepsIn), 1, 128);
  const angleDeg = finiteOr(angleDegIn, 360);
  const fullTurn = angleDeg >= 360 - 1e-9;
  const ringCount = fullTurn ? u : u + 1;
  const origin = toPt(axisOrigin);
  const rings: Pt[][] = [];
  for (let i = 0; i < ringCount; i += 1) {
    const rad = ((angleDeg * i) / u) * (Math.PI / 180);
    rings.push(profile.map((p) => rotatePointAxis(p, origin, axis, rad)));
  }
  const mesh = emptyMeshData("NurbsRevolve");
  const ringPairs = fullTurn ? ringCount : ringCount - 1;
  for (let i = 0; i < ringPairs; i += 1) {
    const r1 = rings[i] as Pt[];
    const r2 = rings[(i + 1) % ringCount] as Pt[];
    for (let j = 0; j + 1 < r1.length; j += 1) {
      addQuad(mesh, r1[j] as Pt, r2[j] as Pt, r2[j + 1] as Pt, r1[j + 1] as Pt);
    }
  }
  return { mesh };
}

function lerpPtLocal(a: Pt, b: Pt, t: number): Pt {
  return addPt(a, scalePt(subPt(b, a), t));
}

function ptAtFractionLocal(pts: Pt[], f: number): Pt {
  if (pts.length === 0) return [0, 0, 0];
  if (pts.length === 1) return [...(pts[0] as Pt)] as Pt;
  const pos = Math.min(1, Math.max(0, f)) * (pts.length - 1);
  const i = Math.min(Math.floor(pos), pts.length - 2);
  return lerpPtLocal(pts[i] as Pt, pts[i + 1] as Pt, pos - i);
}

/** Two-rail sweep with profile deviations (browser preview of `NurbsSurface::sweep2`). */
function sweep2MeshLocal(
  rail1: CurveData, rail2: CurveData, profilesIn: CurveData[],
  uSamplesIn: number, vSamplesIn: number,
): MeshBuildResult {
  const profiles = profilesIn.filter((c) => effectivePointsVec(c.points, c.closed).length >= 2);
  if (profiles.length === 0) return { error: "rails must be non-empty and at least one profile is required" };
  const uSamples = clampInt(Math.trunc(uSamplesIn), 2, 128);
  const vSamples = clampInt(Math.trunc(vSamplesIn), 2, 128);
  const railCount = uSamples + 1;
  const r1Pts = sampleCurveData(rail1, railCount).map(toPt);
  const r2Pts = sampleCurveData(rail2, railCount).map(toPt);
  const kCount = vSamples + 1;
  const nearestFraction = (pts: Pt[], target: Pt): number => {
    let bestIdx = 0;
    let bestDist = Infinity;
    pts.forEach((p, idx) => {
      const d = distPt(p, target);
      if (d < bestDist) {
        bestDist = d;
        bestIdx = idx;
      }
    });
    return pts.length <= 1 ? 0 : bestIdx / (pts.length - 1);
  };
  const entries = profiles.map((profIn) => {
    let profPts = sampleCurveData(profIn, kCount).map(toPt);
    const start = profPts[0] as Pt;
    const end = profPts[profPts.length - 1] as Pt;
    if (distPt(end, r1Pts[0] as Pt) < distPt(start, r1Pts[0] as Pt)) {
      profPts = [...profPts].reverse();
    }
    const fStart = nearestFraction(r1Pts, profPts[0] as Pt);
    const fEnd = nearestFraction(r2Pts, profPts[profPts.length - 1] as Pt);
    const f = (fStart + fEnd) * 0.5;
    const devs = profPts.map((p, k) => {
      const w = k / (kCount - 1);
      const chordPt = lerpPtLocal(ptAtFractionLocal(r1Pts, f), ptAtFractionLocal(r2Pts, f), w);
      return subPt(p, chordPt);
    });
    return { f, devs };
  });
  entries.sort((a, b) => a.f - b.f);
  const devAt = (f: number): Pt[] => {
    const first = entries[0] as { f: number; devs: Pt[] };
    const last = entries[entries.length - 1] as { f: number; devs: Pt[] };
    if (entries.length === 1 || f <= first.f) return first.devs;
    if (f >= last.f) return last.devs;
    for (let i = 0; i + 1 < entries.length; i += 1) {
      const a = entries[i] as { f: number; devs: Pt[] };
      const b = entries[i + 1] as { f: number; devs: Pt[] };
      if (f >= a.f && f <= b.f) {
        const t = b.f - a.f > 1e-12 ? (f - a.f) / (b.f - a.f) : 0;
        return a.devs.map((d, k) => lerpPtLocal(d, b.devs[k] as Pt, t));
      }
    }
    return last.devs;
  };
  const sections: CurveData[] = [];
  for (let i = 0; i <= uSamples; i += 1) {
    const f = i / uSamples;
    const devs = devAt(f);
    const pts: Pt[] = [];
    for (let k = 0; k < kCount; k += 1) {
      const w = k / (kCount - 1);
      const base = lerpPtLocal(ptAtFractionLocal(r1Pts, f), ptAtFractionLocal(r2Pts, f), w);
      pts.push(addPt(base, devs[k] as Pt));
    }
    sections.push({ points: pts.map(toVec3), closed: false, kind: "Nurbs" });
  }
  return loftSectionsMesh(sections, false);
}

/** Uniform grid mesh from a parametric point function (network-surface preview). */
function gridSurfaceMeshLocal(
  pointAt: (u: number, v: number) => Pt, uStepsIn: number, vStepsIn: number, name: string,
): TriMeshData {
  const mesh = emptyMeshData(name);
  const uSteps = clampInt(Math.trunc(uStepsIn), 1, 128);
  const vSteps = clampInt(Math.trunc(vStepsIn), 1, 128);
  const grid: Pt[][] = [];
  for (let j = 0; j <= vSteps; j += 1) {
    const row: Pt[] = [];
    for (let i = 0; i <= uSteps; i += 1) row.push(pointAt(i / uSteps, j / vSteps));
    grid.push(row);
  }
  for (let j = 0; j < vSteps; j += 1) {
    for (let i = 0; i < uSteps; i += 1) {
      addQuad(
        mesh,
        grid[j]![i] as Pt, grid[j]![i + 1] as Pt,
        grid[j + 1]![i + 1] as Pt, grid[j + 1]![i] as Pt,
      );
    }
  }
  return mesh;
}

/** Boundary loop of a soup mesh, walked by rounded-coordinate edge keys. */
function boundaryLoopLocal(mesh: TriMeshData): Pt[] | null {
  if (mesh.positions.length < 3) return null;
  const keyOf = (p: Pt) => `${p[0]!.toFixed(6)},${p[1]!.toFixed(6)},${p[2]!.toFixed(6)}`;
  type EdgeAcc = { a: Pt; b: Pt; count: number };
  const edges = new Map<string, EdgeAcc>();
  const addEdgePair = (pa: Pt, pb: Pt) => {
    const ka = keyOf(pa);
    const kb = keyOf(pb);
    if (ka === kb) return;
    const key = ka < kb ? `${ka}|${kb}` : `${kb}|${ka}`;
    const existing = edges.get(key);
    if (existing) existing.count += 1;
    else edges.set(key, { a: pa, b: pb, count: 1 });
  };
  const tri = (i: number, j: number, k: number) => {
    const a = mesh.positions[i];
    const b = mesh.positions[j];
    const c = mesh.positions[k];
    if (!a || !b || !c) return;
    addEdgePair(a, b);
    addEdgePair(b, c);
    addEdgePair(c, a);
  };
  if (mesh.indices.length >= 3) {
    for (let i = 0; i + 2 < mesh.indices.length; i += 3) {
      tri(mesh.indices[i] as number, mesh.indices[i + 1] as number, mesh.indices[i + 2] as number);
    }
  } else {
    for (let i = 0; i + 2 < mesh.positions.length; i += 3) tri(i, i + 1, i + 2);
  }
  const adjacency = new Map<string, { pt: Pt; nbrs: string[] }>();
  const link = (pa: Pt, pb: Pt) => {
    const ka = keyOf(pa);
    const kb = keyOf(pb);
    for (const [from, to] of [[ka, kb], [kb, ka]] as Array<[string, string]>) {
      const entry = adjacency.get(from) ?? { pt: from === ka ? pa : pb, nbrs: [] };
      if (!entry.nbrs.includes(to)) entry.nbrs.push(to);
      adjacency.set(from, entry);
    }
  };
  for (const e of edges.values()) {
    if (e.count === 1) link(e.a, e.b);
  }
  const first = adjacency.keys().next().value as string | undefined;
  if (first === undefined) return null;
  const loop: Pt[] = [];
  let prev = "";
  let cur = first;
  for (let guard = 0; guard <= adjacency.size + 2; guard += 1) {
    const entry = adjacency.get(cur);
    if (!entry) break;
    loop.push(entry.pt);
    const next = entry.nbrs.find((n) => n !== prev);
    if (next === undefined || next === first) {
      if (next === first && loop.length >= 3) return loop;
      break;
    }
    prev = cur;
    cur = next;
  }
  return loop.length >= 3 ? loop : null;
}

/** SubD display mesh: smooth subdivides `level` times, flat shows the cage. */
function subdDisplayMeshLocal(cage: SubDCage, levelIn: number, smooth: boolean): TriMeshData {
  const copy = cloneSubDCage(cage);
  copy.smooth = smooth;
  copy.level = clampInt(Math.trunc(levelIn), 0, 4);
  return subdCageToMesh(copy, cage.name);
}

/* ---- panel.quad_grid / diagrid / hex_grid + diagrid_brep previews ---- */

/**
 * Beam-grid panelization over the section-curve grid surface. The browser
 * preview draws quad mullions (also used for hex cells), boundary + both
 * diagonals for diagrids, and inset glass panes when requested.
 */
function panelGridMeshesLocal(
  curves: CurveData[], uDivsIn: number, frameWIn: number, frameDIn: number,
  insetGlass: boolean, mode: "quad" | "diagrid" | "hex",
): { frames: TriMeshData; glass: TriMeshData } {
  const frames = emptyMeshData("Panel Frames");
  const glass = emptyMeshData("Panel Glass");
  const frameW = positiveOr(frameWIn, 0.18);
  const frameD = positiveOr(frameDIn, 0.25);
  const uDivs = clampInt(Math.trunc(uDivsIn), 1, 128);
  const sections: Pt[][] = [];
  for (const curve of curves) {
    if (curve.points.length === 0) continue;
    const pts = resampleSectionLocal(curve, uDivs + 1);
    if (pts.length >= 2) sections.push(pts);
  }
  if (sections.length < 2) return { frames, glass };
  const cols = Math.min(...sections.map((s) => s.length)) - 1;
  const rows = sections.length - 1;
  if (cols < 1 || rows < 1) return { frames, glass };
  const gridPt = (j: number, i: number): Pt => sections[j]![i] as Pt;
  const cellNormal = (jIn: number, iIn: number): Pt => {
    const j = Math.min(rows - 1, Math.max(0, jIn));
    const i = Math.min(cols - 1, Math.max(0, iIn));
    const d1 = subPt(gridPt(j + 1, i + 1), gridPt(j, i));
    const d2 = subPt(gridPt(j, i + 1), gridPt(j + 1, i));
    const n = crossPt(d1, d2);
    return lengthPt(n) > 1e-12 ? normalizePtExact(n) : [0, 0, 1];
  };
  const addBeam = (a: Pt, b: Pt, normalHint: Pt) => {
    const seg = subPt(b, a);
    const len = lengthPt(seg);
    if (!(len > 1e-12)) return;
    const dir = normalizePtExact(seg);
    let other = crossPt(normalHint, dir);
    other = lengthPt(other) > 1e-12 ? normalizePtExact(other) : arbitraryPerpendicularPt(dir);
    const nRaw = crossPt(dir, other);
    const nrm = lengthPt(nRaw) > 1e-12 ? normalizePtExact(nRaw) : arbitraryPerpendicularPt(dir);
    const mid = scalePt(addPt(a, b), 0.5);
    addBeamBoxLocal(frames, mid, dir, len / 2, other, frameW / 2, nrm, frameD / 2);
  };
  if (insetGlass) {
    glass.color = [148, 198, 228];
    applyPbrLocal(glass, 0.42, 0.08, 0.08);
    for (let j = 0; j < rows; j += 1) {
      for (let i = 0; i < cols; i += 1) {
        const p00 = gridPt(j, i);
        const p10 = gridPt(j, i + 1);
        const p01 = gridPt(j + 1, i);
        const p11 = gridPt(j + 1, i + 1);
        const centre: Pt = [
          (p00[0] + p10[0] + p01[0] + p11[0]) / 4,
          (p00[1] + p10[1] + p01[1] + p11[1]) / 4,
          (p00[2] + p10[2] + p01[2] + p11[2]) / 4,
        ];
        const inset = (p: Pt): Pt => addPt(p, scalePt(subPt(centre, p), 0.08));
        addQuad(glass, inset(p00), inset(p10), inset(p11), inset(p01));
        addQuad(glass, inset(p01), inset(p11), inset(p10), inset(p00));
      }
    }
  }
  if (mode === "diagrid") {
    for (let j = 0; j < rows; j += 1) {
      for (let i = 0; i < cols; i += 1) {
        const nrm = cellNormal(j, i);
        addBeam(gridPt(j, i), gridPt(j + 1, i + 1), nrm);
        addBeam(gridPt(j, i + 1), gridPt(j + 1, i), nrm);
      }
    }
    for (let i = 0; i < cols; i += 1) {
      addBeam(gridPt(0, i), gridPt(0, i + 1), cellNormal(0, i));
      addBeam(gridPt(rows, i), gridPt(rows, i + 1), cellNormal(rows - 1, i));
    }
    for (let j = 0; j < rows; j += 1) {
      addBeam(gridPt(j, 0), gridPt(j + 1, 0), cellNormal(j, 0));
      addBeam(gridPt(j, cols), gridPt(j + 1, cols), cellNormal(j, cols - 1));
    }
  } else {
    // quad (and hex preview): full mullion grid along grid lines.
    for (let j = 0; j <= rows; j += 1) {
      for (let i = 0; i < cols; i += 1) {
        addBeam(gridPt(j, i), gridPt(j, i + 1), cellNormal(j, i));
      }
    }
    for (let i = 0; i <= cols; i += 1) {
      for (let j = 0; j < rows; j += 1) {
        addBeam(gridPt(j, i), gridPt(j + 1, i), cellNormal(j, i));
      }
    }
  }
  return { frames, glass };
}

/**
 * `panel.diagrid_brep` browser preview: the TS `brep` pin carries the
 * tessellated face, so struts are beamed along its wireframe edges and the
 * glass is the face itself with glass PBR.
 */
function diagridBrepPreviewLocal(
  mesh: TriMeshData, strutW: number, strutD: number, insetGlass: number,
): { frames: TriMeshData; glass: TriMeshData } {
  let frames = emptyMeshData("Diagrid Frames");
  let glass = emptyMeshData("Diagrid Glass");
  if (mesh.positions.length === 0) return { frames, glass };
  const beams: TriMeshData[] = [];
  for (let idx = 0; idx + 1 < mesh.edges.length && beams.length < 600; idx += 2) {
    const built = beamBetweenMesh(
      toVec3(mesh.edges[idx] as Pt), toVec3(mesh.edges[idx + 1] as Pt),
      positiveOr(strutW, 0.12), positiveOr(strutD, 0.18), 0, 0,
    );
    if ("mesh" in built) beams.push(built.mesh);
  }
  if (beams.length > 0) {
    frames = mergeMeshes(beams);
    frames.name = "Diagrid Frames";
  }
  if (insetGlass > 0) {
    glass = cloneMesh(mesh);
    glass.color = [148, 198, 228];
    applyPbrLocal(glass, 0.42, 0.08, 0.08);
    glass.name = "Diagrid Glass";
  }
  return { frames, glass };
}

function defaultForPinType(pinType: PinType): PinValue {
  switch (pinType) {
    case "Exec": return { kind: "Exec" };
    case "Float": return fv(0);
    case "Int": return iv(0);
    case "Bool": return bv(false);
    case "String": return sv("");
    case "Vec3": return vecPin(0, 0, 0);
    case "Plane": return {
      kind: "Plane",
      value: {
        origin: { x: 0, y: 0, z: 0 },
        x_axis: { x: 1, y: 0, z: 0 },
        y_axis: { x: 0, y: 1, z: 0 },
        normal: { x: 0, y: 0, z: 1 },
      },
    };
    case "Curve": return emptyCurvePin();
    case "Geometry": return emptyGeometryPin();
    case "FloatList": return { kind: "FloatList", value: [] };
    case "CurveList": return { kind: "CurveList", value: [] };
    case "GeometryList": return { kind: "GeometryList", value: [] };
    case "Vec3List": return { kind: "Vec3List", value: [] };
  }
}

class BrowserEvaluator {
  private readonly graph: BlueprintGraph;
  private readonly nodes = new Map<string, NodeInstance>();
  private readonly specs = new Map<string, NodeSpec>();
  private readonly incoming = new Map<string, Wire>();
  private readonly outgoingExec = new Map<string, string[]>();
  private readonly cache = new Map<string, PinValue>();
  private readonly visiting = new Set<string>();
  private readonly diagnostics: EvalDiagnostic[] = [];
  private readonly timings: NodeTiming[] = [];
  private readonly meshes: TriMeshData[] = [];
  private readonly curves: CurveData[] = [];
  /** Output nodes actually executed this run (drives Grasshopper auto-preview routing). */
  private readonly executedOutputs = new Set<string>();
  private execSteps = 0;
  private execLimitReported = false;
  private freecadSyncRequested = false;
  private stepExportPath: string | null = null;

  constructor(graph: BlueprintGraph) {
    this.graph = graph;
    buildCatalog().forEach((s) => this.specs.set(s.kind, s));
    graph.nodes.forEach((n) => this.nodes.set(n.id, n));
    graph.wires.forEach((wire) => {
      const inKey = `${wire.to_node}\0${wire.to_pin}`;
      // Match Rust evaluator::new (or_insert_with). List *values* are not
      // multi-source ports. Never reorder or merge a legacy project's inputs.
      const first = this.incoming.get(inKey);
      if (!first) {
        this.incoming.set(inKey, wire);
      } else if (wire.to_pin !== "exec") {
        const target = this.nodes.get(wire.to_node);
        const port = target && this.specs.get(target.kind)?.inputs.find(p => p.id === wire.to_pin);
        if (port && port.pin_type !== "Exec") {
          this.diagnose(wire.to_node, "warning",
            `${wire.to_node}.${wire.to_pin} (${port.pin_type}) uses the first saved wire ${first.id} from ${first.from_node}.${first.from_pin}. ` +
            `Ignored wire ${wire.id} from ${wire.from_node}.${wire.from_pin}; disconnect one source or combine the values before this input.`);
        }
      }
      const outKey = `${wire.from_node}\0${wire.from_pin}`;
      const targets = this.outgoingExec.get(outKey) ?? [];
      targets.push(wire.to_node);
      this.outgoingExec.set(outKey, targets);
    });
  }

  run(): EvaluationResult {
    const start = performance.now();
    const events = this.graph.nodes
      .filter((n) => n.kind === "event.on_build")
      .map((n) => n.id);
    const viewports = this.graph.nodes
      .filter((n) => n.kind === "output.viewport" || n.kind === "output.nurbs_brep")
      .map((n) => n.id);
    const hasExplicitOutputs = events.length > 0 || viewports.length > 0;
    if (events.length > 0) {
      events.forEach((id) => this.execNode(id));
    } else if (viewports.length > 0) {
      viewports.forEach((id) => this.execNode(id));
    }
    // Wave P-3.5A: Grasshopper-style live auto-preview for every renderable
    // node whose output is not already routed to an explicit output node.
    this.runAutoPreview();
    if (
      !hasExplicitOutputs &&
      this.meshes.length === 0 &&
      this.curves.length === 0 &&
      !this.hasDataflowNodes()
    ) {
      this.diagnose(null, "warning", "No 'event.on_build', 'output.viewport' or 'output.nurbs_brep' node found; nothing to execute.");
    }
    return {
      meshes: this.meshes,
      curves: this.curves,
      diagnostics: this.diagnostics,
      timings: this.timings,
      total_duration_ms: performance.now() - start,
      freecad_sync_requested: this.freecadSyncRequested,
      step_export_path: this.stepExportPath,
    };
  }

  /** True when the graph contains any node that is not event/flow/output/freecad. */
  private hasDataflowNodes(): boolean {
    return this.graph.nodes.some(
      (n) =>
        !n.kind.startsWith("event.") &&
        !n.kind.startsWith("flow.") &&
        !n.kind.startsWith("output.") &&
        !n.kind.startsWith("freecad."),
    );
  }

  /**
   * Wave P-3.5A: evaluate every renderable dataflow node that is not routed
   * (directly or through intermediate nodes) to an executed explicit output
   * node, pushing its Geometry/Curve outputs as live preview meshes/curves.
   * Returns the number of preview items emitted.
   */
  private runAutoPreview(): number {
    // Only effective inputs route geometry. Ignored duplicate wires must not suppress previews.
    const upstream = new Map<string, string[]>();
    this.incoming.forEach((wire) => {
      if (wire.to_pin === "exec") return;
      const sources = upstream.get(wire.to_node) ?? [];
      sources.push(wire.from_node);
      upstream.set(wire.to_node, sources);
    });
    const routedToExplicitOutput = new Set<string>();
    const queue = [...this.executedOutputs];
    while (queue.length > 0) {
      const id = queue.shift() as string;
      (upstream.get(id) ?? []).forEach((source) => {
        if (routedToExplicitOutput.has(source)) return;
        routedToExplicitOutput.add(source);
        queue.push(source);
      });
    }

    let emitted = 0;
    this.graph.nodes.forEach((n) => {
      if (
        n.kind.startsWith("event.") ||
        n.kind.startsWith("flow.") ||
        n.kind.startsWith("output.") ||
        n.kind.startsWith("freecad.")
      ) {
        return;
      }
      if (n.preview === false) return;
      if (routedToExplicitOutput.has(n.id)) return;
      const spec = this.specs.get(n.kind);
      if (!spec) return;
      const hasRenderableOutput = spec.outputs.some(
        (pin) =>
          pin.pin_type === "Geometry" ||
          pin.pin_type === "GeometryList" ||
          pin.pin_type === "Curve" ||
          pin.pin_type === "CurveList",
      );
      if (!hasRenderableOutput) return;
      const outs = spec.outputs.map((pin) => this.evaluateOutput(n.id, pin.id));
      let idx = 0;
      outs.forEach((value,pinIndex) => {
        const origin = (itemIndex:number) => ({nodeId:n.id,portId:spec.outputs[pinIndex].id,itemIndex});
        if (value.kind === "Geometry") {
          if (value.value.positions.length === 0) return;
          this.meshes.push(this.previewMesh(value.value, n, spec, idx, origin(0)));
          idx += 1;
          emitted += 1;
        } else if (value.kind === "GeometryList") {
          value.value.forEach((source,item) => {
            if (source.positions.length === 0) return;
            this.meshes.push(this.previewMesh(source, n, spec, idx, origin(item)));
            idx += 1;
            emitted += 1;
          });
        } else if (value.kind === "Curve") {
          if (value.value.points.length < 2) return;
          this.curves.push(withPreviewSource(this.previewCurve(value.value, n, idx), origin(0)));
          idx += 1;
          emitted += 1;
        } else if (value.kind === "CurveList") {
          value.value.forEach((source,item) => {
            if (source.points.length < 2) return;
            this.curves.push(withPreviewSource(this.previewCurve(source, n, idx), origin(item)));
            idx += 1;
            emitted += 1;
          });
        }
      });
    });
    return emitted;
  }

  private previewMesh(source: TriMeshData, node: NodeInstance, spec: NodeSpec, idx: number, origin: PreviewSource): TriMeshData {
    const mesh = cloneMesh(source);
    mesh.id = `gh-preview::${node.id}::${idx}`;
    mesh.name = mesh.name || node.label || spec.title;
    mesh.layer = mesh.layer || "GH Preview";
    const isDefaultGray = mesh.color[0] === 190 && mesh.color[1] === 195 && mesh.color[2] === 205;
    if (!mesh.vertexColors?.length && !mesh.heatmapMeta && isDefaultGray) {
      // Only tag unstyled inputs. Never lower a user-authored PBR pass.
      if (source.opacity == null && source.roughness == null && source.metalness == null) {
        origin.automaticCoral = true;
      }
      // Iconic Grasshopper translucent coral-red preview styling.
      mesh.color = [214, 92, 92];
      mesh.opacity = 0.84;
      mesh.roughness = 0.55;
      mesh.metalness = 0.05;
    }
    return withPreviewSource(mesh, origin);
  }

  private previewCurve(source: CurveData, node: NodeInstance, idx: number): CurveData {
    const curve = cloneCurve(source);
    curve.id = `gh-preview-crv::${node.id}::${idx}`;
    curve.color = curve.color ?? [224, 108, 108];
    return curve;
  }

  private diagnose(nodeId: string | null, severity: string, message: string): void {
    this.diagnostics.push({ node_id: nodeId, severity, message });
  }

  private recordTiming(nodeId: string, startMs: number): void {
    this.timings.push({
      node_id: nodeId,
      duration_us: Math.max(0, Math.round((performance.now() - startMs) * 1000)),
    });
  }

  private specDefault(node: NodeInstance, pinId: string, input: boolean): PinValue {
    const spec = this.specs.get(node.kind);
    const pin = input
      ? spec?.inputs.find((p) => p.id === pinId)
      : spec?.outputs.find((p) => p.id === pinId);
    if (pin?.default_value) return cloneJson(pin.default_value);
    return defaultForPinType(pin?.pin_type ?? "Float");
  }

  private resolveInput(node: NodeInstance, pinId: string): PinValue {
    const wire = this.incoming.get(`${node.id}\0${pinId}`);
    if (wire) return this.evaluateOutput(wire.from_node, wire.from_pin);
    const param = node.params[pinId];
    if (param) return param;
    return this.specDefault(node, pinId, true);
  }

  private num(node: NodeInstance, pinId: string): number {
    return pinNumber(this.resolveInput(node, pinId));
  }
  private int(node: NodeInstance, pinId: string): number {
    return Math.trunc(this.num(node, pinId));
  }
  private bool(node: NodeInstance, pinId: string): boolean {
    return pinBool(this.resolveInput(node, pinId));
  }
  private str(node: NodeInstance, pinId: string): string {
    return pinString(this.resolveInput(node, pinId));
  }
  private vec(node: NodeInstance, pinId: string): Vec3 {
    return pinVec3(this.resolveInput(node, pinId));
  }
  private plane(node: NodeInstance, pinId: string): Plane {
    return pinPlane(this.resolveInput(node, pinId));
  }
  private curve(node: NodeInstance, pinId: string): CurveData {
    return pinCurve(this.resolveInput(node, pinId));
  }
  private geometry(node: NodeInstance, pinId: string): TriMeshData {
    return pinGeometry(this.resolveInput(node, pinId));
  }
  private floatList(node: NodeInstance, pinId: string): number[] {
    return pinFloatListLocal(this.resolveInput(node, pinId));
  }
  private vec3List(node: NodeInstance, pinId: string): Vec3[] {
    return pinVec3ListLocal(this.resolveInput(node, pinId));
  }
  private geometryList(node: NodeInstance, pinId: string): TriMeshData[] {
    return pinGeometryListLocal(this.resolveInput(node, pinId));
  }
  private curveList(node: NodeInstance, pinId: string): CurveData[] {
    return pinCurveListLocal(this.resolveInput(node, pinId));
  }

  private evaluateOutput(nodeId: string, pinId: string): PinValue {
    const key = `${nodeId}\0${pinId}`;
    const cached = this.cache.get(key);
    if (cached) return cached;
    const node = this.nodes.get(nodeId);
    if (!node) {
      this.diagnose(nodeId, "error", `Wire references missing node '${nodeId}'.`);
      return fv(0);
    }
    const specFound = this.specs.get(node.kind);
    if (!specFound) {
      this.diagnose(nodeId, "error", `Unknown node kind '${node.kind}'.`);
      const param = node.params[pinId];
      return param ?? fv(0);
    }
    if (this.visiting.has(nodeId)) {
      this.diagnose(
        nodeId, "error",
        `Cycle detected while evaluating node '${nodeId}' (${node.kind} pin '${pinId}').`,
      );
      return this.specDefault(node, pinId, false);
    }
    this.visiting.add(nodeId);
    const start = performance.now();
    const outputs = this.computeNode(node, specFound);
    this.visiting.delete(nodeId);
    this.recordTiming(nodeId, start);
    Object.entries(outputs).forEach(([outPin, value]) => {
      this.cache.set(`${nodeId}\0${outPin}`, value);
    });
    return outputs[pinId] ?? this.specDefault(node, pinId, false);
  }

  private computeNode(node: NodeInstance, specFound: NodeSpec): Record<string, PinValue> {
    // Q-1B: 13 synced R6 nodes + 32 V9 nodes evaluate through v9Eval over
    // the resolved spec inputs (wires win over params over spec defaults).
    if (V9_NODE_KINDS.has(node.kind)) {
      const v9Inputs: Record<string, PinValue> = {};
      specFound.inputs.forEach((pin) => {
        v9Inputs[pin.id] = this.resolveInput(node, pin.id);
      });
      const v9Outputs = evaluateV9Node(node.kind, v9Inputs);
      if (v9Outputs) return v9Outputs;
    }
    switch (node.kind) {
      /* ---- Input ---- */
      case "input.float_slider":
        return { value: fv(this.num(node, "value")) };
      case "input.int_slider":
        return { value: iv(this.int(node, "value")) };
      case "input.bool_toggle":
        return { value: bv(this.bool(node, "value")) };
      case "input.vec3":
        return { vec: vecPin(this.num(node, "x"), this.num(node, "y"), this.num(node, "z")) };
      case "input.plane":
        return {
          plane: {
            kind: "Plane",
            value: planeFromOriginNormal(this.vec(node, "origin"), this.vec(node, "normal")),
          },
        };
      /* ---- Math ---- */
      case "math.add":
        return { result: fv(this.num(node, "a") + this.num(node, "b")) };
      case "math.sub":
        return { result: fv(this.num(node, "a") - this.num(node, "b")) };
      case "math.mul":
        return { result: fv(this.num(node, "a") * this.num(node, "b")) };
      case "math.div": {
        const divisor = this.num(node, "b");
        if (divisor === 0) {
          this.diagnose(node.id, "warning", "math.div: division by zero, returning 0.");
          return { result: fv(0) };
        }
        return { result: fv(this.num(node, "a") / divisor) };
      }
      case "math.pow":
        return { result: fv(Math.pow(this.num(node, "base"), this.num(node, "exp"))) };
      case "math.lerp": {
        const a = this.num(node, "a");
        return { result: fv(a + (this.num(node, "b") - a) * this.num(node, "t")) };
      }
      case "math.clamp": {
        const lo = Math.min(finiteOr(this.num(node, "min"), 0), finiteOr(this.num(node, "max"), 1));
        const hi = Math.max(finiteOr(this.num(node, "min"), 0), finiteOr(this.num(node, "max"), 1));
        return { result: fv(Math.min(hi, Math.max(lo, finiteOr(this.num(node, "value"), 0.5)))) };
      }
      case "math.remap": {
        const inMin = this.num(node, "in_min");
        const inMax = this.num(node, "in_max");
        const outMin = this.num(node, "out_min");
        const outMax = this.num(node, "out_max");
        const range = inMax - inMin;
        const result = range === 0 ? outMin : outMin + ((this.num(node, "value") - inMin) / range) * (outMax - outMin);
        return { result: fv(result) };
      }
      case "math.sin_cos": {
        const rad = (this.num(node, "angle_deg") * Math.PI) / 180;
        return { sin: fv(Math.sin(rad)), cos: fv(Math.cos(rad)) };
      }
      case "math.make_vec3":
        return { vec: vecPin(this.num(node, "x"), this.num(node, "y"), this.num(node, "z")) };
      case "math.break_vec3": {
        const v = this.vec(node, "vec");
        return { x: fv(v.x), y: fv(v.y), z: fv(v.z) };
      }
      /* ---- Curve ---- */
      case "curve.line": {
        const curve: CurveData = {
          points: [this.vec(node, "start"), this.vec(node, "end")],
          closed: false,
          kind: "Line",
        };
        return { curve: { kind: "Curve", value: curve } };
      }
      case "curve.circle": {
        const curve: CurveData = {
          points: circlePoints(
            this.vec(node, "center"),
            positiveOr(this.num(node, "radius"), 1),
            clampInt(this.int(node, "segments"), 3, 256),
          ),
          closed: true,
          kind: "Circle",
        };
        return { curve: { kind: "Curve", value: curve } };
      }
      case "curve.rectangle": {
        const center = this.vec(node, "center");
        const w = positiveOr(this.num(node, "width"), 1) / 2;
        const d = positiveOr(this.num(node, "depth"), 1) / 2;
        const curve: CurveData = {
          points: [
            { x: center.x - w, y: center.y - d, z: center.z },
            { x: center.x + w, y: center.y - d, z: center.z },
            { x: center.x + w, y: center.y + d, z: center.z },
            { x: center.x - w, y: center.y + d, z: center.z },
          ],
          closed: true,
          kind: "Rectangle",
        };
        return { curve: { kind: "Curve", value: curve } };
      }
      case "curve.polygon": {
        const curve: CurveData = {
          points: circlePoints(
            this.vec(node, "center"),
            positiveOr(this.num(node, "radius"), 1),
            clampInt(this.int(node, "sides"), 3, 128),
          ),
          closed: true,
          kind: "Polygon",
        };
        return { curve: { kind: "Curve", value: curve } };
      }
      case "curve.arc": {
        const center = this.vec(node, "center");
        const radius = positiveOr(this.num(node, "radius"), 1);
        const startDeg = finiteOr(this.num(node, "start_deg"), 0);
        const endDeg = finiteOr(this.num(node, "end_deg"), 180);
        const segments = clampInt(this.int(node, "segments"), 3, 256);
        const points: Vec3[] = [];
        for (let i = 0; i <= segments; i += 1) {
          const angle = ((startDeg + ((endDeg - startDeg) * i) / segments) * Math.PI) / 180;
          points.push({
            x: center.x + radius * Math.cos(angle),
            y: center.y + radius * Math.sin(angle),
            z: center.z,
          });
        }
        const curve: CurveData = { points, closed: false, kind: "Arc" };
        return { curve: { kind: "Curve", value: curve } };
      }
      case "curve.helix": {
        const origin = this.vec(node, "origin");
        const radius = positiveOr(this.num(node, "radius"), 1);
        const height = finiteOr(this.num(node, "height"), 0);
        const turns = finiteOr(this.num(node, "turns"), 0);
        const segments = clampInt(this.int(node, "segments"), 4, 512);
        const points: Vec3[] = [];
        for (let i = 0; i <= segments; i += 1) {
          const t = i / segments;
          const angle = t * turns * Math.PI * 2;
          points.push({
            x: origin.x + radius * Math.cos(angle),
            y: origin.y + radius * Math.sin(angle),
            z: origin.z + height * t,
          });
        }
        const curve: CurveData = { points, closed: false, kind: "Helix" };
        return { curve: { kind: "Curve", value: curve } };
      }
      case "curve.nurbs_wave": {
        const curve = nurbsWaveCurve(
          positiveOr(this.num(node, "span"), 12),
          finiteOr(this.num(node, "height"), 0),
          finiteOr(this.num(node, "amplitude"), 0),
          clampInt(this.int(node, "samples"), 4, 512),
        );
        return { curve: { kind: "Curve", value: curve } };
      }
      case "curve.arc_plane": {
        const curve = arcOnPlaneLocal(
          this.plane(node, "plane"),
          positiveOr(this.num(node, "radius"), 5),
          finiteOr(this.num(node, "start_deg"), 0),
          finiteOr(this.num(node, "end_deg"), 180),
          clampInt(this.int(node, "segments"), 1, 256),
        );
        return { curve: { kind: "Curve", value: curve } };
      }
      case "curve.circle_plane": {
        const curve = circleOnPlaneLocal(
          this.plane(node, "plane"),
          positiveOr(this.num(node, "radius"), 5),
          clampInt(this.int(node, "segments"), 3, 256),
        );
        return { curve: { kind: "Curve", value: curve } };
      }
      case "curve.rectangle_plane": {
        const curve = rectangleOnPlaneLocal(
          this.plane(node, "plane"),
          positiveOr(this.num(node, "width"), 6),
          positiveOr(this.num(node, "depth"), 4),
        );
        return { curve: { kind: "Curve", value: curve } };
      }
      case "curve.polyline": {
        const parsed = parsePointsJson(this.str(node, "points_json"));
        if ("error" in parsed) {
          this.diagnose(node.id, "warning", `curve.polyline: ${parsed.error}`);
          return { curve: emptyCurvePin() };
        }
        if (parsed.points.length === 0) {
          this.diagnose(node.id, "warning", "curve.polyline: points_json contains no points.");
          return { curve: emptyCurvePin() };
        }
        const closed = this.bool(node, "closed");
        const curve: CurveData = {
          points: effectivePointsVec(parsed.points, closed),
          closed,
          kind: "Polyline",
        };
        return { curve: { kind: "Curve", value: curve } };
      }
      case "curve.nurbs_points": {
        const parsed = parsePointsJson(this.str(node, "points_json"));
        if ("error" in parsed) {
          this.diagnose(node.id, "warning", `curve.nurbs_points: ${parsed.error}`);
          return { curve: emptyCurvePin() };
        }
        if (parsed.points.length === 0) {
          this.diagnose(node.id, "warning", "curve.nurbs_points: nurbs control points must not be empty.");
          return { curve: emptyCurvePin() };
        }
        const curve = nurbsCubicCurve(
          parsed.points,
          clampInt(this.int(node, "samples"), 1, 512),
          this.bool(node, "closed"),
        );
        return { curve: { kind: "Curve", value: curve } };
      }
      case "curve.rotate_axis": {
        const curve = rotateCurveAxisLocal(
          this.curve(node, "curve"),
          this.vec(node, "origin"),
          this.vec(node, "axis"),
          finiteOr(this.num(node, "angle_deg"), 90),
        );
        return { curve: { kind: "Curve", value: curve } };
      }
      case "nurbs.fillet_corner": {
        const built = filletCornerLocal(
          this.vec(node, "p0"),
          this.vec(node, "corner"),
          this.vec(node, "p1"),
          this.num(node, "radius"),
          this.int(node, "samples"),
        );
        if (!built) {
          this.diagnose(
            node.id, "warning",
            "nurbs.fillet_corner: corner cannot be filleted at the given radius.",
          );
          return { curve: emptyCurvePin(), t0: vecPin(0, 0, 0), t1: vecPin(0, 0, 0) };
        }
        return {
          curve: { kind: "Curve", value: built.curve },
          t0: vecPin(built.t0.x, built.t0.y, built.t0.z),
          t1: vecPin(built.t1.x, built.t1.y, built.t1.z),
        };
      }
      case "nurbs.offset_curve": {
        const source = this.curve(node, "curve");
        if (source.points.length === 0) {
          this.diagnose(node.id, "warning", "nurbs.offset_curve: input curve is empty.");
        }
        const curve = offsetCurveLocal(
          source,
          finiteOr(this.num(node, "distance"), 0),
          this.int(node, "samples"),
        );
        return { curve: { kind: "Curve", value: curve } };
      }
      case "nurbs.iso_curve": {
        const curve = isoCurveLocal(
          pinCurveListLocal(this.resolveInput(node, "curves")),
          this.bool(node, "along_u"),
          this.num(node, "param"),
          this.int(node, "samples"),
        );
        if (curve.points.length === 0) {
          this.diagnose(
            node.id, "warning",
            "nurbs.iso_curve: at least two non-empty curves are required.",
          );
        }
        return { curve: { kind: "Curve", value: curve } };
      }
      case "nurbs.curvature_sample": {
        const built = curvatureSampleLocal(
          pinCurveListLocal(this.resolveInput(node, "curves")),
          this.num(node, "u"),
          this.num(node, "v"),
        );
        if (!built) {
          this.diagnose(
            node.id, "warning",
            "nurbs.curvature_sample: at least two non-empty curves are required.",
          );
          return {
            point: vecPin(0, 0, 0), normal: vecPin(0, 0, 1),
            gaussian: fv(0), mean: fv(0),
          };
        }
        return {
          point: vecPin(built.point.x, built.point.y, built.point.z),
          normal: vecPin(built.normal.x, built.normal.y, built.normal.z),
          gaussian: fv(built.gaussian),
          mean: fv(built.mean),
        };
      }
      /* ---- Solid ---- */
      case "solid.box": {
        const mesh = makeBox(
          positiveOr(this.num(node, "width"), 2),
          positiveOr(this.num(node, "depth"), 2),
          positiveOr(this.num(node, "height"), 2),
          this.vec(node, "center"),
        );
        return { geometry: { kind: "Geometry", value: mesh } };
      }
      case "solid.cylinder": {
        const mesh = makeCylinder(
          positiveOr(this.num(node, "radius"), 1),
          positiveOr(this.num(node, "height"), 1),
          clampInt(this.int(node, "segments"), 3, 128),
          this.vec(node, "base"),
        );
        return { geometry: { kind: "Geometry", value: mesh } };
      }
      case "solid.sphere": {
        const u = clampInt(this.int(node, "segments"), 3, 128);
        const mesh = makeSphere(
          positiveOr(this.num(node, "radius"), 1),
          u,
          Math.max(3, Math.floor(u / 2)),
          this.vec(node, "center"),
        );
        return { geometry: { kind: "Geometry", value: mesh } };
      }
      case "solid.cone": {
        const mesh = makeCone(
          positiveOr(this.num(node, "radius"), 4),
          positiveOr(this.num(node, "height"), 10),
          clampInt(this.int(node, "segments"), 3, 128),
          this.vec(node, "base"),
        );
        return { geometry: { kind: "Geometry", value: mesh } };
      }
      case "solid.torus": {
        const mesh = makeTorus(
          positiveOr(this.num(node, "major_radius"), 6),
          positiveOr(this.num(node, "minor_radius"), 1.8),
          clampInt(this.int(node, "u_segments"), 3, 128),
          clampInt(this.int(node, "v_segments"), 3, 128),
          this.vec(node, "center"),
        );
        return { geometry: { kind: "Geometry", value: mesh } };
      }
      case "solid.plane": {
        const mesh = makePlaneSurface(
          positiveOr(this.num(node, "width"), 20),
          positiveOr(this.num(node, "depth"), 20),
          this.vec(node, "center"),
        );
        return { geometry: { kind: "Geometry", value: mesh } };
      }
      case "solid.extrude": {
        const input = this.resolveInput(node, "curve");
        const source = this.incoming.get(`${node.id}\0curve`);
        const route = source
          ? `Wire ${source.id}: ${source.from_node}.${source.from_pin} → ${node.id}.curve. `
          : `Input ${node.id}.curve. `;
        if (input.kind === "Geometry" || input.kind === "GeometryList") {
          this.diagnose(
            node.id,
            "error",
            `${route}solid.extrude: expected a Curve input but received ${input.kind} (mesh Geometry) — e.g. transform.move applied to a solid outputs Geometry, not a Curve. Connect a Curve (or a Move of a Curve) instead; no geometry was produced.`,
          );
          return { geometry: emptyGeometryPin() };
        }
        if (input.kind === "CurveList") {
          this.diagnose(
            node.id,
            "warning",
            route + "solid.extrude: CurveList input is not supported (expected a single Curve); refusing to silently use the first curve. Connect a single Curve instead; no geometry was produced.",
          );
          return { geometry: emptyGeometryPin() };
        }
        const mesh = extrudeCurveMesh(
          pinCurve(input),
          this.vec(node, "direction"),
          this.bool(node, "cap"),
        );
        return { geometry: { kind: "Geometry", value: mesh } };
      }
      case "solid.revolve": {
        const mesh = revolveCurveMesh(
          this.curve(node, "curve"),
          finiteOr(this.num(node, "angle_deg"), 360),
          clampInt(this.int(node, "segments"), 3, 128),
        );
        return { geometry: { kind: "Geometry", value: mesh } };
      }
      case "solid.pipe": {
        const mesh = pipeCurveMesh(
          this.curve(node, "curve"),
          positiveOr(this.num(node, "radius"), 0.25),
          clampInt(this.int(node, "segments"), 3, 64),
        );
        return { geometry: { kind: "Geometry", value: mesh } };
      }
      case "solid.loft_tower": {
        const { mesh, curves } = loftTower(
          positiveOr(this.num(node, "radius"), 1),
          clampInt(this.int(node, "sides"), 3, 64),
          Math.max(0, finiteOr(this.num(node, "height"), 0)),
          clampInt(this.int(node, "floors"), 1, 128),
          finiteOr(this.num(node, "twist_deg"), 0),
          Math.max(0, finiteOr(this.num(node, "taper"), 1)),
        );
        return {
          geometry: { kind: "Geometry", value: mesh },
          curves: { kind: "CurveList", value: curves },
        };
      }
      case "solid.beam": {
        const built = beamBetweenMesh(
          this.vec(node, "start"),
          this.vec(node, "end"),
          positiveOr(this.num(node, "width"), 0.4),
          positiveOr(this.num(node, "depth"), 0.4),
          finiteOr(this.num(node, "end_width"), 0),
          finiteOr(this.num(node, "end_depth"), 0),
        );
        if ("error" in built) {
          this.diagnose(node.id, "warning", `solid.beam: ${built.error}`);
          return { geometry: emptyGeometryPin() };
        }
        return { geometry: { kind: "Geometry", value: built.mesh } };
      }
      case "solid.sweep_rect": {
        const built = sweepRectMesh(
          this.curve(node, "curve"),
          positiveOr(this.num(node, "width"), 0.4),
          positiveOr(this.num(node, "depth"), 0.2),
          this.vec(node, "up"),
        );
        if ("error" in built) {
          this.diagnose(node.id, "warning", `solid.sweep_rect: ${built.error}`);
          return { geometry: emptyGeometryPin() };
        }
        return { geometry: { kind: "Geometry", value: built.mesh } };
      }
      case "solid.loft_sections": {
        const align = this.bool(node, "align_corners");
        let sections: CurveData[] = [];
        for (const pin of ["a", "b", "c", "d"]) {
          const input = this.resolveInput(node, pin);
          if (input.kind === "CurveList") {
            const wire = this.incoming.get(`${node.id}\0${pin}`);
            const route = wire
              ? `Wire ${wire.id}: ${wire.from_node}.${wire.from_pin} → ${node.id}.${pin}`
              : `Input ${node.id}.${pin}`;
            this.diagnose(node.id, "warning",
              `${route}. solid.loft_sections: expected a single Curve, received CurveList. Connect each section separately or use list.loft_curve_list.${align ? ALIGN_REFUSAL : ""}`);
            return { geometry: emptyGeometryPin() };
          }
          const section = pinCurve(input);
          if (section.points.length > 0) sections.push(section);
        }
        if (align) {
          const aligned = this.bool(node, "smooth") ? null : alignRectangleCorners(sections);
          if (!aligned) {
            this.diagnose(node.id, "error", ALIGN_REFUSAL);
            return { geometry: emptyGeometryPin() };
          }
          sections = aligned;
        }
        if (sections.length < 2) {
          this.diagnose(
            node.id, "warning",
            "solid.loft_sections: at least two non-empty section curves are required.",
          );
          return { geometry: emptyGeometryPin() };
        }
        if (this.bool(node, "smooth")) {
          try {
            if (sections.some(section => !section.closed)) throw Error("Expected closed sections");
            const rings = sections.map(section => effectivePointsVec(section.points, true).map(toPt));
            const text = this.str(node, "crease_columns").trim();
            if (text && !/^\d+(?:\s*[,，]\s*\d+)*$/.test(text)) throw Error("Creases: use 0, 4, …");
            const surface = smoothSectionLoft(rings, text ? text.split(/[,，]/).map(Number) : []);
            const mesh = surface.mesh(2, this.num(node, "span_steps"), this.bool(node, "cap"));
            return { geometry: { kind: "Geometry", value: mesh } };
          } catch (err) {
            this.diagnose(node.id, "warning", "Loft Sections (Web Hermite mesh): " + String(err));
            return { geometry: emptyGeometryPin() };
          }
        }
        const built = loftSectionsMesh(sections, this.bool(node, "cap"), true);
        if ("error" in built) {
          this.diagnose(node.id, "warning", `solid.loft_sections: ${built.error}`);
          return { geometry: emptyGeometryPin() };
        }
        if (mismatchedRectangleOrder(sections)) {
          this.diagnose(node.id, "warning", "Loft: rectangle corners do not correspond. For straight walls, match the starting corner and winding. Keep the order for intentional twist. 放样：矩形角点错位。直墙请对齐起点和绕向；有意扭转可保留。");
        }
        return { geometry: { kind: "Geometry", value: built.mesh } };
      }
      /* ---- Transform ---- */
      case "transform.move": {
        const input = this.resolveInput(node, "geometry");
        const offset = this.vec(node, "offset");
        if (input.kind === "Curve") {
          const curve = cloneCurve(input.value);
          return {
            geometry: {
              kind: "Curve",
              value: {
                ...curve,
                points: curve.points.map((p) => ({
                  x: p.x + offset.x,
                  y: p.y + offset.y,
                  z: p.z + offset.z,
                })),
              },
            },
          };
        }
        return { geometry: { kind: "Geometry", value: translateMesh(this.geometry(node, "geometry"), offset) } };
      }
      case "transform.rotate_z": {
        const input = this.resolveInput(node, "geometry");
        const angle = finiteOr(this.num(node, "angle_deg"), 0);
        const center = this.vec(node, "center");
        if (input.kind === "Curve") {
          const rotated = rotateCurveAxisLocal(input.value, center, { x: 0, y: 0, z: 1 }, angle);
          return { geometry: { kind: "Curve", value: { ...input.value, ...rotated } } };
        }
        return { geometry: { kind: "Geometry", value: rotateZMesh(pinGeometry(input), angle, center) } };
      }
      case "transform.rotate_axis": {
        const input = this.resolveInput(node, "geometry");
        const origin = this.vec(node, "origin");
        const axis = this.vec(node, "axis");
        const angle = finiteOr(this.num(node, "angle_deg"), 90);
        if (input.kind === "Curve") {
          const rotated = rotateCurveAxisLocal(input.value, origin, axis, angle);
          return { geometry: { kind: "Curve", value: { ...input.value, ...rotated } } };
        }
        return { geometry: { kind: "Geometry", value: rotateMeshAxisLocal(pinGeometry(input), origin, axis, angle) } };
      }
      case "transform.scale": {
        const input = this.resolveInput(node, "geometry");
        const factor = this.resolveInput(node, "factor");
        const center = this.vec(node, "center");
        if (input.kind === "Curve") {
          // A nonsingular diagonal map preserves straight segments, but
          // would mislabel a deformed Circle as a Circle.
          const linear = input.value.kind === "Line" || input.value.kind === "Polyline";
          const k = pinNumber(factor);
          const f = factor.kind === "Vec3" ? factor.value : { x: k, y: k, z: k };
          if (![f.x, f.y, f.z].every(v => Number.isFinite(v) && v !== 0) ||
              (!linear && (f.y !== f.x || f.z !== f.x))) {
            this.diagnose(node.id, "error",
              "transform.scale.factor: use finite, nonzero factors. Only Line and Polyline support non-uniform scale.");
            return { geometry: emptyGeometryPin() };
          }
          const points = input.value.points.map(p => ({
            x: center.x + (p.x - center.x) * f.x,
            y: center.y + (p.y - center.y) * f.y,
            z: center.z + (p.z - center.z) * f.z,
          }));
          return { geometry: { kind: "Curve", value: { ...input.value, points } } };
        }
        return { geometry: { kind: "Geometry", value: scaleMesh(pinGeometry(input), pinVec3(factor), center) } };
      }
      case "transform.twist": {
        const input = this.resolveInput(node, "geometry");
        if (input.kind === "Curve") {
          this.diagnose(node.id, "error",
            "transform.twist.geometry: Twist cannot preserve a Curve. Extrude first, then twist the mesh.");
          return { geometry: emptyGeometryPin() };
        }
        return { geometry: { kind: "Geometry", value: twistMesh(pinGeometry(input), finiteOr(this.num(node, "angle_deg"), 0)) } };
      }
      case "transform.linear_array":
        return { geometry: { kind: "Geometry", value: linearArrayMesh(this.geometry(node, "geometry"), clampInt(this.int(node, "count"), 1, 128), this.vec(node, "step")) } };
      case "transform.polar_array":
        return { geometry: { kind: "Geometry", value: polarArrayMesh(this.geometry(node, "geometry"), clampInt(this.int(node, "count"), 1, 128), this.vec(node, "center"), finiteOr(this.num(node, "total_angle_deg"), 360)) } };
      case "transform.mirror": {
        const origin = this.vec(node, "origin");
        const normal = this.vec(node, "normal");
        const mirrored = transformMeshLocal(this.geometry(node, "geometry"), {
          pivot: [origin.x, origin.y, origin.z],
          mirrorNormal: [normal.x, normal.y, normal.z],
        });
        return { geometry: { kind: "Geometry", value: mirrored } };
      }
      case "transform.merge":
        return { geometry: { kind: "Geometry", value: mergeMeshes([this.geometry(node, "a"), this.geometry(node, "b")]) } };
      case "transform.set_color": {
        const mesh = cloneMesh(this.geometry(node, "geometry"));
        mesh.color = [
          colorChannelLocal(this.num(node, "r"), 220),
          colorChannelLocal(this.num(node, "g"), 220),
          colorChannelLocal(this.num(node, "b"), 225),
        ];
        const nm = this.str(node, "name");
        if (nm.trim()) mesh.name = nm;
        return { geometry: { kind: "Geometry", value: mesh } };
      }
      case "transform.scale_xyz": {
        const sx = finiteOr(this.num(node, "sx"), 1);
        const sy = finiteOr(this.num(node, "sy"), 1);
        const sz = finiteOr(this.num(node, "sz"), 1);
        const scaled = scaleMesh(
          this.geometry(node, "geometry"),
          { x: sx, y: sy, z: sz },
          this.vec(node, "center"),
        );
        if (sx * sy * sz < 0) {
          for (let i = 0; i + 2 < scaled.indices.length; i += 3) {
            const tmp = scaled.indices[i + 1]!;
            scaled.indices[i + 1] = scaled.indices[i + 2]!;
            scaled.indices[i + 2] = tmp;
          }
          scaled.normals = scaled.normals.map((n) => [-n[0], -n[1], -n[2]] as Pt);
        }
        return { geometry: { kind: "Geometry", value: scaled } };
      }
      case "list.array_2d": {
        const source = this.geometry(node, "geometry");
        const countX = clampInt(this.int(node, "count_x"), 0, 128);
        const countY = clampInt(this.int(node, "count_y"), 0, 128);
        if (source.positions.length === 0) {
          this.diagnose(node.id, "warning", "list.array_2d: geometry is empty.");
          return {
            geometry: { kind: "Geometry", value: emptyMeshData(source.name) },
            list: { kind: "GeometryList", value: [] },
          };
        }
        if (countX === 0 || countY === 0) {
          return {
            geometry: { kind: "Geometry", value: emptyMeshData(source.name) },
            list: { kind: "GeometryList", value: [] },
          };
        }
        const stepX = finiteOr(this.num(node, "step_x"), 3.6);
        const stepY = finiteOr(this.num(node, "step_y"), 0);
        const stepZ = finiteOr(this.num(node, "step_z"), 3.2);
        const list: TriMeshData[] = [];
        for (let iy = 0; iy < countY; iy += 1) {
          for (let ix = 0; ix < countX; ix += 1) {
            list.push(translateMesh(source, { x: ix * stepX, y: iy * stepY, z: iy * stepZ }));
          }
        }
        let merged: TriMeshData;
        if (this.bool(node, "merge")) {
          merged = mergeMeshes(list);
          merged.color = [...source.color] as [number, number, number];
          if (source.name) merged.name = source.name;
        } else {
          merged = emptyMeshData(source.name);
          merged.color = [...source.color] as [number, number, number];
        }
        copyPbrLocal(source, merged);
        return {
          geometry: { kind: "Geometry", value: merged },
          list: { kind: "GeometryList", value: list },
        };
      }
      case "list.collect_geometry": {
        const list: TriMeshData[] = [];
        const pushValue = (value: PinValue) => {
          if (value.kind === "GeometryList") {
            for (const m of value.value) if (m.positions.length > 0) list.push(m);
          } else if (value.kind === "Geometry" && value.value.positions.length > 0) {
            list.push(value.value);
          }
        };
        pushValue(this.resolveInput(node, "list_a"));
        for (let i = 0; i < 8; i += 1) pushValue(this.resolveInput(node, `g${i}`));
        let geometry: TriMeshData;
        if (this.bool(node, "merge") && list.length > 0) {
          geometry = mergeMeshes(list);
          const named = list.find((m) => m.name.trim());
          if (named) geometry.name = named.name;
          const colored = list.find((m) => !isDefaultMeshColor(m.color));
          if (colored) geometry.color = [...colored.color] as [number, number, number];
        } else {
          geometry = emptyMeshData("");
        }
        const pbrSource = list.find(
          (m) => m.opacity !== undefined || m.roughness !== undefined || m.metalness !== undefined,
        );
        if (pbrSource) copyPbrLocal(pbrSource, geometry);
        return {
          list: { kind: "GeometryList", value: list },
          geometry: { kind: "Geometry", value: geometry },
        };
      }
      case "panel.louvers": {
        const curvesValue = this.resolveInput(node, "curves");
        const curves: CurveData[] =
          curvesValue.kind === "CurveList" ? curvesValue.value
          : curvesValue.kind === "Curve" ? [curvesValue.value]
          : [];
        const mesh = louversMeshLocal(
          curves,
          clampInt(this.int(node, "u_divs"), 1, 96),
          clampInt(this.int(node, "v_divs"), 1, 32),
          this.num(node, "blade_d"),
          this.num(node, "blade_t"),
          finiteOr(this.num(node, "open_angle_deg"), 35),
          this.bool(node, "along_u"),
          this.num(node, "radius"),
          this.num(node, "height"),
          this.vec(node, "center"),
        );
        return { geometry: { kind: "Geometry", value: mesh } };
      }
      case "arch.box_frame": {
        const mesh = boxFrameMeshLocal(
          this.num(node, "width"), this.num(node, "depth"), this.num(node, "height"),
          this.num(node, "wall_t"), this.num(node, "slab_t"),
          this.bool(node, "back_wall"), this.vec(node, "origin"),
        );
        return { geometry: { kind: "Geometry", value: mesh } };
      }
      case "arch.window_bay": {
        const { frame, glass } = windowBayMeshesLocal(
          this.num(node, "width"), this.num(node, "height"), this.num(node, "recess_depth"),
          this.num(node, "frame_w"),
          clampInt(this.int(node, "cols"), 1, 64), clampInt(this.int(node, "rows"), 1, 64),
          this.num(node, "mullion_w"), this.vec(node, "origin"),
        );
        return {
          frame: { kind: "Geometry", value: frame },
          glass: { kind: "Geometry", value: glass },
        };
      }
      case "arch.fluted_pier": {
        const mesh = flutedPierMeshLocal(
          this.num(node, "width"), this.num(node, "depth"), this.num(node, "height"),
          this.num(node, "flute_depth"), clampInt(this.int(node, "segments"), 1, 128),
          this.vec(node, "origin"),
        );
        return { geometry: { kind: "Geometry", value: mesh } };
      }
      case "arch.tapered_piloti": {
        const mesh = taperedPilotiMeshLocal(
          this.num(node, "bottom_w"), this.num(node, "bottom_d"),
          this.num(node, "top_w"), this.num(node, "top_d"),
          this.num(node, "height"), this.vec(node, "origin"),
        );
        return { geometry: { kind: "Geometry", value: mesh } };
      }
      /* ---- Wave-J: PBR material, CSG booleans, slice, sweep, curtain, blocks ---- */
      case "material.pbr": {
        const mesh = cloneMesh(this.geometry(node, "geometry"));
        const r = this.num(node, "r");
        const g = this.num(node, "g");
        const b = this.num(node, "b");
        if (r >= 0 && g >= 0 && b >= 0) {
          mesh.color = [
            colorChannelLocal(r, 0),
            colorChannelLocal(g, 0),
            colorChannelLocal(b, 0),
          ];
        }
        applyPbrLocal(
          mesh,
          this.num(node, "opacity"),
          this.num(node, "roughness"),
          this.num(node, "metalness"),
        );
        const nm = this.str(node, "name");
        if (nm) mesh.name = nm;
        return { geometry: { kind: "Geometry", value: mesh } };
      }
      case "solid.boolean_union": {
        const mesh = booleanFallbackLocal(
          this.geometry(node, "a"), this.geometry(node, "b"), "union",
        );
        return { geometry: { kind: "Geometry", value: mesh } };
      }
      case "solid.boolean_difference": {
        const mesh = booleanFallbackLocal(
          this.geometry(node, "a"), this.geometry(node, "b"), "difference",
        );
        return { geometry: { kind: "Geometry", value: mesh } };
      }
      case "solid.boolean_intersection": {
        const mesh = booleanFallbackLocal(
          this.geometry(node, "a"), this.geometry(node, "b"), "intersection",
        );
        return { geometry: { kind: "Geometry", value: mesh } };
      }
      case "solid.slice_plane": {
        const origin = this.vec(node, "origin");
        const normal = this.vec(node, "normal");
        if (Math.hypot(normal.x, normal.y, normal.z) < 1e-12) {
          this.diagnose(node.id, "warning", "solid.slice_plane: normal must be a non-zero vector.");
        }
        const { front, back } = slicePlaneMeshesLocal(
          this.geometry(node, "geometry"), origin, normal, this.bool(node, "cap"),
        );
        return {
          front: { kind: "Geometry", value: front },
          back: { kind: "Geometry", value: back },
        };
      }
      case "arch.sweep_profile": {
        const parsed = parseProfileJsonLocal(this.str(node, "profile_xy_json"));
        if ("error" in parsed) {
          this.diagnose(node.id, "warning", `arch.sweep_profile: ${parsed.error}`);
          return { geometry: emptyGeometryPin() };
        }
        const pathValue = this.resolveInput(node, "path");
        let pathPts: Pt[];
        if (pathValue.kind === "Curve" && pathValue.value.points.length > 0) {
          pathPts = pathValue.value.points.map(toPt);
        } else {
          const parsedPath = parsePointsJson(this.str(node, "path_points_json"));
          if ("error" in parsedPath) {
            this.diagnose(node.id, "warning", `arch.sweep_profile: ${parsedPath.error}`);
            return { geometry: emptyGeometryPin() };
          }
          pathPts = parsedPath.points.map(toPt);
        }
        const built = sweepProfileMeshLocal(
          parsed.profile, pathPts, this.bool(node, "closed_path"), this.vec(node, "up"),
        );
        if ("error" in built) {
          this.diagnose(node.id, "warning", `arch.sweep_profile: ${built.error}`);
          return { geometry: emptyGeometryPin() };
        }
        return { geometry: { kind: "Geometry", value: built.mesh } };
      }
      case "arch.glass_curtain": {
        const curvesValue = this.resolveInput(node, "curves");
        const curves: CurveData[] =
          curvesValue.kind === "CurveList" ? curvesValue.value
          : curvesValue.kind === "Curve" ? [curvesValue.value]
          : [];
        if (curves.filter((c) => c.points.length > 0).length < 2) {
          this.diagnose(
            node.id, "warning",
            "arch.glass_curtain: at least two non-empty section curves are required.",
          );
        }
        const { frames, glass } = glassCurtainMeshesLocal(
          curves,
          clampInt(this.int(node, "u_divs"), 1, 96),
          this.num(node, "mullion_w"),
          this.num(node, "mullion_d"),
          this.num(node, "glass_opacity"),
          this.num(node, "glass_r"), this.num(node, "glass_g"), this.num(node, "glass_b"),
          this.num(node, "frame_r"), this.num(node, "frame_g"), this.num(node, "frame_b"),
        );
        return {
          frames: { kind: "Geometry", value: frames },
          glass: { kind: "Geometry", value: glass },
        };
      }
      case "block.instance_array": {
        const parsed = parseInstanceTransformsLocal(this.str(node, "transforms_json"));
        if ("error" in parsed) {
          this.diagnose(node.id, "warning", `block.instance_array: ${parsed.error}`);
          return { geometry: emptyGeometryPin() };
        }
        const mesh = instanceArrayMeshLocal(this.geometry(node, "geometry"), parsed.transforms);
        return { geometry: { kind: "Geometry", value: mesh } };
      }
      /* ---- R6-1e: math.graph_mapper ---- */
      case "math.graph_mapper": {
        const values = this.floatList(node, "values");
        const mapped = graphMapperLocal(
          values,
          this.str(node, "kind"),
          this.num(node, "p0"),
          this.num(node, "p1"),
        );
        if (mapped.unknownKind) {
          this.diagnose(
            node.id, "warning",
            `math.graph_mapper: unknown kind '${this.str(node, "kind").trim().toLowerCase()}'; expected bezier, gaussian, sine or power. Returning values unchanged.`,
          );
        }
        return { values: { kind: "FloatList", value: mapped.values } };
      }
      /* ---- R6-1e: list.* scalar/list nodes ---- */
      case "list.range": {
        const start = finiteOr(this.num(node, "start"), 0);
        const end = finiteOr(this.num(node, "end"), 10);
        const countIsSteps = this.bool(node, "count_is_steps");
        const steps = countIsSteps ? this.num(node, "count") : 0;
        const valid = !countIsSteps || (Number.isSafeInteger(steps) && steps > 0 && steps < R6_MAX_LIST_COUNT);
        if (!valid) this.diagnose(node.id, "error", "list.range: steps must be a positive integer below 100000.");
        const count = !valid ? 0 : countIsSteps ? steps + 1 : clampInt(this.int(node, "count"), 0, R6_MAX_LIST_COUNT);
        let values: number[];
        if (count === 0) values = [];
        else if (count === 1) values = [start];
        else {
          values = Array.from({ length: count }, (_, i) => start + ((end - start) * i) / (count - 1));
          values[count - 1] = end;
        }
        return { values: { kind: "FloatList", value: values } };
      }
      case "list.series": {
        const start = finiteOr(this.num(node, "start"), 0);
        const step = finiteOr(this.num(node, "step"), 1);
        const count = clampInt(this.int(node, "count"), 0, R6_MAX_LIST_COUNT);
        return {
          values: {
            kind: "FloatList",
            value: Array.from({ length: count }, (_, i) => start + step * i),
          },
        };
      }
      case "list.length": {
        const value = this.resolveInput(node, "values");
        let count = 0;
        if (
          value.kind === "FloatList" || value.kind === "Vec3List"
          || value.kind === "CurveList" || value.kind === "GeometryList"
        ) {
          count = value.value.length;
        }
        return { count: iv(count) };
      }
      case "list.get_float": {
        const values = this.floatList(node, "values");
        if (values.length === 0) {
          this.diagnose(node.id, "warning", "list.get_float: values list is empty, returning 0.");
          return { value: fv(0) };
        }
        let index = this.int(node, "index");
        if (index < 0) index += values.length;
        index = Math.min(values.length - 1, Math.max(0, index));
        return { value: fv(values[index] as number) };
      }
      case "list.remap": {
        const inMin = finiteOr(this.num(node, "in_min"), 0);
        const inMax = finiteOr(this.num(node, "in_max"), 1);
        const outMin = finiteOr(this.num(node, "out_min"), 0);
        const outMax = finiteOr(this.num(node, "out_max"), 1);
        return {
          values: {
            kind: "FloatList",
            value: this.floatList(node, "values").map((v) => remapFloatLocal(v, inMin, inMax, outMin, outMax)),
          },
        };
      }
      case "list.eval_expr": {
        const values = this.floatList(node, "values");
        const exprText = this.str(node, "expr").trim() === "" ? "t" : this.str(node, "expr");
        const evaluated = evalExprListLocal(exprText, values);
        if ("error" in evaluated) {
          this.diagnose(
            node.id, "warning",
            `list.eval_expr: ${evaluated.error}; returning values unchanged.`,
          );
          return { values: { kind: "FloatList", value: values.map((v) => finiteOr(v, 0)) } };
        }
        if (evaluated.hadError) {
          this.diagnose(
            node.id, "warning",
            "list.eval_expr: some elements failed to evaluate (division by zero, sqrt of a negative, ...) and were replaced with 0.",
          );
        }
        return { values: { kind: "FloatList", value: evaluated.values } };
      }
      case "list.make_vec3": {
        const xs = this.floatList(node, "xs");
        const ys = this.floatList(node, "ys");
        const zs = this.floatList(node, "zs");
        const count = Math.max(xs.length, ys.length, zs.length);
        const points: Vec3[] = [];
        for (let i = 0; i < count; i += 1) {
          points.push({
            x: broadcastFloatLocal(xs, i),
            y: broadcastFloatLocal(ys, i),
            z: broadcastFloatLocal(zs, i),
          });
        }
        return { points: { kind: "Vec3List", value: points } };
      }
      case "list.curve_divide": {
        const curve = this.curve(node, "curve");
        const count = clampInt(this.int(node, "count"), 1, R6_MAX_LIST_COUNT);
        if (curve.points.length === 0) {
          this.diagnose(node.id, "warning", "list.curve_divide: curve is empty.");
          return {
            points: { kind: "Vec3List", value: [] },
            params: { kind: "FloatList", value: [] },
          };
        }
        const points = sampleCurveData(curve, count);
        const params: number[] = points.length <= 1
          ? points.map(() => 0)
          : points.map((_, i) => (curve.closed ? i / points.length : i / (points.length - 1)));
        return {
          points: { kind: "Vec3List", value: points },
          params: { kind: "FloatList", value: params },
        };
      }
      case "list.beams_between": {
        const starts = this.vec3List(node, "starts");
        const ends = this.vec3List(node, "ends");
        const width = positiveOr(this.num(node, "width"), 0.2);
        const depth = positiveOr(this.num(node, "depth"), 0.2);
        if (starts.length === 0 || ends.length === 0) {
          this.diagnose(node.id, "warning", "list.beams_between: starts and ends must be non-empty.");
          return { geometry: emptyGeometryPin() };
        }
        const count = Math.max(starts.length, ends.length);
        const beams: TriMeshData[] = [];
        let failures = 0;
        for (let i = 0; i < count; i += 1) {
          const built = beamBetweenMesh(
            starts[Math.min(i, starts.length - 1)] as Vec3,
            ends[Math.min(i, ends.length - 1)] as Vec3,
            width, depth, 0, 0,
          );
          if ("error" in built) failures += 1;
          else beams.push(built.mesh);
        }
        if (failures > 0) {
          this.diagnose(
            node.id, "warning",
            `list.beams_between: ${failures} beam(s) skipped (degenerate or non-finite endpoints).`,
          );
        }
        return { geometry: { kind: "Geometry", value: beams.length > 0 ? mergeMeshes(beams) : emptyMeshData("") } };
      }
      case "list.copy_to_points": {
        const source = this.geometry(node, "geometry");
        const points = this.vec3List(node, "points");
        if (source.positions.length === 0 || points.length === 0) {
          this.diagnose(node.id, "warning", "list.copy_to_points: geometry and points must be non-empty.");
          return { geometry: emptyGeometryPin() };
        }
        const merged = mergeMeshes(points.map((pt) => translateMesh(source, pt)));
        merged.color = [...source.color] as [number, number, number];
        if (source.name) merged.name = source.name;
        copyPbrLocal(source, merged);
        return { geometry: { kind: "Geometry", value: merged } };
      }
      case "list.loft_curve_list": {
        const curves = this.curveList(node, "curves").filter((c) => c.points.length > 0);
        if (curves.length < 2) {
          this.diagnose(node.id, "warning", "list.loft_curve_list: loft needs at least two non-empty sections.");
          return { geometry: emptyGeometryPin() };
        }
        const built = loftSectionsMesh(curves, this.bool(node, "cap"));
        if ("error" in built) {
          this.diagnose(node.id, "warning", `list.loft_curve_list: ${built.error}`);
          return { geometry: emptyGeometryPin() };
        }
        return { geometry: { kind: "Geometry", value: built.mesh } };
      }
      case "list.polyline_from_points": {
        const points = this.vec3List(node, "points");
        if (points.length === 0) {
          this.diagnose(node.id, "warning", "list.polyline_from_points: points list is empty.");
          return { curve: emptyCurvePin() };
        }
        const closed = this.bool(node, "closed");
        const curve: CurveData = {
          points: effectivePointsVec(points, closed),
          closed,
          kind: "Polyline",
        };
        return { curve: { kind: "Curve", value: curve } };
      }
      case "list.nurbs_from_points": {
        const points = this.vec3List(node, "points");
        if (points.length < 2) {
          this.diagnose(node.id, "warning", "list.nurbs_from_points: at least two points are required.");
          return { curve: emptyCurvePin() };
        }
        const curve = nurbsCubicCurve(
          points,
          clampInt(this.int(node, "samples"), 1, 512),
          this.bool(node, "closed"),
        );
        return { curve: { kind: "Curve", value: curve } };
      }
      case "list.collect_curves":
      case "list.collect_curves_dynamic": {
        const curves: CurveData[] = [];
        const pushList = (value: PinValue) => {
          if (value.kind === "CurveList") {
            for (const c of value.value) if (c.points.length > 0) curves.push(cloneCurve(c));
          } else if (value.kind === "Curve" && value.value.points.length > 0) {
            curves.push(cloneCurve(value.value));
          }
        };
        pushList(this.resolveInput(node, "list_a"));
        pushList(this.resolveInput(node, "list_b"));
        const extra = node.kind === "list.collect_curves" ? 12 : 8;
        for (let i = 0; i < extra; i += 1) pushList(this.resolveInput(node, `c${i}`));
        if (node.kind === "list.collect_curves") {
          return {
            curves: { kind: "CurveList", value: curves },
            count: iv(curves.length),
          };
        }
        return { curves: { kind: "CurveList", value: curves } };
      }
      /* ---- R6-1e: solid.chamfer_box ---- */
      case "solid.chamfer_box": {
        const mesh = chamferBoxMeshLocal(
          this.num(node, "width"), this.num(node, "depth"), this.num(node, "height"),
          this.num(node, "bevel"), this.vec(node, "center"),
        );
        return { geometry: { kind: "Geometry", value: mesh } };
      }
      /* ---- R6-1e: nurbs.* tessellated previews (exact B-Rep pins omitted in TS) ---- */
      case "nurbs.cylinder": {
        const mesh = makeCylinder(
          positiveOr(this.num(node, "radius"), 1),
          positiveOr(this.num(node, "height"), 2),
          clampInt(this.int(node, "u_steps"), 1, 128),
          this.vec(node, "base"),
        );
        return { geometry: { kind: "Geometry", value: mesh } };
      }
      case "nurbs.sphere": {
        const mesh = makeSphere(
          positiveOr(this.num(node, "radius"), 1),
          clampInt(this.int(node, "u_steps"), 1, 128),
          clampInt(this.int(node, "v_steps"), 1, 128),
          this.vec(node, "center"),
        );
        return { geometry: { kind: "Geometry", value: mesh } };
      }
      case "nurbs.torus": {
        const mesh = makeTorus(
          positiveOr(this.num(node, "major_radius"), 6),
          positiveOr(this.num(node, "minor_radius"), 1.8),
          clampInt(this.int(node, "u_steps"), 1, 128),
          clampInt(this.int(node, "v_steps"), 1, 128),
          this.vec(node, "center"),
        );
        return { geometry: { kind: "Geometry", value: mesh } };
      }
      case "nurbs.extrude": {
        const curve = this.curve(node, "curve");
        const usable = curve.points.length >= 2
          && curve.points.every((p) => Number.isFinite(p.x) && Number.isFinite(p.y) && Number.isFinite(p.z));
        if (!usable) {
          this.diagnose(node.id, "warning", "nurbs.extrude: curve must have at least two finite points.");
          return { geometry: emptyGeometryPin() };
        }
        const mesh = extrudeCurveMesh(curve, this.vec(node, "direction"), true);
        return { geometry: { kind: "Geometry", value: mesh } };
      }
      case "nurbs.revolve": {
        const curve = this.curve(node, "curve");
        if (curve.points.length < 2) {
          this.diagnose(node.id, "warning", "nurbs.revolve: curve must have at least two finite points.");
          return { geometry: emptyGeometryPin() };
        }
        const built = revolveArbitraryMeshLocal(
          curve,
          this.vec(node, "axis_origin"),
          this.vec(node, "axis_dir"),
          this.num(node, "angle_deg"),
          this.int(node, "u_steps"),
          this.int(node, "v_steps"),
        );
        if ("error" in built) {
          this.diagnose(node.id, "warning", `nurbs.revolve: ${built.error}`);
          return { geometry: emptyGeometryPin() };
        }
        return { geometry: { kind: "Geometry", value: built.mesh } };
      }
      case "nurbs.loft": {
        const input = this.curveList(node, "curves");
        if (this.bool(node, "polyline4_v1")) {
          const explicit = (id: string) => this.incoming.has(`${node.id}\0${id}`) || id in node.params;
          const count = (axis: string) => {
            const samples = axis + "_samples", steps = axis + "_steps";
            const value = this.int(node, explicit(samples) || !explicit(steps) ? samples : steps);
            return axis === "u" && input[0]?.points.length > 128 ? value : clampInt(value, 1, 128);
          };
          try {
            const mesh = polyline4Loft(input, count("u"), count("v"));
            return { geometry: { kind: "Geometry", value: mesh } };
          } catch (error) {
            this.diagnose(node.id, "warning", "nurbs.loft polyline4_v1: " + String(error));
            return { geometry: emptyGeometryPin() };
          }
        }
        const curves = input.filter(c => c.points.length >= 2);
        if (curves.length < 2) {
          this.diagnose(node.id, "warning", "nurbs.loft: at least two non-empty curves are required.");
          return { geometry: emptyGeometryPin() };
        }
        const built = loftSectionsMesh(curves, false);
        if ("error" in built) {
          this.diagnose(node.id, "warning", `nurbs.loft: ${built.error}`);
          return { geometry: emptyGeometryPin() };
        }
        return { geometry: { kind: "Geometry", value: built.mesh } };
      }
      case "nurbs.sweep1": {
        const rail = this.curve(node, "rail");
        const profile = this.curve(node, "profile");
        if (rail.points.length < 2 || profile.points.length < 2) {
          this.diagnose(node.id, "warning", "nurbs.sweep1: rail and profile must each have at least two finite points.");
          return { geometry: emptyGeometryPin() };
        }
        const built = sweep1MeshLocal(rail, profile);
        if ("error" in built) {
          this.diagnose(node.id, "warning", `nurbs.sweep1: ${built.error}`);
          return { geometry: emptyGeometryPin() };
        }
        return { geometry: { kind: "Geometry", value: built.mesh } };
      }
      case "nurbs.curve_high_degree": {
        const pointsValue = this.resolveInput(node, "points_json");
        let points: Vec3[] | null = null;
        let pointsError: string | null = null;
        if (pointsValue.kind === "Vec3List") {
          points = pointsValue.value.map((p) => ({ x: p.x, y: p.y, z: p.z }));
        } else if (pointsValue.kind === "Curve") {
          points = pointsValue.value.points;
        } else {
          const parsed = parsePointsJson(this.str(node, "points_json"));
          if ("error" in parsed) pointsError = parsed.error;
          else points = parsed.points;
        }
        if (pointsError !== null || points === null || points.length < 2) {
          this.diagnose(
            node.id, "warning",
            pointsError !== null
              ? `nurbs.curve_high_degree: ${pointsError}`
              : "nurbs.curve_high_degree: at least two points are required.",
          );
          return { curve: emptyCurvePin() };
        }
        const weightsValue = this.resolveInput(node, "weights_json");
        let weights: number[] | null = null;
        let weightsWarning: string | null = null;
        if (weightsValue.kind === "FloatList") {
          if (weightsValue.value.every((w) => Number.isFinite(w) && w > 0)) weights = [...weightsValue.value];
          else weightsWarning = "weights must be positive and finite";
        } else if (weightsValue.kind === "Float") {
          weights = [weightsValue.value];
        } else {
          const parsedWeights = parseWeightsJsonLocal(this.str(node, "weights_json"));
          if ("error" in parsedWeights) weightsWarning = parsedWeights.error;
          else weights = parsedWeights.weights;
        }
        let usedWeights: number[];
        if (weightsWarning !== null) {
          this.diagnose(node.id, "warning", `nurbs.curve_high_degree: ${weightsWarning}`);
          usedWeights = points.map(() => 1);
        } else if (weights !== null && weights.length === points.length
          && weights.every((w) => Number.isFinite(w) && w > 0)) {
          usedWeights = weights;
        } else if (weights !== null && weights.length === points.length) {
          this.diagnose(node.id, "warning", "nurbs.curve_high_degree: weights must be positive and finite");
          usedWeights = points.map(() => 1);
        } else if (weights !== null) {
          this.diagnose(
            node.id, "warning",
            "nurbs.curve_high_degree: weights_json length does not match points_json; using unit weights.",
          );
          usedWeights = points.map(() => 1);
        } else {
          usedWeights = points.map(() => 1);
        }
        const built = nurbsWeightedCurveLocal(
          points, usedWeights, this.int(node, "degree"), this.bool(node, "closed"), 48,
        );
        if ("error" in built) {
          this.diagnose(node.id, "warning", `nurbs.curve_high_degree: ${built.error}`);
          return { curve: emptyCurvePin() };
        }
        return { curve: { kind: "Curve", value: built.curve } };
      }
      case "nurbs.crv_2view": {
        const plan = this.curve(node, "plan_curve");
        const elev = this.curve(node, "elev_curve");
        if (plan.points.length < 2 || elev.points.length < 2) {
          this.diagnose(
            node.id, "warning",
            "nurbs.crv_2view: plan and elevation curves must each have at least two finite points.",
          );
          return { curve: emptyCurvePin() };
        }
        const built = crv2ViewLocal(plan, elev, clampInt(this.int(node, "samples"), 2, 512));
        if ("error" in built) {
          this.diagnose(node.id, "warning", `nurbs.crv_2view: ${built.error}`);
          return { curve: emptyCurvePin() };
        }
        return { curve: { kind: "Curve", value: built.curve } };
      }
      case "nurbs.blend_curves": {
        const built = blendCurvesLocal(
          this.curve(node, "c0"),
          this.curve(node, "c1"),
          this.bool(node, "g2"),
          this.num(node, "bulge0"),
          this.num(node, "bulge1"),
        );
        if ("error" in built) {
          this.diagnose(node.id, "warning", `nurbs.blend_curves: ${built.error}`);
          return { curve: emptyCurvePin() };
        }
        return { curve: { kind: "Curve", value: built.curve } };
      }
      case "nurbs.rebuild_curve": {
        const built = rebuildCurveLocal(
          this.curve(node, "curve"),
          this.int(node, "degree"),
          this.int(node, "ctrl_count"),
        );
        if ("error" in built) {
          this.diagnose(node.id, "warning", `nurbs.rebuild_curve: ${built.error}`);
          return { curve: emptyCurvePin() };
        }
        return { curve: { kind: "Curve", value: built.curve } };
      }
      case "nurbs.perp_frames": {
        const count = clampInt(this.int(node, "count"), 0, 1024);
        const curve = this.curve(node, "curve");
        const built = perpFramesLocal(curve, count);
        if ("error" in built) {
          if (count > 0) this.diagnose(node.id, "warning", `nurbs.perp_frames: ${built.error}`);
          return {
            points: { kind: "Vec3List", value: [] },
            tangents: { kind: "Vec3List", value: [] },
            normals: { kind: "Vec3List", value: [] },
            binormals: { kind: "Vec3List", value: [] },
          };
        }
        return {
          points: { kind: "Vec3List", value: built.points },
          tangents: { kind: "Vec3List", value: built.tangents },
          normals: { kind: "Vec3List", value: built.normals },
          binormals: { kind: "Vec3List", value: built.binormals },
        };
      }
      case "nurbs.sweep2": {
        const rail1 = this.curve(node, "rail1");
        const rail2 = this.curve(node, "rail2");
        const profiles = this.curveList(node, "profiles");
        const thickness = finiteOr(this.num(node, "thickness"), 0);
        if (rail1.points.length < 2 || rail2.points.length < 2 || profiles.length === 0) {
          this.diagnose(
            node.id, "warning",
            "nurbs.sweep2: rails must be non-empty and at least one profile is required.",
          );
          return { geometry: emptyGeometryPin() };
        }
        const built = sweep2MeshLocal(
          rail1, rail2, profiles,
          clampInt(this.int(node, "u_samples"), 1, 128),
          clampInt(this.int(node, "v_samples"), 1, 128),
        );
        if ("error" in built) {
          this.diagnose(node.id, "warning", `nurbs.sweep2: ${built.error}`);
          return { geometry: emptyGeometryPin() };
        }
        const mesh = Math.abs(thickness) >= 1e-12
          ? shellPreviewMeshLocal(built.mesh, thickness)
          : built.mesh;
        return { geometry: { kind: "Geometry", value: mesh } };
      }
      case "nurbs.network_srf": {
        const uCurves = this.curveList(node, "u_curves");
        const vCurves = this.curveList(node, "v_curves");
        const thickness = finiteOr(this.num(node, "thickness"), 0);
        const uGrid = gridSurfaceLocal(uCurves);
        const vGrid = gridSurfaceLocal(vCurves);
        if (!uGrid || !vGrid) {
          this.diagnose(
            node.id, "warning",
            "nurbs.network_srf: at least one u curve and one v curve are required.",
          );
          return { geometry: emptyGeometryPin() };
        }
        const mesh = gridSurfaceMeshLocal(
          (u, v) => scalePt(
            addPt(evalGridSurfaceLocal(uGrid, u, v), evalGridSurfaceLocal(vGrid, v, u)),
            0.5,
          ),
          clampInt(this.int(node, "u_samples"), 1, 128),
          clampInt(this.int(node, "v_samples"), 1, 128),
          "NurbsNetworkSrf",
        );
        return {
          geometry: {
            kind: "Geometry",
            value: Math.abs(thickness) >= 1e-12 ? shellPreviewMeshLocal(mesh, thickness) : mesh,
          },
        };
      }
      case "nurbs.blend_srf": {
        const thickness = finiteOr(this.num(node, "thickness"), 0);
        const edgeCurveOf = (mesh: TriMeshData, edge: number): CurveData | null => {
          const loop = boundaryLoopLocal(mesh);
          if (!loop || loop.length < 3) return null;
          const axisIdx = edge <= 1 ? 0 : 1;
          const coords = loop.map((p) => p[axisIdx] as number);
          const lo = Math.min(...coords);
          const hi = Math.max(...coords);
          const span = hi - lo;
          const target = edge % 2 === 0 ? lo : hi;
          const near = loop.filter((p) => Math.abs((p[axisIdx] as number) - target) <= Math.max(span * 0.15, 1e-9));
          const pts = (near.length >= 2 ? near : loop)
            .map(toVec3)
            .sort((a, b) => {
              const ka = axisIdx === 0 ? a.y : a.x;
              const kb = axisIdx === 0 ? b.y : b.x;
              return ka - kb;
            });
          if (pts.length < 2) return null;
          return {
            points: sampleCurveData({ points: pts, closed: false, kind: "Polyline" }, 16),
            closed: false,
            kind: "Nurbs",
          };
        };
        const curveA = edgeCurveOf(this.geometry(node, "srf_a"), clampInt(this.int(node, "edge_a"), 0, 3));
        const curveB = edgeCurveOf(this.geometry(node, "srf_b"), clampInt(this.int(node, "edge_b"), 0, 3));
        if (!curveA || !curveB) {
          this.diagnose(
            node.id, "warning",
            "nurbs.blend_srf: srf_a and srf_b must each carry a B-Rep face.",
          );
          return { geometry: emptyGeometryPin() };
        }
        const built = loftSectionsMesh([curveA, curveB], false);
        if ("error" in built) {
          this.diagnose(node.id, "warning", `nurbs.blend_srf: ${built.error}`);
          return { geometry: emptyGeometryPin() };
        }
        const mesh = Math.abs(thickness) >= 1e-12
          ? shellPreviewMeshLocal(built.mesh, thickness)
          : built.mesh;
        return { geometry: { kind: "Geometry", value: mesh } };
      }
      case "nurbs.planar_trimmed": {
        const outer = this.curve(node, "outer_curve");
        if (outer.points.length < 2) {
          this.diagnose(node.id, "warning", "nurbs.planar_trimmed: outer_curve must have at least two finite points.");
          return { geometry: emptyGeometryPin() };
        }
        const built = planarTrimmedMeshLocal(
          outer, finiteOr(this.num(node, "thickness"), 0), "NurbsPlanarTrimmed",
        );
        if ("error" in built) {
          this.diagnose(node.id, "warning", `nurbs.planar_trimmed: ${built.error}`);
          return { geometry: emptyGeometryPin() };
        }
        return { geometry: { kind: "Geometry", value: built.mesh } };
      }
      case "nurbs.trim_srf": {
        const surface = this.geometry(node, "surface");
        const outer = this.curve(node, "outer_curve");
        if (surface.positions.length === 0 || outer.points.length < 2) {
          this.diagnose(
            node.id, "warning",
            "nurbs.trim_srf: surface must carry a B-Rep face and outer_curve at least two finite points.",
          );
          return { geometry: emptyGeometryPin() };
        }
        // Browser preview: the tessellated face stands in for the trimmed face.
        const thickness = finiteOr(this.num(node, "thickness"), 0);
        const mesh = Math.abs(thickness) >= 1e-12
          ? shellPreviewMeshLocal(cloneMesh(surface), thickness)
          : cloneMesh(surface);
        return { geometry: { kind: "Geometry", value: mesh } };
      }
      case "nurbs.project_curve": {
        const curve = this.curve(node, "curve");
        const surface = this.geometry(node, "surface");
        if (curve.points.length < 2 || surface.positions.length === 0) {
          this.diagnose(
            node.id, "warning",
            "nurbs.project_curve: curve must have at least two finite points and surface must carry a B-Rep face.",
          );
          return { curve: emptyCurvePin() };
        }
        const projected = projectOntoMeshLocal(
          curve, surface, clampInt(this.int(node, "samples"), 2, 512),
        );
        return { curve: { kind: "Curve", value: projected } };
      }
      case "nurbs.offset_shell": {
        const source = this.geometry(node, "brep");
        if (source.positions.length === 0) {
          this.diagnose(node.id, "warning", "nurbs.offset_shell: brep must carry at least one trimmed face.");
          return { geometry: emptyGeometryPin() };
        }
        const mesh = offsetMeshLocal(source, finiteOr(this.num(node, "thickness"), 0.5));
        return { geometry: { kind: "Geometry", value: mesh } };
      }
      /* ---- R6-1e: panel.* ---- */
      case "panel.shell": {
        const curves = this.curveList(node, "curves").filter((c) => c.points.length >= 2);
        if (curves.length < 2) {
          this.diagnose(node.id, "warning", "panel.shell: at least two non-empty curves are required.");
          return { geometry: emptyGeometryPin() };
        }
        const built = loftSectionsMesh(curves, false);
        if ("error" in built) {
          this.diagnose(node.id, "warning", `panel.shell: ${built.error}`);
          return { geometry: emptyGeometryPin() };
        }
        const mesh = shellPreviewMeshLocal(built.mesh, positiveOr(this.num(node, "thickness"), 0.6));
        return { geometry: { kind: "Geometry", value: mesh } };
      }
      case "panel.quad_grid":
      case "panel.diagrid":
      case "panel.hex_grid": {
        const isQuad = node.kind === "panel.quad_grid";
        const isDiag = node.kind === "panel.diagrid";
        const { frames, glass } = panelGridMeshesLocal(
          this.curveList(node, "curves"),
          clampInt(this.int(node, "u_divs"), 1, 128),
          isQuad ? this.num(node, "frame_w") : isDiag ? this.num(node, "strut_w") : this.num(node, "frame_w"),
          isQuad ? this.num(node, "frame_d") : isDiag ? this.num(node, "strut_d") : this.num(node, "frame_d"),
          this.bool(node, "inset_glass"),
          isDiag ? "diagrid" : isQuad ? "quad" : "hex",
        );
        return {
          frames: { kind: "Geometry", value: frames },
          glass: { kind: "Geometry", value: glass },
        };
      }
      case "panel.diagrid_brep": {
        const source = this.geometry(node, "brep");
        const inset = Math.max(0, finiteOr(this.num(node, "inset_glass"), 0.04));
        if (source.positions.length === 0) {
          this.diagnose(
            node.id, "warning",
            "panel.diagrid_brep: brep must carry a B-Rep face or a NurbsSurface.",
          );
          return {
            frames: { kind: "Geometry", value: emptyMeshData("") },
            glass: { kind: "Geometry", value: emptyMeshData("") },
          };
        }
        const { frames, glass } = diagridBrepPreviewLocal(
          source,
          positiveOr(this.num(node, "strut_w"), 0.12),
          positiveOr(this.num(node, "strut_d"), 0.18),
          inset,
        );
        return {
          frames: { kind: "Geometry", value: frames },
          glass: { kind: "Geometry", value: glass },
        };
      }
      /* ---- R6-1e: arch.wall_openings / stair_flight / extrude_profile / level_stack ---- */
      case "arch.wall_openings": {
        const { openings, skipped } = parseWallOpeningsLocal(this.str(node, "openings_csv"));
        if (skipped > 0) {
          this.diagnose(
            node.id, "warning",
            `arch.wall_openings: skipped ${skipped} malformed opening tuple(s); expected 'x,z,w,h' separated by ';'.`,
          );
        }
        const mesh = wallOpeningsMeshLocal(
          this.num(node, "length"), this.num(node, "thickness"), this.num(node, "height"),
          openings, this.vec(node, "origin"),
        );
        return { geometry: { kind: "Geometry", value: mesh } };
      }
      case "arch.stair_flight": {
        const mesh = stairFlightMeshLocal(
          this.num(node, "width"), this.num(node, "rise"), this.num(node, "run"),
          clampInt(this.int(node, "steps"), 0, 512), this.vec(node, "origin"),
        );
        return { geometry: { kind: "Geometry", value: mesh } };
      }
      case "arch.extrude_profile": {
        const points = this.vec3List(node, "points");
        if (points.length < 3) {
          this.diagnose(
            node.id, "warning",
            "arch.extrude_profile: at least three profile points are required.",
          );
        }
        const mesh = extrudeProfilePointsMeshLocal(
          points, this.num(node, "height"), this.vec(node, "origin"),
        );
        return { geometry: { kind: "Geometry", value: mesh } };
      }
      case "arch.level_stack": {
        const source = this.geometry(node, "geometry");
        const levels = parseLevelsLocal(this.str(node, "levels_csv"));
        if (source.positions.length === 0) {
          this.diagnose(node.id, "warning", "arch.level_stack: geometry is empty.");
          const empty = emptyMeshData(source.name);
          empty.color = [...source.color] as [number, number, number];
          return {
            geometry: { kind: "Geometry", value: empty },
            list: { kind: "GeometryList", value: [] },
          };
        }
        const list = levels.map((z) => translateMesh(source, { x: 0, y: 0, z }));
        let geometry: TriMeshData;
        if (this.bool(node, "merge")) {
          geometry = mergeMeshes(list);
          geometry.name = source.name;
          geometry.color = [...source.color] as [number, number, number];
          copyPbrLocal(source, geometry);
        } else {
          geometry = emptyMeshData(source.name);
          geometry.color = [...source.color] as [number, number, number];
        }
        return {
          geometry: { kind: "Geometry", value: geometry },
          list: { kind: "GeometryList", value: list },
        };
      }
      /* ---- R6-1e: subd.* (TS Catmull-Clark cages) ---- */
      case "subd.box": {
        const cage = createSubDBoxCage(
          positiveOr(this.num(node, "width"), 2),
          positiveOr(this.num(node, "depth"), 2),
          positiveOr(this.num(node, "height"), 2),
          toPt(this.vec(node, "center")),
        );
        return {
          geometry: {
            kind: "Geometry",
            value: subdDisplayMeshLocal(cage, clampInt(this.int(node, "level"), 0, 4), this.bool(node, "smooth")),
          },
        };
      }
      case "subd.sphere": {
        const cage = createSubDSphereCage(
          positiveOr(this.num(node, "radius"), 1),
          toPt(this.vec(node, "center")),
        );
        return {
          geometry: {
            kind: "Geometry",
            value: subdDisplayMeshLocal(cage, clampInt(this.int(node, "level"), 0, 4), this.bool(node, "smooth")),
          },
        };
      }
      case "subd.cylinder": {
        const height = positiveOr(this.num(node, "height"), 2);
        const cage = createSubDCylinderCage(
          positiveOr(this.num(node, "radius"), 1),
          height,
          clampInt(this.int(node, "sides"), 3, 64),
          toPt(this.vec(node, "base")),
        );
        const mesh = subdDisplayMeshLocal(
          cage, clampInt(this.int(node, "level"), 0, 4), this.bool(node, "smooth"),
        );
        // TS cylinder cages are centered; Rust subd.cylinder rises from base.
        return { geometry: { kind: "Geometry", value: translateMesh(mesh, { x: 0, y: 0, z: height / 2 }) } };
      }
      case "subd.torus": {
        const cage = createSubDTorusCage(
          positiveOr(this.num(node, "major_radius"), 6),
          positiveOr(this.num(node, "minor_radius"), 1.8),
          clampInt(this.int(node, "u_segs"), 3, 64),
          clampInt(this.int(node, "v_segs"), 3, 64),
          toPt(this.vec(node, "center")),
        );
        return {
          geometry: {
            kind: "Geometry",
            value: subdDisplayMeshLocal(cage, clampInt(this.int(node, "level"), 0, 4), this.bool(node, "smooth")),
          },
        };
      }
      case "subd.extrude_box": {
        const cage = createSubDBoxCage(
          positiveOr(this.num(node, "width"), 2),
          positiveOr(this.num(node, "depth"), 2),
          positiveOr(this.num(node, "height"), 2),
          toPt(this.vec(node, "center")),
        );
        const faceIndex = this.int(node, "face_index");
        if (faceIndex < 0 || faceIndex >= cage.faces.length) {
          this.diagnose(
            node.id, "warning",
            `subd.extrude_box: face_index ${faceIndex} out of range for ${cage.faces.length} faces.`,
          );
          return { geometry: emptyGeometryPin() };
        }
        const reordered = cloneSubDCage(cage);
        const faces = [...reordered.faces];
        const [targetFace] = faces.splice(faceIndex, 1);
        faces.push(targetFace as number[]);
        reordered.faces = faces;
        const extruded = extrudeSubDFace(reordered, finiteOr(this.num(node, "distance"), 1.5));
        return {
          geometry: {
            kind: "Geometry",
            value: subdDisplayMeshLocal(extruded, clampInt(this.int(node, "level"), 0, 4), true),
          },
        };
      }
      case "subd.to_nurbs_box": {
        const cage = createSubDBoxCage(
          positiveOr(this.num(node, "width"), 2),
          positiveOr(this.num(node, "depth"), 2),
          positiveOr(this.num(node, "height"), 2),
          toPt(this.vec(node, "center")),
        );
        // Preview: smooth limit surface stands in for the NURBS patch join.
        return { geometry: { kind: "Geometry", value: subdDisplayMeshLocal(cage, 2, true) } };
      }
      /* ---- R6-1e: transform.color_pattern / orient ---- */
      case "transform.color_pattern": {
        const list = this.geometryList(node, "list").map((m) => cloneMesh(m));
        const palette = parseColorPaletteLocal(this.str(node, "palette_csv"));
        const stride = Math.max(1, this.int(node, "stride"));
        list.forEach((mesh, idx) => {
          mesh.color = [...(palette[Math.floor(idx / stride) % palette.length] as [number, number, number])];
        });
        return { list: { kind: "GeometryList", value: list } };
      }
      case "transform.orient": {
        const zero: Vec3 = { x: 0, y: 0, z: 0 };
        const tilted = rotateMeshAxisLocal(
          this.geometry(node, "geometry"), zero, { x: 1, y: 0, z: 0 },
          finiteOr(this.num(node, "tilt_deg"), 0),
        );
        const faced = rotateMeshAxisLocal(
          tilted, zero, { x: 0, y: 0, z: 1 },
          finiteOr(this.num(node, "facing_deg"), 0),
        );
        return { geometry: { kind: "Geometry", value: translateMesh(faced, this.vec(node, "origin")) } };
      }
      /* ---- Event / Flow / Output / FreeCAD as pure inputs: defaults ---- */
      default: {
        const outputs: Record<string, PinValue> = {};
        specFound.outputs.forEach((pin) => {
          outputs[pin.id] = pin.default_value
            ? cloneJson(pin.default_value)
            : defaultForPinType(pin.pin_type);
        });
        return outputs;
      }
    }
  }

  private followExec(fromNode: string, fromPin: string): void {
    const targets = this.outgoingExec.get(`${fromNode}\0${fromPin}`) ?? [];
    targets.forEach((target) => this.execNode(target));
  }

  private routedPreview<T extends TriMeshData | CurveData>(geometry:T, node:NodeInstance, portId:string, itemIndex:number) {
    const wire = this.incoming.get(`${node.id}\0${portId}`);
    // Do not trust arbitrary source metadata on saved geometry literals.
    const source = wire ? {nodeId:wire.from_node,portId:wire.from_pin,itemIndex,via:{nodeId:node.id,portId}}
      : {nodeId:node.id,portId,itemIndex};
    return withPreviewSource(geometry,source);
  }

  private executeViewport(node: NodeInstance, geometryPin = "geometry", applyPbrPins = false): void {
    const value = this.resolveInput(node, geometryPin);
    const name = this.str(node, "name");
    const layer = this.str(node, "layer");
    const r = this.int(node, "r");
    const g = this.int(node, "g");
    const b = this.int(node, "b");

    let incomingMeshes: TriMeshData[] = [];
    if (value.kind === "Geometry") incomingMeshes = [value.value];
    else if (value.kind === "GeometryList") incomingMeshes = value.value;
    if (incomingMeshes.length === 0) {
      this.diagnose(
        node.id, "warning",
        geometryPin === "geometry"
          ? "output.viewport received no geometry."
          : "output.nurbs_brep received no geometry.",
      );
      return;
    }
    const multiple = incomingMeshes.length > 1;
    incomingMeshes.forEach((source, index) => {
      const mesh = cloneMesh(source);
      // Wave-J: PBR fields authored upstream (material.pbr / glass curtain)
      // must survive the viewport clone untouched.
      copyPbrLocal(source, mesh);
      if (name.trim()) {
        mesh.name = multiple && index > 0 ? `${name} ${index}` : name;
      } else if (!mesh.name.trim()) {
        mesh.name = "Mesh";
      }
      if (layer.trim()) {
        mesh.layer = layer;
      } else if (!mesh.layer.trim()) {
        mesh.layer = "Default";
      }
      if (!(r === 0 && g === 0 && b === 0)) {
        const clampU8 = (v: number) => Math.min(255, Math.max(0, Math.round(v)));
        mesh.color = [clampU8(r), clampU8(g), clampU8(b)];
      }
      if (applyPbrPins) {
        // output.nurbs_brep PBR pins use -1 as "unset"; only overwrite set fields.
        const opacity = this.num(node, "opacity");
        const roughness = this.num(node, "roughness");
        const metalness = this.num(node, "metalness");
        if (opacity >= 0) mesh.opacity = clamp01Local(opacity, 1);
        if (roughness >= 0) mesh.roughness = clamp01Local(roughness, 0.55);
        if (metalness >= 0) mesh.metalness = clamp01Local(metalness, 0);
      }
      if (!mesh.id.trim()) mesh.id = `${node.id}-${index}`;
      this.meshes.push(this.routedPreview(mesh,node,geometryPin,index));
    });
  }

  private executeNurbsBrep(node: NodeInstance): void {
    const value = this.resolveInput(node, "brep");
    const name = this.str(node, "name");
    const layer = this.str(node, "layer");
    const r = this.int(node, "r");
    const g = this.int(node, "g");
    const b = this.int(node, "b");
    let incomingMeshes: TriMeshData[] = [];
    if (value.kind === "Geometry") incomingMeshes = [value.value];
    else if (value.kind === "GeometryList") incomingMeshes = value.value;
    if (incomingMeshes.length === 0) {
      this.diagnose(node.id, "warning", "output.nurbs_brep received no geometry.");
      return;
    }
    const multiple = incomingMeshes.length > 1;
    incomingMeshes.forEach((source, index) => {
      const mesh = cloneMesh(source);
      copyPbrLocal(source, mesh);
      if (name.trim()) {
        mesh.name = multiple && index > 0 ? `${name} ${index}` : name;
      } else if (!mesh.name.trim()) {
        mesh.name = "Mesh";
      }
      if (layer.trim()) {
        mesh.layer = layer;
      } else if (!mesh.layer.trim()) {
        mesh.layer = "Default";
      }
      if (!(r === 0 && g === 0 && b === 0)) {
        const clampU8 = (v: number) => Math.min(255, Math.max(0, Math.round(v)));
        mesh.color = [clampU8(r), clampU8(g), clampU8(b)];
      }
      const opacity = this.num(node, "opacity");
      const roughness = this.num(node, "roughness");
      const metalness = this.num(node, "metalness");
      if (opacity >= 0) mesh.opacity = clamp01Local(opacity, 1);
      if (roughness >= 0) mesh.roughness = clamp01Local(roughness, 0.55);
      if (metalness >= 0) mesh.metalness = clamp01Local(metalness, 0);
      if (!mesh.id.trim()) mesh.id = `${node.id}-${index}`;
      this.meshes.push(this.routedPreview(mesh,node,"brep",index));
    });
  }

  private execNode(nodeId: string): void {
    if (this.execSteps >= MAX_EXEC_STEPS) {
      if (!this.execLimitReported) {
        this.execLimitReported = true;
        this.diagnose(
          nodeId, "error",
          `Maximum exec steps (${MAX_EXEC_STEPS}) exceeded; possible infinite exec loop at node '${nodeId}'.`,
        );
      }
      return;
    }
    this.execSteps += 1;
    const node = this.nodes.get(nodeId);
    if (!node) {
      this.diagnose(nodeId, "error", `Exec wire references missing node '${nodeId}'.`);
      return;
    }
    const start = performance.now();
    const specFound = this.specs.get(node.kind);
    switch (node.kind) {
      case "event.on_build":
        this.followExec(node.id, "exec");
        break;
      case "flow.sequence":
        this.followExec(node.id, "then_0");
        this.followExec(node.id, "then_1");
        this.followExec(node.id, "then_2");
        break;
      case "flow.branch":
        this.followExec(node.id, this.bool(node, "condition") ? "true_exec" : "false_exec");
        break;
      case "output.viewport":
        this.executedOutputs.add(node.id);
        this.executeViewport(node);
        this.followExec(node.id, "exec");
        break;
      case "output.curve_preview": {
        this.executedOutputs.add(node.id);
        const value = this.resolveInput(node, "curve");
        if (value.kind === "Curve") {
          if (value.value.points.length === 0) {
            this.diagnose(node.id, "warning", "output.curve_preview received an empty curve.");
          } else {
            this.curves.push(this.routedPreview(cloneCurve(value.value),node,"curve",0));
          }
        } else if (value.kind === "CurveList") {
          value.value.forEach((curve,index) => {
            if (curve.points.length > 0) this.curves.push(this.routedPreview(cloneCurve(curve),node,"curve",index));
          });
        } else {
          this.diagnose(node.id, "warning", "output.curve_preview expected a Curve input.");
        }
        this.followExec(node.id, "exec");
        break;
      }
      case "output.export_step": {
        const path = this.str(node, "path");
        if (!path.trim()) {
          this.diagnose(node.id, "warning", "output.export_step received an empty path.");
        } else {
          this.stepExportPath = path;
        }
        this.followExec(node.id, "exec");
        break;
      }
      case "freecad.sync":
        this.diagnose(
          node.id, "warning",
          "Node 'freecad.sync' is retired and has been removed from the catalog; FreeCAD sync is no longer supported and will not run. Remove this node from legacy graphs.",
        );
        this.followExec(node.id, "exec");
        break;
      case "output.nurbs_brep":
        this.executedOutputs.add(node.id);
        this.executeNurbsBrep(node);
        this.followExec(node.id, "exec");
        break;
      default:
        if (!specFound) {
          this.diagnose(node.id, "error", `Unknown node kind '${node.kind}'.`);
        } else if (specFound.is_pure) {
          this.diagnose(
            node.id, "warning",
            `Pure node '${node.id}' (${node.kind}) was reached via an exec wire; pure nodes evaluate lazily on demand.`,
          );
          this.followExec(node.id, "exec");
        } else {
          this.followExec(node.id, "exec");
        }
        break;
    }
    this.recordTiming(nodeId, start);
  }
}

/** Fallback pure-TS graph evaluation used when no Tauri runtime is present. */
export function evaluateGraphLocal(graph: BlueprintGraph): EvaluationResult {
  return new BrowserEvaluator(graph).run();
}
