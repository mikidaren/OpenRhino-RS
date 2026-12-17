import type { CurveData, TriMeshData } from "../types/blueprint";
import { affinePointTransform, transformMeshLocal, type TransformMeshLocalOptions } from "../core/geometry/localOps";

type Pt = [number,number,number];

export function finiteRotationAngle(degrees: number): boolean {
  // This is the intermediate expression used by the current world-axis rotation.
  return Number.isFinite(degrees * Math.PI);
}

export function isUsableRotationPoint(point: Pt): boolean {
  return point.every(value=>Number.isFinite(Math.fround(value)));
}

function distinctPt(a: Pt, b: Pt): boolean {
  return a[0] !== b[0] || a[1] !== b[1] || a[2] !== b[2];
}

function collapsedMeshEdge(before: TriMeshData, after: TriMeshData): boolean {
  const lost = (a: Pt,b: Pt,c: Pt,d: Pt) => distinctPt(a,b) && !distinctPt(c,d);
  for (let i=0;i+1<before.edges.length;i+=2) {
    if (lost(before.edges[i]!,before.edges[i+1]!,after.edges[i]!,after.edges[i+1]!)) return true;
  }
  const authored = (i:number,j:number) => {
    const a=before.positions[i], b=before.positions[j], c=after.positions[i], d=after.positions[j];
    return Boolean(a && b && c && d && lost(a,b,c,d));
  };
  const indexed=before.indices.length>=3;
  const count=indexed?before.indices.length:before.positions.length;
  for (let t=0;t+2<count;t+=3) {
    const i=indexed?before.indices[t]!:t, j=indexed?before.indices[t+1]!:t+1, k=indexed?before.indices[t+2]!:t+2;
    if (authored(i,j) || authored(j,k) || authored(k,i)) return true;
  }
  return false;
}

function collapsedCurveSegment(before: CurveData, after: CurveData): boolean {
  const distinct=(a: CurveData["points"][number], b: CurveData["points"][number]) =>
    a.x !== b.x || a.y !== b.y || a.z !== b.z;
  const lost = (i:number,j:number) => distinct(before.points[i]!,before.points[j]!) &&
    !distinct(after.points[i]!,after.points[j]!);
  for (let i=0;i+1<before.points.length;i++) if (lost(i,i+1)) return true;
  return before.closed && before.points.length>1 && lost(before.points.length-1,0);
}

export function stageFiniteRotation(
  affine: TransformMeshLocalOptions, edit: (curve: CurveData)=>CurveData,
  meshes: readonly TriMeshData[], curves: readonly CurveData[], cageVertices: readonly Pt[] = [],
) {
  if (!affine.pivot || !isUsableRotationPoint(affine.pivot) ||
      !affine.rotateDeg || !affine.rotateDeg.every(finiteRotationAngle)) return null;
  const stage = {meshes:new Map<string,TriMeshData>(),curves:new Map<string,CurveData>()};
  for (const mesh of meshes) {
    const rotated=transformMeshLocal(mesh,affine);
    if (!rotated.positions.every(isUsableRotationPoint) || !rotated.edges.every(isUsableRotationPoint) ||
        !rotated.normals.every(isUsableRotationPoint) || collapsedMeshEdge(mesh,rotated)) return null;
    stage.meshes.set(mesh.id,rotated);
  }
  for (const curve of curves) {
    if (!curve.id) return null;
    const rotated=edit(curve);
    if (rotated.points.length !== curve.points.length || !rotated.points.every(({x,y,z})=>isUsableRotationPoint([x,y,z])) ||
        collapsedCurveSegment(curve,rotated)) return null;
    stage.curves.set(curve.id,rotated);
  }
  const transform=affinePointTransform(affine);
  if (!cageVertices.every(p=>isUsableRotationPoint(transform(p)))) return null;
  return stage;
}
