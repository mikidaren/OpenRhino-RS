import type { TriMeshData } from "../../types/blueprint";
import { hasClosedTriangleShell } from "../meshVolumeGate";
import { extrudeCurveMesh } from "./meshBuilders";

// Prove the actual six rectangles, never infer a box from its bounds alone.
// Shared-index boxes and flat-shaded triangle soup are both valid.
function axisBox(mesh: TriMeshData) {
  const {positions:p,indices:t}=mesh;
  if (t?.length!==36 || !p || p.length>36 || !hasClosedTriangleShell(mesh)) return null;
  const axes=[0,1,2];
  const lo=axes.map(k=>Math.min(...p.map(v=>v[k])));
  const hi=axes.map(k=>Math.max(...p.map(v=>v[k])));
  if (axes.some(k=>lo[k]===hi[k] || p.some(v=>v[k]!==lo[k] && v[k]!==hi[k]))) return null;
  const missing: number[][]=Array.from({length:6},()=>[]);
  for (let i=0;i<t.length;i+=3) {
    const tri=t.slice(i,i+3).map(j=>p[j]);
    const k=axes.find(j=>tri.every(v=>v[j]===tri[0][j]));
    if (k===undefined) return null;
    const u=(k+1)%3,v=(k+2)%3;
    // In each face's 00/01/10/11 corner numbering, two triangles
    // cover the rectangle exactly iff they omit opposite corners.
    const omitted=6-tri.reduce((sum,q)=>sum+Number(q[u]===hi[u])+2*Number(q[v]===hi[v]),0);
    missing[2*k+Number(tri[0][k]===hi[k])].push(omitted);
  }
  if (!missing.every(pair=>pair.length===2 && pair[0]+pair[1]===3)) return null;
  return {lo,hi};
}

/** A minus B: X jambs, Y through-cut and an open bottom below a lintel.
 * The exact difference is a single extruded U, not a mesh with holes. */
export function boxDoorDifference(a:TriMeshData,b:TriMeshData):TriMeshData|null {
  const wall=axisBox(a);
  if (!wall) return null;
  const cut=axisBox(b);
  if (!cut) return null;
  const {lo:[x0,y0,z0],hi:[x1,y1,z1]}=wall;
  const {lo:[left,front,bottom],hi:[right,back,head]}=cut;
  if (!(x0<left && right<x1 && front<y0 && back>y1 &&
      bottom<=z0 && z0<head && head<z1 && y0+(y1-y0)===y1)) return null;
  const points=[[x0,z0],[left,z0],[left,head],[right,head],
    [right,z0],[x1,z0],[x1,z1],[x0,z1]].map(([x,z])=>({x,y:y0,z}));
  const result=extrudeCurveMesh({points,closed:true,kind:"Polyline"},{x:0,y:y1-y0,z:0},true);
  if (!hasClosedTriangleShell(result)) throw new Error("Cannot resolve a closed doorway at this scale.");
  return result;
}
