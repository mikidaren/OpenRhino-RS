import type { SubObjectSelection, TriMeshData } from "../../types/blueprint";
import { emptyMeshData, type Pt } from "./math";
import { projectPlanarRing, simple, triangulate } from "./planarRing";
import { extrudePlanarSurface, validatePlanarExtrusionSource } from "./extrudePlanarSurface";

// Quadratic simple-ring certification is intentional and bounded.
const MAX_PENCIL_FACE_VERTICES=256;
const equal=(a:Pt,b:Pt)=>a.every((v,i)=>v===b[i]);

/** One known closed Pencil stroke, not a general SketchUp edge network.
 * No weld, implicit closure, edge splitting, or secondary contour owner.
 * Keep the caller's separate authored Line objects; this face is a draft. */
export function makePencilSurface(closedPoints:readonly Pt[], layer?:string):TriMeshData|null {
  if(closedPoints.length<4 || closedPoints.length>MAX_PENCIL_FACE_VERTICES+1 ||
    closedPoints.some(p=>p.length!==3||!p.every(Number.isFinite)))return null;
  const last=closedPoints[closedPoints.length-1]!;
  if(!equal(closedPoints[0]!,last))return null;
  const vertices=closedPoints.slice(0,-1).map(p=>[...p] as Pt);
  if(new Set(vertices.map(p=>p.join(","))).size!==vertices.length)return null;
  const rim=vertices.map((_,i)=>i), plane=projectPlanarRing(vertices,rim);
  if(!plane.ok||!simple(plane.points))return null;
  const triangles=triangulate(plane.points,rim);
  if(!triangles)return null;
  const face=emptyMeshData("Pencil Face");
  if(layer!==undefined)face.layer=layer;
  face.positions=vertices;
  face.indices=triangles.flat();
  face.normals=vertices.map(()=>[...plane.z]);
  face.edges=vertices.flatMap((p,i)=>[[...p],[...vertices[(i+1)%vertices.length]!]]);
  return face;
}

/** Certify a complete authored Pencil surface using geometry, never its
 * name. Replaying the exact perimeter forbids arbitrary mesh fragments
 * from being presented as the intended authored closed profile. */
export function preparePencilSurfacePull(source:TriMeshData,face:SubObjectSelection) {
  const {positions,indices,edges}=source,n=positions.length;
  if(!source.id||source.id!==face.meshId||face.kind!=="face"||face.controlComponent||
    source.bakeSource||source.vertexColors||source.heatmapMeta||
    n<3||n>MAX_PENCIL_FACE_VERTICES||indices.length!==3*(n-2)||edges.length!==2*n||
    face.triangleIndices.length!==n-2||new Set(face.triangleIndices).size!==n-2)return;
  const replay=makePencilSurface([...positions,positions[0]!]);
  if(!replay||!indices.every((v,i)=>v===replay.indices[i])||
    !edges.every((p,i)=>p.length===3&&equal(p,replay.edges[i]!)))return;
  try { validatePlanarExtrusionSource(source,face); }
  catch { return; }
  return (height:number):TriMeshData=>{
    const {positions,normals,indices,edges}=extrudePlanarSurface(source,height,undefined,face);
    return {...source,positions,normals,indices,edges};
  };
}
