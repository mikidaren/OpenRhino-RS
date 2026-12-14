import type { TriMeshData } from "../types/blueprint";

type Point = [number, number, number];

// Compact meshes only. Beyond 16,384 m, adjacent Float32s can be almost
// 2 mm apart. Within 1,024 m of a local origin the roundoff stays <0.1 mm.
export function surveyAnchor(mesh: Pick<TriMeshData, "positions" | "edges">): Point | undefined {
  const first = mesh.positions[0];
  if (!first || Math.max(Math.abs(first[0]),Math.abs(first[1]),Math.abs(first[2])) < 16_384) return;
  // Integer translations only on axes where world packing actually loses detail.
  const anchor: Point = [0,0,0];
  for (const points of [mesh.positions,mesh.edges ?? []]) {
    for (const p of points) {
      for (let k=0; k<3; k++) {
        if (!(Math.abs(p[k]-first[k]) <= 1024)) return;
        if (Math.abs(Math.fround(p[k])-p[k]) > 0.0001) anchor[k]=Math.round(first[k]);
      }
    }
  }
  return anchor.some(Boolean) ? anchor : undefined;
}

export function packPositions(points: readonly Point[], anchor?: Point): Float32Array {
  const out = new Float32Array(points.length * 3);
  if (!anchor) {
    points.forEach((p,i)=>{
      out[i*3] = p[0];
      out[i*3+1] = p[1];
      out[i*3+2] = p[2];
    });
    return out;
  }
  const [x,y,z] = anchor;
  points.forEach((p,i)=>{
    out[i*3] = p[0]-x;
    out[i*3+1] = p[1]-y;
    out[i*3+2] = p[2]-z;
  });
  return out;
}
