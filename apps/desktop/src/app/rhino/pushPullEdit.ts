import type { LayerState } from "../types";
import type { SubObjectSelection, TriMeshData } from "../../types/blueprint";
import { preparePushPull } from "../../rhino/arch";
import { preparePencilSurfacePull } from "../../core/geometry/pencilSurface";
import { prepareRectangularSurfacePull, prepareStandaloneSimplePlanarSurfacePull } from "../../core/geometry/extrudePlanarSurface";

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

// Capture at pick time, not on command dispatch. Legacy selection-only
// callbacks clear the face without advancing the document revision.
export function captureFacePick(face: SubObjectSelection, read: () => FaceDocument) {
  const start = read();
  const source = editableFaceSource(face.meshId, start);
  if (!source || start.face !== face || start.selectedMeshIds.length || start.selectedCurveIds.length) return;
  const { session, revision } = start;
  function current() {
    const live = read();
    return live.session === session && live.revision === revision && live.face === face &&
      !live.selectedMeshIds.length && !live.selectedCurveIds.length &&
      editableFaceSource(face.meshId, live) === source;
  }
  const begin = (sub: SubObjectSelection, extrude: boolean, hit?: TriMeshData, sketchOpenFace = false) => {
    if (sub !== face || (hit && hit !== source) || !current()) return;
    return beginPushPull(source, face, extrude, current, sketchOpenFace);
  };
  return Object.assign(begin, { current });
}
