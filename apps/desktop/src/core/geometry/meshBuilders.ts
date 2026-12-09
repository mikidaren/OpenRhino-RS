/*
 * Solid & curve mesh builders (flat-shaded triangle soup, indexed) for the
 * browser-preview fallback. Extracted verbatim from
 * `apps/desktop/src/api/bridge.ts` (Sprint 6 modularization).
 */
import type { CurveData, TriMeshData, Vec3 } from "../../types/blueprint";
import {
  addPt,
  centroidPt,
  cloneMesh,
  copyPt,
  crossPt,
  dotPt,
  emptyMeshData,
  lengthPt,
  normalizePt,
  rotateZPt,
  rotateZVector,
  scalePt,
  subPt,
  toPt,
  toVec3,
} from "./math";
import type { Pt } from "./math";

/* ===================================================================== */
/* Mesh building primitives (flat-shaded triangle soup, indexed)          */
/* ===================================================================== */

export function addEdge(mesh: TriMeshData, a: Pt, b: Pt): void {
  mesh.edges.push(copyPt(a), copyPt(b));
}

export function addTri(mesh: TriMeshData, a: Pt, b: Pt, c: Pt): void {
  const normal = crossPt(subPt(b, a), subPt(c, a));
  if (lengthPt(normal) < 1e-12 || !normal.every(Number.isFinite)) return;
  const unit = normalizePt(normal, [0, 0, 1]);
  const base = mesh.positions.length;
  mesh.positions.push(copyPt(a), copyPt(b), copyPt(c));
  mesh.normals.push(copyPt(unit), copyPt(unit), copyPt(unit));
  mesh.indices.push(base, base + 1, base + 2);
}

/** Add a triangle flipped (if needed) so its normal points away from `reference`. */
export function addTriOriented(mesh: TriMeshData, a: Pt, b: Pt, c: Pt, reference: Pt): void {
  const normal = crossPt(subPt(b, a), subPt(c, a));
  const centroid = scalePt(addPt(addPt(a, b), c), 1 / 3);
  if (dotPt(normal, subPt(centroid, reference)) < 0) {
    addTri(mesh, a, c, b);
  } else {
    addTri(mesh, a, b, c);
  }
}

export function addQuad(mesh: TriMeshData, a: Pt, b: Pt, c: Pt, d: Pt): void {
  addTri(mesh, a, b, c);
  addTri(mesh, a, c, d);
}

export function addQuadOriented(
  mesh: TriMeshData, a: Pt, b: Pt, c: Pt, d: Pt, reference: Pt,
): void {
  addTriOriented(mesh, a, b, c, reference);
  addTriOriented(mesh, a, c, d, reference);
}

export function mergeMeshes(meshes: TriMeshData[], name?: string): TriMeshData {
  const result = emptyMeshData(name ?? "");
  for (const mesh of meshes) {
    const offset = result.positions.length;
    result.positions.push(...mesh.positions.map(copyPt));
    result.normals.push(...mesh.normals.map(copyPt));
    result.indices.push(...mesh.indices.map((i) => i + offset));
    result.edges.push(...mesh.edges.map(copyPt));
    if (!result.name && mesh.name) result.name = mesh.name;
    if (result.layer === "Default" && mesh.layer !== "Default") result.layer = mesh.layer;
  }
  if (name !== undefined) result.name = name;
  return result;
}

/* ---------- solid generators ---------- */

export function makeBox(width: number, depth: number, height: number, center: Vec3): TriMeshData {
  const mesh = emptyMeshData("");
  const x0 = center.x - width / 2;
  const x1 = center.x + width / 2;
  const y0 = center.y - depth / 2;
  const y1 = center.y + depth / 2;
  const z0 = center.z - height / 2;
  const z1 = center.z + height / 2;
  const c: Pt[] = [
    [x0, y0, z0], [x1, y0, z0], [x1, y1, z0], [x0, y1, z0],
    [x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1],
  ];
  // Bottom (-Z), top (+Z)
  addTri(mesh, c[0], c[2], c[1]);
  addTri(mesh, c[0], c[3], c[2]);
  addTri(mesh, c[4], c[5], c[6]);
  addTri(mesh, c[4], c[6], c[7]);
  // Front (-Y), back (+Y)
  addTri(mesh, c[0], c[1], c[5]);
  addTri(mesh, c[0], c[5], c[4]);
  addTri(mesh, c[2], c[3], c[7]);
  addTri(mesh, c[2], c[7], c[6]);
  // Left (-X), right (+X)
  addTri(mesh, c[3], c[0], c[4]);
  addTri(mesh, c[3], c[4], c[7]);
  addTri(mesh, c[1], c[2], c[6]);
  addTri(mesh, c[1], c[6], c[5]);
  const edgePairs: [number, number][] = [
    [0, 1], [1, 2], [2, 3], [3, 0],
    [4, 5], [5, 6], [6, 7], [7, 4],
    [0, 4], [1, 5], [2, 6], [3, 7],
  ];
  edgePairs.forEach(([a, b]) => addEdge(mesh, c[a], c[b]));
  return mesh;
}

function ringPointXZ(center: Vec3, radius: number, angleRad: number, z: number): Pt {
  return [center.x + radius * Math.cos(angleRad), center.y + radius * Math.sin(angleRad), z];
}

export function makeCylinder(
  radius: number, height: number, segments: number, base: Vec3,
): TriMeshData {
  const mesh = emptyMeshData("");
  const seg = Math.max(3, segments);
  const bottom: Pt[] = [];
  const top: Pt[] = [];
  for (let i = 0; i < seg; i += 1) {
    const angle = (i / seg) * Math.PI * 2;
    bottom.push(ringPointXZ(base, radius, angle, base.z));
    top.push(ringPointXZ(base, radius, angle, base.z + height));
  }
  const bottomCenter: Pt = [base.x, base.y, base.z];
  const topCenter: Pt = [base.x, base.y, base.z + height];
  for (let i = 0; i < seg; i += 1) {
    const next = (i + 1) % seg;
    addQuad(mesh, bottom[i], bottom[next], top[next], top[i]);
    addTri(mesh, topCenter, top[i], top[next]);
    addTri(mesh, bottomCenter, bottom[next], bottom[i]);
    addEdge(mesh, bottom[i], bottom[next]);
    addEdge(mesh, top[i], top[next]);
    addEdge(mesh, bottom[i], top[i]);
  }
  return mesh;
}

export function makeSphere(radius: number, uSegments: number, vSegments: number, center: Vec3): TriMeshData {
  const mesh = emptyMeshData("");
  const centerPt = toPt(center);
  const pointAt = (iy: number, iu: number): Pt => {
    const phi = (iy / vSegments) * Math.PI;
    const theta = (iu / uSegments) * Math.PI * 2;
    return [
      center.x + radius * Math.sin(phi) * Math.cos(theta),
      center.y + radius * Math.sin(phi) * Math.sin(theta),
      center.z + radius * Math.cos(phi),
    ];
  };
  const topPole = pointAt(0, 0);
  const bottomPole = pointAt(vSegments, 0);
  const rings: Pt[][] = [];
  for (let iy = 1; iy < vSegments; iy += 1) {
    const ring: Pt[] = [];
    for (let iu = 0; iu < uSegments; iu += 1) ring.push(pointAt(iy, iu));
    rings.push(ring);
  }
  if (rings.length > 0) {
    const first = rings[0];
    const last = rings[rings.length - 1];
    for (let iu = 0; iu < uSegments; iu += 1) {
      const next = (iu + 1) % uSegments;
      addTriOriented(mesh, topPole, first[iu], first[next], centerPt);
      addTriOriented(mesh, bottomPole, last[next], last[iu], centerPt);
      addEdge(mesh, topPole, first[iu]);
      addEdge(mesh, last[iu], bottomPole);
    }
    rings.forEach((ring) => {
      for (let iu = 0; iu < uSegments; iu += 1) {
        addEdge(mesh, ring[iu], ring[(iu + 1) % uSegments]);
      }
    });
    for (let r = 0; r + 1 < rings.length; r += 1) {
      for (let iu = 0; iu < uSegments; iu += 1) {
        const next = (iu + 1) % uSegments;
        addQuadOriented(
          mesh,
          rings[r][iu], rings[r][next], rings[r + 1][next], rings[r + 1][iu],
          centerPt,
        );
        addEdge(mesh, rings[r][iu], rings[r + 1][iu]);
      }
    }
  }
  return mesh;
}

export function makeCone(radius: number, height: number, segments: number, base: Vec3): TriMeshData {
  const mesh = emptyMeshData("");
  const seg = Math.max(3, segments);
  const basePts: Pt[] = [];
  for (let i = 0; i < seg; i += 1) {
    const angle = (i / seg) * Math.PI * 2;
    basePts.push(ringPointXZ(base, radius, angle, base.z));
  }
  const apex: Pt = [base.x, base.y, base.z + height];
  const baseCenter: Pt = [base.x, base.y, base.z];
  const ref: Pt = [base.x, base.y, base.z + height / 2];
  for (let i = 0; i < seg; i += 1) {
    const next = (i + 1) % seg;
    addTriOriented(mesh, basePts[i], basePts[next], apex, ref);
    addTriOriented(mesh, baseCenter, basePts[next], basePts[i], ref);
    addEdge(mesh, basePts[i], basePts[next]);
    addEdge(mesh, basePts[i], apex);
  }
  return mesh;
}

export function makeTorus(
  majorRadius: number, minorRadius: number, uSegments: number, vSegments: number, center: Vec3,
): TriMeshData {
  const mesh = emptyMeshData("");
  const u = Math.max(3, uSegments);
  const v = Math.max(3, vSegments);
  const pointAt = (iu: number, ivv: number): Pt => {
    const uu = (iu / u) * Math.PI * 2;
    const vv = (ivv / v) * Math.PI * 2;
    const ringR = majorRadius + minorRadius * Math.cos(vv);
    return [
      center.x + ringR * Math.cos(uu),
      center.y + ringR * Math.sin(uu),
      center.z + minorRadius * Math.sin(vv),
    ];
  };
  const tubeCenterAt = (iu: number): Pt => {
    const uu = (iu / u) * Math.PI * 2;
    return [center.x + majorRadius * Math.cos(uu), center.y + majorRadius * Math.sin(uu), center.z];
  };
  for (let i = 0; i < u; i += 1) {
    const nextU = i + 1;
    for (let j = 0; j < v; j += 1) {
      const nextV = j + 1;
      addQuadOriented(
        mesh,
        pointAt(i, j), pointAt(nextU, j), pointAt(nextU, nextV), pointAt(i, nextV),
        tubeCenterAt(i),
      );
    }
    for (let j = 0; j < v; j += 1) {
      addEdge(mesh, pointAt(i, j), pointAt(i, j + 1));
    }
    addEdge(mesh, pointAt(i, 0), pointAt(nextU, 0));
    addEdge(mesh, pointAt(i, Math.floor(v / 2)), pointAt(nextU, Math.floor(v / 2)));
  }
  return mesh;
}

export function makePlaneSurface(width: number, depth: number, center: Vec3): TriMeshData {
  const mesh = emptyMeshData("");
  const hw = width / 2;
  const hd = depth / 2;
  const c: Pt[] = [
    [center.x - hw, center.y - hd, center.z],
    [center.x + hw, center.y - hd, center.z],
    [center.x + hw, center.y + hd, center.z],
    [center.x - hw, center.y + hd, center.z],
  ];
  addQuad(mesh, c[0], c[1], c[2], c[3]);
  for (let i = 0; i < 4; i += 1) addEdge(mesh, c[i], c[(i + 1) % 4]);
  return mesh;
}

export function extrudeCurveMesh(curve: CurveData, direction: Vec3, cap: boolean): TriMeshData {
  const mesh = emptyMeshData("");
  const pts = curve.points.map(toPt);
  if (pts.length < 2) return mesh;
  const dir = toPt(direction);
  const top = pts.map((p) => addPt(p, dir));
  const segmentCount = curve.closed ? pts.length : pts.length - 1;
  for (let i = 0; i < segmentCount; i += 1) {
    const next = curve.closed ? (i + 1) % pts.length : i + 1;
    addQuad(mesh, pts[i], pts[next], top[next], top[i]);
    addEdge(mesh, pts[i], pts[next]);
    addEdge(mesh, top[i], top[next]);
    addEdge(mesh, pts[i], top[i]);
  }
  if (cap && curve.closed && pts.length >= 3) {
    const bottomCenter = centroidPt(pts);
    const topCenter = addPt(bottomCenter, dir);
    const materialCenter = addPt(bottomCenter, scalePt(dir, 0.5));
    for (let i = 0; i < pts.length; i += 1) {
      const next = (i + 1) % pts.length;
      addTriOriented(mesh, bottomCenter, pts[i], pts[next], materialCenter);
      addTriOriented(mesh, topCenter, top[i], top[next], materialCenter);
    }
  }
  return mesh;
}

export function revolveCurveMesh(curve: CurveData, angleDeg: number, segments: number): TriMeshData {
  const mesh = emptyMeshData("");
  const profile = curve.points.map(toPt);
  if (profile.length < 2) return mesh;
  const seg = Math.max(3, segments);
  const fullTurn = angleDeg >= 360 - 1e-9;
  const ringCount = fullTurn ? seg : seg + 1;
  const rings: Pt[][] = [];
  for (let i = 0; i < ringCount; i += 1) {
    const angle = ((fullTurn ? i / seg : i / seg) * angleDeg * Math.PI) / 180;
    rings.push(profile.map((p) => rotateZPt(p, [0, 0, p[2]], angle)));
  }
  for (let i = 0; i < rings.length; i += 1) {
    const nextIndex = fullTurn ? (i + 1) % seg : i + 1;
    if (!fullTurn && nextIndex >= rings.length) break;
    for (let j = 0; j + 1 < profile.length; j += 1) {
      const ref: Pt = [0, 0, (profile[j][2] + profile[j + 1][2]) / 2];
      addQuadOriented(
        mesh,
        rings[i][j], rings[nextIndex][j], rings[nextIndex][j + 1], rings[i][j + 1],
        ref,
      );
      addEdge(mesh, rings[i][j], rings[i][j + 1]);
    }
    for (let j = 0; j + 1 < profile.length; j += 1) {
      addEdge(mesh, rings[i][j], rings[nextIndex][j]);
    }
  }
  return mesh;
}

export function pipeCurveMesh(curve: CurveData, radius: number, radialSegments: number): TriMeshData {
  const mesh = emptyMeshData("");
  const pts = curve.points.map(toPt);
  if (pts.length < 2) return mesh;
  const seg = Math.max(3, radialSegments);
  const tangentAt = (i: number): Pt => {
    const prev = pts[Math.max(0, i - 1)];
    const next = pts[Math.min(pts.length - 1, i + 1)];
    return normalizePt(subPt(next, prev), [1, 0, 0]);
  };
  const rings: Pt[][] = pts.map((point, i) => {
    const tangent = tangentAt(i);
    const up: Pt = Math.abs(tangent[1]) < 0.9 ? [0, 1, 0] : [1, 0, 0];
    const e1 = normalizePt(crossPt(tangent, up), [1, 0, 0]);
    const e2 = normalizePt(crossPt(tangent, e1), [0, 1, 0]);
    const ring: Pt[] = [];
    for (let k = 0; k < seg; k += 1) {
      const angle = (k / seg) * Math.PI * 2;
      const offset = addPt(scalePt(e1, Math.cos(angle) * radius), scalePt(e2, Math.sin(angle) * radius));
      ring.push(addPt(point, offset));
    }
    return ring;
  });
  for (let i = 0; i + 1 < rings.length; i += 1) {
    const ref = scalePt(addPt(pts[i], pts[i + 1]), 0.5);
    for (let k = 0; k < seg; k += 1) {
      const next = (k + 1) % seg;
      addQuadOriented(mesh, rings[i][k], rings[i][next], rings[i + 1][next], rings[i + 1][k], ref);
    }
    for (let k = 0; k < seg; k += 1) {
      addEdge(mesh, rings[i][k], rings[i + 1][k]);
    }
  }
  const firstCenter = pts[0];
  const lastCenter = pts[pts.length - 1];
  const curveCenter = centroidPt(pts);
  for (let k = 0; k < seg; k += 1) {
    const next = (k + 1) % seg;
    addTriOriented(mesh, firstCenter, rings[0][next], rings[0][k], curveCenter);
    const last = rings.length - 1;
    addTriOriented(mesh, lastCenter, rings[last][k], rings[last][next], curveCenter);
    addEdge(mesh, rings[0][k], rings[0][next]);
    addEdge(mesh, rings[last][k], rings[last][next]);
  }
  return mesh;
}

export function loftTower(
  radius: number, sides: number, height: number, floors: number, twistDeg: number, taper: number,
): { mesh: TriMeshData; curves: CurveData[] } {
  const mesh = emptyMeshData("");
  const curves: CurveData[] = [];
  const levels: Pt[][] = [];
  for (let level = 0; level <= floors; level += 1) {
    const t = floors === 0 ? 0 : level / floors;
    const levelRadius = Math.max(0.001, radius * (1 + (taper - 1) * t));
    const angleOffset = (twistDeg * t * Math.PI) / 180;
    const ring: Pt[] = [];
    const points: Vec3[] = [];
    for (let s = 0; s < sides; s += 1) {
      const angle = angleOffset + (s / sides) * Math.PI * 2;
      const point: Pt = [
        levelRadius * Math.cos(angle),
        levelRadius * Math.sin(angle),
        height * t,
      ];
      ring.push(point);
      points.push(toVec3(point));
    }
    levels.push(ring);
    curves.push({ points, closed: true, kind: "Polygon" });
  }
  const materialCenter: Pt = [0, 0, height / 2];
  for (let level = 0; level + 1 < levels.length; level += 1) {
    const zRef = (levels[level][0][2] + levels[level + 1][0][2]) / 2;
    for (let s = 0; s < sides; s += 1) {
      const next = (s + 1) % sides;
      addQuadOriented(
        mesh,
        levels[level][s], levels[level][next], levels[level + 1][next], levels[level + 1][s],
        [0, 0, zRef],
      );
      addEdge(mesh, levels[level][s], levels[level][next]);
      addEdge(mesh, levels[level][s], levels[level + 1][s]);
    }
  }
  if (levels.length > 0) {
    const bottomCenter: Pt = [0, 0, 0];
    const topCenter: Pt = [0, 0, height];
    const lastLevel = levels[levels.length - 1];
    for (let s = 0; s < sides; s += 1) {
      const next = (s + 1) % sides;
      addTriOriented(mesh, bottomCenter, levels[0][s], levels[0][next], materialCenter);
      addTriOriented(mesh, topCenter, lastLevel[s], lastLevel[next], materialCenter);
      addEdge(mesh, lastLevel[s], lastLevel[next]);
    }
  }
  return { mesh, curves };
}

/* ---------- curve generators ---------- */

export function circlePoints(center: Vec3, radius: number, segments: number): Vec3[] {
  const points: Vec3[] = [];
  for (let i = 0; i < segments; i += 1) {
    const angle = (i / segments) * Math.PI * 2;
    points.push({
      x: center.x + radius * Math.cos(angle),
      y: center.y + radius * Math.sin(angle),
      z: center.z,
    });
  }
  return points;
}

export function nurbsWaveCurve(span: number, height: number, amplitude: number, samples: number): CurveData {
  const controls: Pt[] = [];
  for (let step = 0; step <= 8; step += 1) {
    const t = step / 8;
    const x = -span / 2 + span * t;
    const arch = height * Math.sin(Math.PI * t);
    const wave = amplitude * Math.sin(2 * Math.PI * t) * Math.sin(Math.PI * t);
    controls.push([x, 0, arch + wave]);
  }
  const padded: Pt[] = [
    subPt(scalePt(controls[0], 2), controls[1]),
    ...controls,
    subPt(scalePt(controls[controls.length - 1], 2), controls[controls.length - 2]),
  ];
  const count = Math.max(2, samples);
  const points: Vec3[] = [];
  for (let s = 0; s < count; s += 1) {
    const u = s / (count - 1);
    const scaled = u * (controls.length - 1);
    const segIndex = Math.min(controls.length - 2, Math.floor(scaled));
    const t = scaled - segIndex;
    const p0 = padded[segIndex];
    const p1 = padded[segIndex + 1];
    const p2 = padded[segIndex + 2];
    const p3 = padded[segIndex + 3];
    const t2 = t * t;
    const t3 = t2 * t;
    const point: Pt = [0, 1, 2].map((axis) => {
      const a = p0[axis];
      const b = p1[axis];
      const c = p2[axis];
      const d = p3[axis];
      return 0.5 * (2 * b + (-a + c) * t + (2 * a - 5 * b + 4 * c - d) * t2 + (-a + 3 * b - 3 * c + d) * t3);
    }) as Pt;
    points.push(toVec3(point));
  }
  return { points, closed: false, kind: "Nurbs" };
}

/* ---------- transforms (return fresh meshes) ---------- */

export function translateMesh(mesh: TriMeshData, offset: Vec3): TriMeshData {
  const result = cloneMesh(mesh);
  const o = toPt(offset);
  result.positions = result.positions.map((p) => addPt(p, o));
  result.edges = result.edges.map((p) => addPt(p, o));
  return result;
}

export function rotateZMesh(mesh: TriMeshData, angleDeg: number, center: Vec3): TriMeshData {
  const result = cloneMesh(mesh);
  const angle = (angleDeg * Math.PI) / 180;
  const c = toPt(center);
  result.positions = result.positions.map((p) => rotateZPt(p, c, angle));
  result.normals = result.normals.map((p) => rotateZVector(p, angle));
  result.edges = result.edges.map((p) => rotateZPt(p, c, angle));
  return result;
}

export function scaleMesh(mesh: TriMeshData, factor: Vec3, center: Vec3): TriMeshData {
  const result = cloneMesh(mesh);
  const c = toPt(center);
  const f = toPt(factor);
  result.positions = result.positions.map((p) => [
    c[0] + (p[0] - c[0]) * f[0],
    c[1] + (p[1] - c[1]) * f[1],
    c[2] + (p[2] - c[2]) * f[2],
  ]);
  result.normals = result.normals.map((n) =>
    normalizePt(
      [
        f[0] !== 0 ? n[0] / f[0] : 0,
        f[1] !== 0 ? n[1] / f[1] : 0,
        f[2] !== 0 ? n[2] / f[2] : 0,
      ],
      [0, 0, 1],
    ),
  );
  result.edges = result.edges.map((p) => [
    c[0] + (p[0] - c[0]) * f[0],
    c[1] + (p[1] - c[1]) * f[1],
    c[2] + (p[2] - c[2]) * f[2],
  ]);
  return result;
}

export function twistMesh(mesh: TriMeshData, totalAngleDeg: number): TriMeshData {
  const result = cloneMesh(mesh);
  if (result.positions.length === 0) return result;
  let zMin = Infinity;
  let zMax = -Infinity;
  result.positions.forEach((p) => {
    zMin = Math.min(zMin, p[2]);
    zMax = Math.max(zMax, p[2]);
  });
  const range = zMax - zMin;
  if (range < 1e-12 || !Number.isFinite(range)) return result;
  const angles = result.positions.map(
    (p) => ((p[2] - zMin) / range) * totalAngleDeg * (Math.PI / 180),
  );
  result.positions = result.positions.map((p, i) => rotateZPt(p, [0, 0, p[2]], angles[i]));
  result.normals = result.normals.map((n, i) => rotateZVector(n, angles[i] ?? 0));
  result.edges = result.edges.map((p) => {
    const t = (p[2] - zMin) / range;
    return rotateZPt(p, [0, 0, p[2]], t * totalAngleDeg * (Math.PI / 180));
  });
  return result;
}

export function linearArrayMesh(mesh: TriMeshData, count: number, step: Vec3): TriMeshData {
  const copies: TriMeshData[] = [];
  for (let i = 0; i < count; i += 1) {
    copies.push(
      translateMesh(mesh, { x: step.x * i, y: step.y * i, z: step.z * i }),
    );
  }
  return mergeMeshes(copies, mesh.name || undefined);
}

export function polarArrayMesh(
  mesh: TriMeshData, count: number, center: Vec3, totalAngleDeg: number,
): TriMeshData {
  if (count <= 1) return cloneMesh(mesh);
  const fullTurn = Math.abs(totalAngleDeg - 360) < 1e-9;
  const divisor = fullTurn ? count : Math.max(1, count - 1);
  const copies: TriMeshData[] = [];
  for (let i = 0; i < count; i += 1) {
    copies.push(rotateZMesh(mesh, (totalAngleDeg / divisor) * i, center));
  }
  return mergeMeshes(copies, mesh.name || undefined);
}
