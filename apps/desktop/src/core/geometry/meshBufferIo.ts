// Triangle-buffer I/O helpers; no geometry authoring or topology ownership.
import type { TriMeshData } from "../../types/blueprint";
import { copyPt, crossPt, lengthPt, normalizePt, subPt } from "./math";
import type { Pt } from "./math";

export function meshTriangles(mesh: TriMeshData): [number, number, number][] {
  const triangles: [number, number, number][] = [];
  if (mesh.indices.length >= 3) {
    for (let i = 0; i + 2 < mesh.indices.length; i += 3) {
      triangles.push([mesh.indices[i], mesh.indices[i + 1], mesh.indices[i + 2]]);
    }
  } else {
    for (let i = 0; i + 2 < mesh.positions.length; i += 3) {
      triangles.push([i, i + 1, i + 2]);
    }
  }
  return triangles;
}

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

