import * as THREE from "three";
import type { SubObjectSelection, TriMeshData } from "../types/blueprint";
import { parseColorSafe } from "./constants";

/* Local fallback coplanar extractor (used only if the arch engine returns null),
   mirroring openrhino-geom::subobject: spatial-epsilon connectivity, 5deg, plane 1e-3. */
export function extractCoplanarFaceRegionFallback(
  mesh: TriMeshData,
  seedTriangleIndex: number,
  angleTolDeg = 5.0,
): SubObjectSelection | null {
  const indices = mesh.indices ?? [];
  const triCount = Math.floor(indices.length / 3);
  if (seedTriangleIndex < 0 || seedTriangleIndex >= triCount || !mesh.positions) return null;
  const triVerts = (t: number): [number, number, number][] => {
    const a = mesh.positions[indices[t * 3]];
    const b = mesh.positions[indices[t * 3 + 1]];
    const c = mesh.positions[indices[t * 3 + 2]];
    return a && b && c ? [a, b, c] : [];
  };
  const triNormal = (t: number): THREE.Vector3 | null => {
    const v = triVerts(t);
    if (v.length < 3) return null;
    const a = new THREE.Vector3(...v[0]);
    const b = new THREE.Vector3(...v[1]);
    const c = new THREE.Vector3(...v[2]);
    const n = new THREE.Vector3().subVectors(b, a).cross(new THREE.Vector3().subVectors(c, a));
    return n.lengthSq() > 1e-14 ? n.normalize() : null;
  };
  const seedN = triNormal(seedTriangleIndex);
  const seedV = triVerts(seedTriangleIndex);
  if (!seedN || seedV.length < 3) return null;
  const seedP = new THREE.Vector3(...seedV[0]);
  const cosTol = Math.cos(THREE.MathUtils.degToRad(angleTolDeg));
  const keyOf = (p: [number, number, number]) =>
    `${Math.round(p[0] / 1e-4)},${Math.round(p[1] / 1e-4)},${Math.round(p[2] / 1e-4)}`;
  const byVertex = new Map<string, number[]>();
  for (let t = 0; t < triCount; t++) {
    for (const p of triVerts(t)) {
      const k = keyOf(p);
      const arr = byVertex.get(k) ?? [];
      if (!arr.includes(t)) arr.push(t);
      byVertex.set(k, arr);
    }
  }
  const visited = new Set<number>([seedTriangleIndex]);
  const queue = [seedTriangleIndex];
  while (queue.length) {
    const t = queue.pop() as number;
    for (const p of triVerts(t)) {
      for (const nb of byVertex.get(keyOf(p)) ?? []) {
        if (visited.has(nb)) continue;
        const n = triNormal(nb);
        if (!n || n.dot(seedN) < cosTol) continue;
        const v0 = triVerts(nb)[0];
        if (!v0) continue;
        if (Math.abs(new THREE.Vector3(...v0).sub(seedP).dot(seedN)) >= 1e-3) continue;
        visited.add(nb);
        queue.push(nb);
      }
    }
  }
  const triangleIndices = [...visited].sort((a, b) => a - b);
  const vertexSet = new Set<number>();
  const centroid = new THREE.Vector3();
  let area = 0;
  for (const t of triangleIndices) {
    const v = triVerts(t);
    if (v.length < 3) continue;
    vertexSet.add(indices[t * 3]);
    vertexSet.add(indices[t * 3 + 1]);
    vertexSet.add(indices[t * 3 + 2]);
    const a = new THREE.Vector3(...v[0]);
    const b = new THREE.Vector3(...v[1]);
    const c = new THREE.Vector3(...v[2]);
    centroid.add(a).add(b).add(c);
    area += new THREE.Vector3().subVectors(b, a).cross(new THREE.Vector3().subVectors(c, a)).length() / 2;
  }
  if (triangleIndices.length === 0) return null;
  centroid.multiplyScalar(1 / (triangleIndices.length * 3));
  return {
    meshId: mesh.id,
    kind: "face",
    triangleIndices,
    vertexIndices: [...vertexSet],
    normal: [seedN.x, seedN.y, seedN.z],
    centroid: [centroid.x, centroid.y, centroid.z],
    area,
  };
}

export function subObjectVertex(mesh: TriMeshData, vertexIndex: number): [number, number, number] | null {
  const p = mesh.positions?.[vertexIndex];
  return p ? [p[0], p[1], p[2]] : null;
}

/* Boundary edges (used by exactly 1 selected triangle) as segment points. */
export function subObjectBoundaryPoints(
  mesh: TriMeshData,
  sub: SubObjectSelection,
  offset: THREE.Vector3,
): number[] {
  const counts = new Map<string, { a: number; b: number; n: number }>();
  const indices = mesh.indices ?? [];
  for (const t of sub.triangleIndices) {
    const vi = [indices[t * 3], indices[t * 3 + 1], indices[t * 3 + 2]];
    if (vi.some((v) => v === undefined)) continue;
    const pairs: Array<[number, number]> = [
      [vi[0], vi[1]],
      [vi[1], vi[2]],
      [vi[2], vi[0]],
    ];
    for (const [a, b] of pairs) {
      const key = a < b ? `${a}_${b}` : `${b}_${a}`;
      const rec = counts.get(key) ?? { a, b, n: 0 };
      rec.n++;
      counts.set(key, rec);
    }
  }
  const out: number[] = [];
  for (const rec of counts.values()) {
    if (rec.n !== 1) continue;
    const pa = subObjectVertex(mesh, rec.a);
    const pb = subObjectVertex(mesh, rec.b);
    if (!pa || !pb) continue;
    out.push(pa[0] + offset.x, pa[1] + offset.y, pa[2] + offset.z, pb[0] + offset.x, pb[1] + offset.y, pb[2] + offset.z);
  }
  return out;
}

/* Live PushPull prism: offset top face + side quads along normal*distance. */
export function buildPushPullPrismGeometry(
  mesh: TriMeshData,
  sub: SubObjectSelection,
  distance: number,
): THREE.BufferGeometry {
  const n = new THREE.Vector3(...sub.normal);
  if (n.lengthSq() < 1e-14) n.set(0, 0, 1);
  n.normalize();
  const d = n.multiplyScalar(distance);
  const indices = mesh.indices ?? [];
  const pos: number[] = [];
  const push = (vi: number, off: THREE.Vector3) => {
    const p = subObjectVertex(mesh, vi);
    if (!p) return false;
    pos.push(p[0] + off.x, p[1] + off.y, p[2] + off.z);
    return true;
  };
  const zero = new THREE.Vector3();
  for (const t of sub.triangleIndices) {
    const vi = [indices[t * 3], indices[t * 3 + 1], indices[t * 3 + 2]];
    if (vi.some((v) => v === undefined)) continue;
    /* offset top cap */
    push(vi[0], d); push(vi[1], d); push(vi[2], d);
    /* side quads a,b,b+d, a+d */
    const pairs: Array<[number, number]> = [[vi[0], vi[1]], [vi[1], vi[2]], [vi[2], vi[0]]];
    for (const [a, b] of pairs) {
      const before = pos.length;
      push(a, zero); push(b, zero); push(b, d);
      push(a, zero); push(b, d); push(a, d);
      if (pos.length !== before + 18) pos.length = before;
    }
  }
  const geo = new THREE.BufferGeometry();
  geo.setAttribute("position", new THREE.BufferAttribute(new Float32Array(pos), 3));
  geo.computeVertexNormals();
  return geo;
}

export function buildSubObjectHighlight(
  group: THREE.Group,
  mesh: TriMeshData,
  sub: SubObjectSelection,
  fillColorValue: string | undefined,
): void {
  const normal = new THREE.Vector3(...sub.normal);
  if (normal.lengthSq() < 1e-14) normal.set(0, 0, 1);
  normal.normalize();
  const offset = normal.clone().multiplyScalar(0.015);
  const indices = mesh.indices ?? [];
  const posArr: number[] = [];
  for (const t of sub.triangleIndices) {
    const vi = [indices[t * 3], indices[t * 3 + 1], indices[t * 3 + 2]];
    for (const vIdx of vi) {
      const p = subObjectVertex(mesh, vIdx);
      if (!p) continue;
      posArr.push(p[0] + offset.x, p[1] + offset.y, p[2] + offset.z);
    }
  }
  if (posArr.length < 9) return;
  const fillColor = parseColorSafe(fillColorValue, 0xffae00);
  const fillGeo = new THREE.BufferGeometry();
  fillGeo.setAttribute("position", new THREE.BufferAttribute(new Float32Array(posArr), 3));
  fillGeo.computeVertexNormals();
  const fillMat = new THREE.MeshBasicMaterial({
    color: fillColor,
    transparent: true,
    opacity: 0.45,
    depthTest: false,
    side: THREE.DoubleSide,
  });
  const fill = new THREE.Mesh(fillGeo, fillMat);
  fill.name = "SubObjectHighlightFill";
  fill.renderOrder = 12;
  group.add(fill);
  const boundary = subObjectBoundaryPoints(mesh, sub, offset);
  if (boundary.length >= 6) {
    const bGeo = new THREE.BufferGeometry();
    bGeo.setAttribute("position", new THREE.BufferAttribute(new Float32Array(boundary), 3));
    const bMat = new THREE.LineBasicMaterial({ color: 0xffe14d, transparent: true, opacity: 0.98, depthTest: false });
    const lines = new THREE.LineSegments(bGeo, bMat);
    lines.name = "SubObjectHighlightBoundary";
    lines.renderOrder = 13;
    group.add(lines);
  }
  const arrowLen = THREE.MathUtils.clamp(Math.sqrt(Math.max(sub.area || 1, 0.0001)), 1.2, 6);
  const centroid = new THREE.Vector3(...sub.centroid).addScaledVector(normal, 0.03);
  const arrow = new THREE.ArrowHelper(normal, centroid, arrowLen, 0xffd84d, Math.min(0.6, arrowLen * 0.3), 0.3);
  arrow.name = "SubObjectNormalArrow";
  arrow.renderOrder = 14;
  group.add(arrow);
}

/* Live PushPull preview: prism mesh + offset top edges (PRD Sprint 5). */
export function buildPushPullPreviewGroup(
  mesh: TriMeshData,
  sub: SubObjectSelection,
  distance: number,
  subColor: THREE.Color,
  normal: THREE.Vector3,
): THREE.Group {
  const group = new THREE.Group();
  const prismGeo = buildPushPullPrismGeometry(mesh, sub, distance);
  const prismMat = new THREE.MeshBasicMaterial({
    color: subColor,
    transparent: true,
    opacity: 0.32,
    depthTest: false,
    side: THREE.DoubleSide,
  });
  const prism = new THREE.Mesh(prismGeo, prismMat);
  prism.name = "PushPullPreviewPrism";
  prism.renderOrder = 13;
  group.add(prism);
  const edgePts = subObjectBoundaryPoints(mesh, sub, normal.clone().multiplyScalar(distance));
  if (edgePts.length >= 6) {
    const eGeo = new THREE.BufferGeometry();
    eGeo.setAttribute("position", new THREE.BufferAttribute(new Float32Array(edgePts), 3));
    const eMat = new THREE.LineBasicMaterial({ color: 0xffd84d, transparent: true, opacity: 0.95, depthTest: false });
    const edges = new THREE.LineSegments(eGeo, eMat);
    edges.name = "PushPullPreviewTopEdges";
    edges.renderOrder = 14;
    group.add(edges);
  }
  return group;
}
