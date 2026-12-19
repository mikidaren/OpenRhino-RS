import type { Pt } from "../../core/geometry/math";
import type { LayerState } from "../types";
import type { SubObjectSelection, TriMeshData } from "../../types/blueprint";
import { extractCoplanarFaceRegion, preparePushPull } from "../../rhino/arch";
import { preparePencilSurfacePull } from "../../core/geometry/pencilSurface";
import { prepareRectangularSurfacePull, prepareStandaloneSimplePlanarSurfacePull, validatePlanarExtrusionSource } from "../../core/geometry/extrudePlanarSurface";

interface Scene {
  meshes: readonly TriMeshData[];
  layers: readonly LayerState[];
  locked: readonly string[];
  hidden: readonly string[];
  deleted: readonly string[];
  linked: boolean;
}

/** A render hit is not authority to bake previews or detach linked geometry. */
export function editableFaceSource(id: string, scene: Scene) {
  if (scene.linked || scene.locked.includes(id) || scene.hidden.includes(id) || scene.deleted.includes(id)) return;
  const matches = scene.meshes.filter(m => m.id === id);
  const source = matches[0];
  if (!source || matches.length !== 1 || source.bakeSource ||
      scene.layers.some(l => l.name === source.layer && (l.layerLocked || l.layerHidden))) return;
  return source;
}

type Candidate =
  | { kind: "shell"; distance: number; mesh: TriMeshData }
  | { kind: "unverified"; distance: number }
  | { kind: "invalid"; distance: number; reason: string };

/** One pointer gesture or typed invocation. Face and mesh identity are revision
 * tokens: scene edits replace meshes and Undo resets the component selection. */
export function beginPushPull(source: TriMeshData, face: SubObjectSelection, extrude: boolean,
  current: () => boolean = () => true, sketchOpenFace = false) {
  const indexCount=source.indices.length || (sketchOpenFace ? source.positions.length : 0);
  if (face.kind !== "face" || face.controlComponent || source.id !== face.meshId ||
      !face.triangleIndices.length || face.triangleIndices.some(i =>
        !Number.isInteger(i) || i < 0 || i * 3 + 2 >= indexCount)) {
    throw new Error("Select one current mesh face.");
  }
  const openFace = sketchOpenFace && extrude
    ? prepareRectangularSurfacePull(source,face) ?? preparePencilSurfacePull(source,face) ??
      prepareStandaloneSimplePlanarSurfacePull(source,face)
    : undefined;
  const plan = openFace ? {verified:true,evaluate:openFace} : preparePushPull(source, face, extrude);
  let latest: Candidate | undefined;
  let closed = false;
  function preview(distance: number): Candidate {
    if (closed) throw new Error("PushPull already ended.");
    if (!current()) {
      closed = true;
      return latest = { kind: "invalid", distance, reason: "Document or selection changed. Select the face again." };
    }
    if (latest?.distance === distance) return latest;
    if (!Number.isFinite(distance) || distance === 0) {
      return latest = { kind: "invalid", distance, reason: "Enter a nonzero distance." };
    }
    if (!plan.verified) return latest = { kind: "unverified", distance };
    try {
      return latest = { kind: "shell", distance, mesh: plan.evaluate(distance) };
    } catch (error) {
      return latest = { kind: "invalid", distance, reason: error instanceof Error ? error.message : String(error) };
    }
  }
  return {
    face, source, extrude, supportsShellPreview: plan.verified, preview, isCurrent: () => !closed && current(),
    cancel() { closed = true; latest = undefined; },
    confirm(distance: number, live: TriMeshData | undefined, selection: SubObjectSelection | null, mode: boolean) {
      if (closed || !current() || live !== source || selection !== face || mode !== extrude ||
          (latest && latest.distance !== distance)) {
        closed = true;
        throw new Error("Face or settings changed. Select an editable face again.");
      }
      const candidate = preview(distance);
      closed = true;
      if (candidate.kind === "invalid") throw new Error(candidate.reason);
      return candidate.kind === "shell" ? candidate.mesh : plan.evaluate(distance);
    },
  };
}
export type PushPullEdit = ReturnType<typeof beginPushPull>;

type FaceDocument = Scene & {
  session: object;
  revision: number;
  face: SubObjectSelection | null;
  selectedMeshIds: readonly string[];
  selectedCurveIds: readonly string[];
};

/** Ordinary face freshness only, not a preview or a write. Legacy
 * selection-only callbacks can change the face without advancing revision.
 * A caller may tighten (never widen) admission with its own layer rule. */
export function captureOrdinaryFaceStamp(face: SubObjectSelection, read: () => FaceDocument,
  operationAllows?: (live:FaceDocument,layer:string)=>boolean) {
  const start = read();
  const source = editableFaceSource(face.meshId, start);
  if (!source || start.face !== face || start.selectedMeshIds.length || start.selectedCurveIds.length) return;
  const { session, revision } = start, layer=source.layer;
  if (operationAllows?.(start,layer) === false) return;
  function current() {
    const live = read();
    return live.session === session && live.revision === revision && live.face === face &&
      !live.selectedMeshIds.length && !live.selectedCurveIds.length &&
      editableFaceSource(face.meshId, live) === source && operationAllows?.(live,layer) !== false;
  }
  return {source,current};
}

export function captureFacePick(face: SubObjectSelection, read: () => FaceDocument) {
  const stamp=captureOrdinaryFaceStamp(face,read);
  if(!stamp)return;
  const {source,current}=stamp;
  const begin = (sub: SubObjectSelection, extrude: boolean, hit?: TriMeshData, sketchOpenFace = false) => {
    if (sub !== face || (hit && hit !== source) || !current()) return;
    return beginPushPull(source, face, extrude, current, sketchOpenFace);
  };
  return Object.assign(begin, { current });
}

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
export function beginFaceCopy(face: SubObjectSelection, read: Parameters<typeof captureOrdinaryFaceStamp>[1]) {
  // Unlike an ordinary PushPull, FaceCopy needs a unique destination layer.
  const stamp=captureOrdinaryFaceStamp(face,read,(doc,layer)=>doc.layers.filter(l=>l.name===layer).length===1);
  if (!stamp) return;
  const {source}=stamp;
  const makeFace=certify(source,face);
  let closed=false;
  const current=()=>!closed && stamp.current();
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
