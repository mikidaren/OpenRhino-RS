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

/** A minus B: X or Y through-cut and an open bottom below a lintel.
 * The exact difference is a single extruded U, not a mesh with holes. */
export function boxDoorDifference(a:TriMeshData,b:TriMeshData):TriMeshData|null {
  const wall=axisBox(a);
  if (!wall) return null;
  const cut=axisBox(b);
  if (!cut) return null;
  // Only strict penetration determines the thickness axis, not aspect ratio.
  const throughX=cut.lo[0]<wall.lo[0] && cut.hi[0]>wall.hi[0];
  const [u,v]=throughX ? [1,0] : [0,1];
  const [u0,u1,v0,v1]=[wall.lo[u],wall.hi[u],wall.lo[v],wall.hi[v]];
  const [left,right,z0,z1,head]=[cut.lo[u],cut.hi[u],wall.lo[2],wall.hi[2],cut.hi[2]];
  if (!(u0<left && right<u1 && cut.lo[v]<v0 && cut.hi[v]>v1 &&
      cut.lo[2]<=z0 && z0<head && head<z1 && v0+(v1-v0)===v1)) return null;
  // Build in world coordinates so the cap builder handles winding and normals.
  const world=(width:number,depth:number,z:number)=>throughX
    ? {x:depth,y:width,z} : {x:width,y:depth,z};
  const points=[[u0,z0],[left,z0],[left,head],[right,head],
    [right,z0],[u1,z0],[u1,z1],[u0,z1]].map(([w,z])=>world(w,v0,z));
  const result=extrudeCurveMesh({points,closed:true,kind:"Polyline"},world(0,v1-v0,0),true);
  if (!hasClosedTriangleShell(result)) throw new Error("Cannot resolve a closed doorway at this scale.");
  return result;
}
