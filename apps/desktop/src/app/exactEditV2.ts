import type { Vec3 } from "../types/blueprint";

type Axis = "x" | "y" | "z";
type Pair<T> = readonly [T, T];

export type ExactEditIntentV2 =
  | { kind: "move"; worldDisplacement: Vec3 }
  | { kind: "rotate"; worldPivot: Vec3; worldAxis: Vec3; radians: number }
  | { kind: "scale1d"; localPivot: Vec3; axis: Axis; factor: number }
  | { kind: "scale2d"; localPivot: Vec3; axes: Pair<Axis>; factors: Pair<number> }
  | { kind: "scale3d"; localPivot: Vec3; factors: Vec3 }
  | { kind: "mirror"; localAxis: Axis; localPlaneCoordinate: number }
  | { kind: "copy"; newBodyId: string }
  | { kind: "pushPull"; signedDistance: number };

export type ExactEditTargetV2 =
  | { kind: "body"; bodyId: string }
  | { kind: "face"; bodyId: string; faceId: string };

export interface ExactEditSelectionV2 {
  readonly documentId: string;
  readonly revision: number;
  readonly targets: readonly ExactEditTargetV2[];
}

export type ExactEditEntityV2 =
  | { readonly kind: "body"; readonly faceIds: ReadonlySet<string> }
  | { readonly kind: "curve" };

/** An authoritative committed read for this document incarnation, never a preview. */
export interface ExactEditAuthorityV2 {
  readonly documentId: string;
  readonly revision: number;
  readonly entities: ReadonlyMap<string, ExactEditEntityV2>;
}

type ExactEditWireV2 =
  | { type: "move"; body: string; world_displacement: Vec3 }
  | { type: "rotate"; body: string; world_pivot: Vec3; world_axis: Vec3; radians: number }
  | { type: "scale_1d"; body: string; local_pivot: Vec3; axis: Axis; factor: number }
  | { type: "scale_2d"; body: string; local_pivot: Vec3; axes: Pair<Axis>; factors: Pair<number> }
  | { type: "scale_3d"; body: string; local_pivot: Vec3; factors: Vec3 }
  | { type: "mirror"; body: string; local_axis: Axis; local_plane_coordinate: number }
  | { type: "copy"; body: string; new_body: string }
  | { type: "push_pull"; target: { body: string; face: string }; signed_distance: number };

type Rejection = "staleSelection" | "singleTargetRequired" | "unknownBody" | "unknownFace"
  | "bodyRequired" | "faceRequired" | "invalidParameters";
export type ExactEditResolutionV2 =
  | { kind: "ready"; documentId: string; expectedRevision: number; command: ExactEditWireV2 }
  | { kind: "rejected"; reason: Rejection };

const reject = (reason: Rejection): ExactEditResolutionV2 => ({ kind: "rejected", reason });
const finite = Number.isFinite;
const vec = (p: Vec3): Vec3 => ({ x: p.x, y: p.y, z: p.z });
const finiteVec = (p: Vec3) => finite(p.x) && finite(p.y) && finite(p.z);
const factor = (v: number) => finite(v) && v > 0;
const axis = (v: Axis) => v === "x" || v === "y" || v === "z";
const id = (v: string) => v.trim().length > 0 && !/[\x00-\x1f\x7f-\x9f]/.test(v);

/**
 * Qualify one exact target before dispatch. Submit only the ready payload with
 * its returned revision; Rust independently checks expectedRevision,
 * topology, geometric support and retired IDs. This never queries or edits a mesh.
 */
export function exactEditV2Command(
  intent: ExactEditIntentV2,
  selection: ExactEditSelectionV2,
  authority: ExactEditAuthorityV2,
): ExactEditResolutionV2 {
  const { documentId, revision, entities } = authority;
  if (!id(documentId) || !Number.isSafeInteger(revision) || revision < 0
      || selection.documentId !== documentId || selection.revision !== revision) return reject("staleSelection");
  const [target] = selection.targets;
  if (selection.targets.length !== 1 || !target) return reject("singleTargetRequired");
  const body = target.bodyId;
  const owner = entities.get(body);
  if (!id(body) || owner?.kind !== "body") return reject("unknownBody");

  const ready = (command: ExactEditWireV2): ExactEditResolutionV2 =>
    ({ kind: "ready", documentId, expectedRevision: revision, command });
  const invalid = () => reject("invalidParameters");

  if (intent.kind === "pushPull") {
    if (target.kind !== "face") return reject("faceRequired");
    const face = target.faceId;
    if (!id(face) || !owner.faceIds.has(face)) return reject("unknownFace");
    return finite(intent.signedDistance)
      ? ready({ type: "push_pull", target: { body, face }, signed_distance: intent.signedDistance })
      : invalid();
  }
  if (target.kind !== "body") return reject("bodyRequired");

  switch (intent.kind) {
    case "move":
      return finiteVec(intent.worldDisplacement)
        ? ready({ type: "move", body, world_displacement: vec(intent.worldDisplacement) })
        : invalid();
    case "rotate": {
      const { worldPivot, worldAxis, radians } = intent;
      return finiteVec(worldPivot) && finiteVec(worldAxis) && (worldAxis.x || worldAxis.y || worldAxis.z)
          && finite(radians) && Math.abs(radians) <= 2 * Math.PI
        ? ready({ type: "rotate", body, world_pivot: vec(worldPivot), world_axis: vec(worldAxis), radians })
        : invalid();
    }
    case "scale1d":
      return finiteVec(intent.localPivot) && axis(intent.axis) && factor(intent.factor)
        ? ready({ type: "scale_1d", body, local_pivot: vec(intent.localPivot), axis: intent.axis, factor: intent.factor })
        : invalid();
    case "scale2d": {
      const [a, b] = intent.axes;
      const [u, v] = intent.factors;
      return finiteVec(intent.localPivot) && axis(a) && axis(b) && a !== b && factor(u) && factor(v)
        ? ready({ type: "scale_2d", body, local_pivot: vec(intent.localPivot), axes: [a, b], factors: [u, v] })
        : invalid();
    }
    case "scale3d": {
      const { localPivot, factors } = intent;
      return finiteVec(localPivot) && factor(factors.x) && factor(factors.y) && factor(factors.z)
        ? ready({ type: "scale_3d", body, local_pivot: vec(localPivot), factors: vec(factors) })
        : invalid();
    }
    case "mirror":
      return axis(intent.localAxis) && finite(intent.localPlaneCoordinate)
        ? ready({ type: "mirror", body, local_axis: intent.localAxis, local_plane_coordinate: intent.localPlaneCoordinate })
        : invalid();
    case "copy":
      return id(intent.newBodyId) && !entities.has(intent.newBodyId)
        ? ready({ type: "copy", body, new_body: intent.newBodyId })
        : invalid();
  }
}
