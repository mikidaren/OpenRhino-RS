import type { SubObjectSelection, TriMeshData } from "../../types/blueprint";
import { hasClosedTriangleShell } from "../meshVolumeGate";
import { crossPt, dotPt, scalePt, subPt, toVec3, type Pt } from "./math";
import { extrudeCurveMesh } from "./meshBuilders";
import { PLANE_EPS, projectPlanarRing, simple } from "./planarRing";
import { triangleMetrics } from "./triangleMetrics";
import { rectangularCorners } from "./rectangleSurface";

// Recover only the authored patch. Match duplicated render vertices exactly;
// do not splice near misses, take the longest loop or invent a bounding box.
function patchRim(mesh: TriMeshData, face?: SubObjectSelection | null) {
  const {positions, indices} = mesh;
  const size = indices.length || positions.length;
  if (!size || size % 3 || (face && (face.meshId !== mesh.id || face.kind !== "face" || face.controlComponent)))
    throw Error("Select one planar surface or one current mesh face.");
  const count = face ? face.triangleIndices.length : size / 3;
  if (!count || count > 32768) throw Error("Select a planar patch with 1 to 32768 triangles.");
  const vertices: Pt[] = [], normals: Pt[] = [];
  const byPoint = new Map<string,number>();
  const edges = new Map<string,[number,number] | null>();
  const vertex = (offset:number) => {
    const index = indices.length ? indices[offset] : offset;
    const p = positions[index];
    if (!Number.isInteger(index) || !p || p.length !== 3 || !p.every(Number.isFinite))
      throw Error("Invalid surface vertex.");
    const key = p.join(",");
    let id = byPoint.get(key);
    if (id === undefined) { id = vertices.length; byPoint.set(key,id); vertices.push(p); }
    return id;
  };
  function edge(a:number,b:number) {
    const key = a < b ? a+":"+b : b+":"+a;
    const pair = edges.get(key);
    if (pair === undefined) edges.set(key,[a,b]);
    else if (pair && pair[0] === b && pair[1] === a) edges.set(key,null);
    else throw Error("Inconsistent winding or non-manifold surface.");
  }
  for (let i=0; i<count; i++) {
    const t = face ? face.triangleIndices[i] : i;
    if (!Number.isInteger(t) || t < 0 || t >= size/3) throw Error("Invalid surface triangle.");
    const a = vertex(3*t), b = vertex(3*t+1), c = vertex(3*t+2);
    edge(a,b); edge(b,c); edge(c,a);
    normals.push(crossPt(subPt(vertices[b],vertices[a]),subPt(vertices[c],vertices[a])));
  }
  const next = new Map<number,number>();
  for (const pair of edges.values()) {
    if (!pair) continue;
    if (next.has(pair[0])) throw Error("The surface boundary touches itself.");
    next.set(pair[0],pair[1]);
  }
  if (next.size < 3 || next.size > 2048)
    throw Error("Select one open planar face with 3 to 2048 boundary edges.");
  const rim: number[] = [];
  let id = next.keys().next().value!;
  while (next.has(id)) {
    rim.push(id);
    const to = next.get(id)!;
    next.delete(id);
    id = to;
  }
  if (next.size || id !== rim[0]) throw Error("Select one connected surface without holes.");
  const plane = projectPlanarRing(vertices,rim);
  if (!plane.ok || vertices.some(p=>Math.abs(dotPt(subPt(p,plane.origin),plane.z)) > plane.scale * PLANE_EPS))
    throw Error("ExtrudeSrf requires one planar surface.");
  let area = 0;
  for (const n of normals) {
    const twice = dotPt(n,plane.z);
    if (!(twice > 0 && Number.isFinite(twice))) throw Error("Folded or degenerate surface.");
    area += twice / 2;
  }
  if (face && (!(dotPt(face.normal,plane.z) >= 1-1e-8) || !(Math.abs(face.area-area) <= area*1e-7)))
    throw Error("Select the complete current face again.");
  return { points:rim.map(i=>toVec3(vertices[i])), normal:plane.z, area, projected:plane.points };
}

/** Offer the height prompt only for a source the same extrusion can use.
 * Construction and the height/direction checks still happen on submission. */
export function validatePlanarExtrusionSource(source: TriMeshData, face?: SubObjectSelection | null): void {
  patchRim(source,face);
}

/** Captured only once when a command starts; the visible wire preview
 * doesn't rebuild or publish a solid until a valid mouse click. */
export function planarExtrusionDrawing(source: TriMeshData, face?: SubObjectSelection | null) {
  const {points,normal}=patchRim(source,face);
  const rim=points.map(({x,y,z}):Pt=>[x,y,z]);
  const first=rim[0]!;
  const basePoint=first.map((x,i)=>x+rim.reduce((sum,p)=>sum+(p[i]!-x)/rim.length,0)) as Pt;
  if (!basePoint.every(Number.isFinite)) throw Error("Invalid surface base point.");
  return {rim,axis:normal,basePoint};
}

/** Signed height in model metres. Only an explicit vector overrides the
 * actual surface normal. Both commands share the same cap/wall builder. */
export function extrudePlanarSurface(
  source: TriMeshData, height: number, direction?: readonly [number,number,number], face?: SubObjectSelection | null,
): TriMeshData {
  if (!Number.isFinite(height) || !height) throw Error("Enter a nonzero finite height.");
  return extrudeCertifiedPlanarSurface(source,height,direction,patchRim(source,face));
}

function extrudeCertifiedPlanarSurface(
  source:TriMeshData,height:number,direction:readonly [number,number,number]|undefined,patch:ReturnType<typeof patchRim>,
):TriMeshData {
  if (!Number.isFinite(height) || !height) throw Error("Enter a nonzero finite height.");
  const {points,normal,area}=patch;
  const axis = direction ?? normal;
  const length = Math.hypot(...axis);
  if (!(length > 0 && Number.isFinite(length))) throw Error("Enter a nonzero direction.");
  const unit: Pt = [axis[0]/length,axis[1]/length,axis[2]/length];
  const cosine = Math.abs(dotPt(unit,normal));
  if (!(cosine > 1e-10)) throw Error("Direction lies in the surface plane.");
  const mesh = extrudeCurveMesh({kind:"Polyline",closed:true,points},toVec3(scalePt(unit,height)),true);
  const expected = area * cosine * Math.abs(height);
  const {signedVolume} = triangleMetrics(mesh.positions,mesh.indices);
  if (!(expected > 0 && Number.isFinite(expected) && signedVolume > 0 &&
      Math.abs(signedVolume - expected) <= expected * 5e-6) || !hasClosedTriangleShell(mesh))
    throw Error("Cannot verify a closed solid at this height and direction.");
  return {...mesh, name:"ExtrudeSrf", layer:source.layer, color:[...source.color],
    opacity:source.opacity, roughness:source.roughness, metalness:source.metalness};
}

/**
 * Opt-in first Push/Pull on one complete rectangular open face. Only the
 * actual picked two-triangle surface qualifies; no inferred face from a curve,
 * partial patch on a larger mesh or transfer from render-only geometry.
 */
export function prepareRectangularSurfacePull(source: TriMeshData, face: SubObjectSelection) {
  if (!source.id || source.indices.length !== 6 || source.positions.length > 6 ||
      new Set(source.indices).size !== source.positions.length || face.triangleIndices.length !== 2 ||
      source.bakeSource || source.vertexColors || source.heatmapMeta) return;
  try {
    if (!rectangularCorners(patchRim(source,face).points)) return;
  } catch {
    return;
  }
  return (height: number): TriMeshData => {
    const {positions,indices,normals,edges} = extrudePlanarSurface(source,height,undefined,face);
    return {...source,positions,indices,normals,edges};
  };
}


/** SketchUp-style P on one complete open standalone mesh. Source/command
 * ownership (hidden, lock, links, current pick) stays with the editor host.
 * Authoring provenance, vertex order and triangulation style are irrelevant.
 * Holes and partial patches are still unsupported. */
export function prepareStandaloneSimplePlanarSurfacePull(source:TriMeshData,face:SubObjectSelection) {
  const count=(source.indices.length || source.positions.length)/3;
  if (!source.id || source.id!==face.meshId || face.kind!=="face" || face.controlComponent ||
      source.bakeSource || source.vertexColors || source.heatmapMeta ||
      !Number.isInteger(count) || count<1 || count>4096 || face.triangleIndices.length!==count ||
      new Set(face.triangleIndices).size!==count || face.triangleIndices.some(i=>!Number.isInteger(i)||i<0||i>=count) ||
      source.positions.some(p=>!p.every(v=>Number.isFinite(Math.fround(v))))) return;
  let patch:ReturnType<typeof patchRim>;
  try { patch=patchRim(source,face); }
  catch { return; }
  // P resamples interactive previews; keep quadratic cap certification bounded.
  if (!(patch.area>0 && Number.isFinite(patch.area)) || patch.projected.length>256 || !simple(patch.projected)) return;
  return (height:number):TriMeshData=>{
    const {positions,normals,indices,edges}=extrudeCertifiedPlanarSurface(source,height,undefined,patch);
    if (positions.some(p=>!p.every(v=>Number.isFinite(Math.fround(v)))))
      throw Error("Height exceeds the supported mesh coordinate range.");
    return {...source,positions,normals,indices,edges};
  };
}
