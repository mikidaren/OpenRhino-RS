// Placement of stored/rendered mesh buffers; does not author modeling geometry.
import type { TriMeshData } from "../../types/blueprint";
import { addPt, cloneMesh, copyPt, crossPt, dotPt, normalizePt, scalePt, subPt, type Pt } from "./math";
import { meshTriangles } from "./meshBufferIo";

export function rotatePointAroundAxis(p: Pt, pivot: Pt, axis: Pt, angleRad: number): Pt {
  const rel = subPt(p, pivot);
  const a = normalizePt(axis, [0, 0, 1]);
  const cos = Math.cos(angleRad);
  const sin = Math.sin(angleRad);
  const term1 = scalePt(rel, cos);
  const term2 = scalePt(crossPt(a, rel), sin);
  const term3 = scalePt(a, dotPt(a, rel) * (1 - cos));
  return addPt(pivot, addPt(addPt(term1, term2), term3));
}

function recomputeNormals(mesh: TriMeshData): void {
  const tris = meshTriangles(mesh);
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

export interface MeshPlacementOptions {
  translate?: [number, number, number];
  rotateDeg?: [number, number, number];
  scale?: [number, number, number];
  scaleMatrix?: number[];
  pivot?: [number, number, number];
  mirrorNormal?: [number, number, number];
}

export function affinePointTransform(opts: MeshPlacementOptions) {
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

export function placeMeshBuffers(
  mesh: TriMeshData,
  opts: MeshPlacementOptions,
  beforeAffine: (p: Pt) => Pt = (p) => p,
): TriMeshData {
  const result = cloneMesh(mesh);
  const applyToPoint = affinePointTransform(opts);
  result.positions = result.positions.map((p) => applyToPoint(beforeAffine(p)));
  result.edges = result.edges.map((p) => applyToPoint(beforeAffine(p)));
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

