import type { SubObjectSelection, TriMeshData } from "../../types/blueprint";
import { validatePlanarExtrusionSource } from "../../core/geometry/extrudePlanarSurface";
import { extractCoplanarFaceRegion } from "../../rhino/arch";
import { editableFaceSource } from "./pushPullEdit";
import type { Pt } from "../../core/geometry/math";

type CopyDocument = Parameters<typeof editableFaceSource>[1] & {
  session: object;
  revision: number;
  face: SubObjectSelection | null;
  selectedMeshIds: readonly string[];
  selectedCurveIds: readonly string[];
};

function certify(source: TriMeshData, face: SubObjectSelection) {
  if (face.kind !== "face" || face.controlComponent || !source.indices.length || !face.triangleIndices.length)
    throw Error("Select one complete editable mesh face.");
  // Rebuild the same full region as Ctrl+Shift picking; a render-triangle
  // subset is not a face, even if its forged area and winding are consistent.
  const complete = extractCoplanarFaceRegion(source, face.triangleIndices[0]!);
  const picked = new Set(face.triangleIndices);
  if (!complete || picked.size !== face.triangleIndices.length ||
      complete.triangleIndices.length !== picked.size || complete.triangleIndices.some(i => !picked.has(i)))
    throw Error("Select the complete current face again.");
  validatePlanarExtrusionSource(source, face); // exact seams, planar, one verified rim

  const vertices: Pt[] = [], normals: Pt[] = [], indices: number[] = [];
  const vertexColors: Pt[] | undefined = source.vertexColors ? [] : undefined;
  const byIndex = new Map<number,number>();
  const edgeUse = new Map<string, {a: number; b: number; uses: number}>();
  const keys: string[] = [];
  function vertex(index: number) {
    const old = byIndex.get(index);
    if (old !== undefined) return old;
    const id = vertices.length;
    byIndex.set(index, id);
    const p = source.positions[index]!;
    vertices.push([...p]);
    keys.push(p.join(","));
    const n = source.normals?.[index];
    normals.push(n?.length === 3 && n.every(Number.isFinite) ? [...n] : [...complete!.normal]);
    if (vertexColors) {
      const c = source.vertexColors![index];
      if (!c || c.length !== 3 || !c.every(Number.isFinite)) throw Error("Invalid surface vertex color.");
      vertexColors.push([...c]);
    }
    return id;
  }
  function edge(a: number, b: number) {
    const x = keys[a]!, y = keys[b]!;
    const key = x < y ? x+"|"+y : y+"|"+x;
    const old = edgeUse.get(key);
    if (old) ++old.uses;
    else edgeUse.set(key, {a,b,uses:1});
  }
  for(const t of complete.triangleIndices) {
    const a=vertex(source.indices[t*3]!),b=vertex(source.indices[t*3+1]!),c=vertex(source.indices[t*3+2]!);
    indices.push(a,b,c);edge(a,b);edge(b,c);edge(c,a);
  }
  const border = [...edgeUse.values()].filter(e=>e.uses===1).flatMap(({a,b})=>[a,b]);
  return function makeFace(offset: Pt, id: string, name: string): TriMeshData {
    if (!id || id===source.id || !name || !offset.every(Number.isFinite) || Math.hypot(...offset)<=1e-9)
      throw Error("Enter a nonzero face copy displacement.");
    const positions = vertices.map(p => p.map((x,i)=>x+offset[i]) as Pt);
    if (positions.some((p,i)=>!p.every(Number.isFinite) ||
       p.some((x,j)=>offset[j]!==0 && vertices[i]![j]===x)))
      throw Error("Face copy displacement cannot be represented at this location.");
    return {
      id,name,layer:source.layer,color:[...source.color],positions,
      normals:normals.map(n=>[...n]),indices:[...indices],edges:border.map(i=>[...positions[i]!]),
      ...(vertexColors ? {vertexColors:vertexColors.map(c=>[...c])} : {}),
      opacity:source.opacity,roughness:source.roughness,metalness:source.metalness,
    };
  };
}

/** Call once when Alt+Move takes ownership, before any PushPull preview.
 * Host commits the returned open face once alongside unchanged source,
 * preserving its source layer, and must not retry through PushPull on refusal. */
export function beginFaceCopy(face: SubObjectSelection, read: () => CopyDocument) {
  const start = read();
  const source = editableFaceSource(face.meshId, start);
  if (!source || start.face !== face || start.selectedMeshIds.length || start.selectedCurveIds.length) return;
  // A missing/renamed layer is not a valid destination, even if the owner exists.
  if (start.layers.filter(l=>l.name===source.layer).length !== 1) return;
  const makeFace = certify(source, face);
  const {session,revision}=start, layer=source.layer;
  let closed = false;
  function current() {
    const live = read();
    return !closed && live.session===session && live.revision===revision && live.face===face &&
      !live.selectedMeshIds.length && !live.selectedCurveIds.length &&
      live.layers.filter(l=>l.name===layer).length===1 && editableFaceSource(face.meshId,live)===source;
  }
  return {
    source,face,current,
    cancel(){closed=true;},
    finish(offset: Pt,id: string,name: string) {
      if (!current()) return;
      closed=true;
      return makeFace(offset,id,name);
    },
  };
}
