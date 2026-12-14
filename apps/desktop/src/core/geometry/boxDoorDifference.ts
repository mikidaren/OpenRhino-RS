import { hasClosedTriangleShell } from "../meshVolumeGate";
import type { TriMeshData } from "../../types/blueprint";
import { axisBox } from "./axisBox";
import { extrudeCurveMesh } from "./meshBuilders";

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
