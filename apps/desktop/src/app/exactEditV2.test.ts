import { describe, expect, it } from "vitest";
import { exactEditV2Command as edit, type ExactEditEntityV2 } from "./exactEditV2";

type EditCommand = typeof edit;

const body = { kind: "body", bodyId: "rotated-box" } as const;
const face = { kind: "face", bodyId: body.bodyId, faceId: "cap-1" } as const;
const state = { documentId: "open-18", revision: 17 };
const authority: Parameters<EditCommand>[2] = {
  ...state,
  entities: new Map<string, ExactEditEntityV2>([
    [body.bodyId, { kind: "body", faceIds: new Set([face.faceId]) }],
    ["adjacent", { kind: "body", faceIds: new Set(["sibling-cap"]) }],
    ["curve", { kind: "curve" }],
  ]),
};
const pick = (...targets: Parameters<EditCommand>[1]["targets"]) => ({ ...state, targets });
const ready = (command: unknown) => ({ kind: "ready", documentId: state.documentId, expectedRevision: 17, command });
const pivot = { x: 10, y: 20, z: 30 };
const displacement = { x: 4, y: -3, z: 0 };
const move = { kind: "move", worldDisplacement: displacement } as const;

describe("Rust v2 exact edits", () => {
  it("submits only authored world-frame movement and rotation with the read revision", () => {
    expect(edit(move, pick(body), authority))
      .toEqual(ready({ type: "move", body: body.bodyId, world_displacement: displacement }));
    const axis = { x: 0, y: -1, z: 0 };
    expect(edit({ kind: "rotate", worldPivot: pivot, worldAxis: axis, radians: Math.PI / 3 }, pick(body), authority))
      .toEqual(ready({ type: "rotate", body: body.bodyId, world_pivot: pivot, world_axis: axis, radians: Math.PI / 3 }));
  });

  it("serializes local transform fields and preserves axis-factor ordering", () => {
    expect(edit({ kind: "scale1d", localPivot: pivot, axis: "z", factor: 2 }, pick(body), authority))
      .toEqual(ready({ type: "scale_1d", body: body.bodyId, local_pivot: pivot, axis: "z", factor: 2 }));
    expect(edit({ kind: "scale2d", localPivot: pivot, axes: ["z", "x"], factors: [2, 3] }, pick(body), authority))
      .toEqual(ready({ type: "scale_2d", body: body.bodyId, local_pivot: pivot, axes: ["z", "x"], factors: [2, 3] }));
    const factors = { x: 0.5, y: 2, z: 1 };
    expect(edit({ kind: "scale3d", localPivot: pivot, factors }, pick(body), authority))
      .toEqual(ready({ type: "scale_3d", body: body.bodyId, local_pivot: pivot, factors }));
    expect(edit({ kind: "mirror", localAxis: "x", localPlaneCoordinate: -3 }, pick(body), authority))
      .toEqual(ready({ type: "mirror", body: body.bodyId, local_axis: "x", local_plane_coordinate: -3 }));
  });

  it("copies to a new ID and refuses current body or curve collisions", () => {
    expect(edit({ kind: "copy", newBodyId: "copy-2" }, pick(body), authority))
      .toEqual(ready({ type: "copy", body: body.bodyId, new_body: "copy-2" }));
    for (const id of ["adjacent", body.bodyId, "curve", "", "bad\u0007id"]) {
      expect(edit({ kind: "copy", newBodyId: id }, pick(body), authority).kind).toBe("rejected");
    }
  });

  it("qualifies a signed PushPull with the picked face and its actual body owner", () => {
    const push = { kind: "pushPull", signedDistance: -0.75 } as const;
    expect(edit(push, pick(face), authority))
      .toEqual(ready({ type: "push_pull", target: { body: face.bodyId, face: face.faceId }, signed_distance: -0.75 }));
    expect(edit(push, pick(body), authority).kind).toBe("rejected");
    expect(edit(push, pick({ ...face, bodyId: "adjacent" }), authority).kind).toBe("rejected");
    expect(edit(move, pick(face), authority).kind).toBe("rejected");
  });

  it("refuses stale picks, unknown exact IDs, and multi-select without a submit payload", () => {
    for (const invalid of [
      { ...pick(body), revision: 16 }, { ...pick(body), revision: 18 }, { ...pick(body), documentId: "open-17" },
    ]) {
      expect(edit(move, invalid, authority)).toEqual({ kind: "rejected", reason: "staleSelection" });
    }
    for (const invalid of [
      pick(), pick(body, body), pick(body, { ...body, bodyId: "adjacent" }), pick(body, face),
      pick({ ...body, bodyId: "unknown" }), pick({ ...body, bodyId: "curve" }),
    ]) {
      expect(edit(move, invalid, authority).kind).toBe("rejected");
    }
    const unsafe = Number.MAX_SAFE_INTEGER + 1;
    expect(edit(move, { ...pick(body), revision: unsafe }, { ...authority, revision: unsafe }).kind).toBe("rejected");
  });

  it("rejects malformed geometry input rather than coercing to a different edit", () => {
    const invalids: Parameters<EditCommand>[0][] = [
      { ...move, worldDisplacement: { ...displacement, y: Infinity } },
      { kind: "rotate", worldPivot: pivot, worldAxis: { x: 0, y: 0, z: 0 }, radians: 1 },
      { kind: "rotate", worldPivot: pivot, worldAxis: { x: 1, y: 0, z: 0 }, radians: 7 },
      { kind: "scale1d", localPivot: pivot, axis: "x", factor: -2 },
      { kind: "scale2d", localPivot: pivot, axes: ["y", "y"], factors: [1, 2] },
      { kind: "scale3d", localPivot: pivot, factors: { x: 1, y: 0, z: 1 } },
      { kind: "mirror", localAxis: "x", localPlaneCoordinate: NaN },
    ];
    for (const intent of invalids) expect(edit(intent, pick(body), authority).kind).toBe("rejected");
    expect(edit({ kind: "pushPull", signedDistance: NaN }, pick(face), authority).kind).toBe("rejected");
  });

  it("keeps the authorized payload independent of mutable UI vector and tuple state", () => {
    const localPivot = { ...pivot };
    const axes = ["z", "x"] as const;
    const factors: [number, number] = [2, 3];
    const result = edit({ kind: "scale2d", localPivot, axes, factors }, pick(body), authority);
    localPivot.x = -100;
    factors[0] = -5;
    expect(result).toEqual(ready({ type: "scale_2d", body: body.bodyId, local_pivot: pivot, axes, factors: [2, 3] }));
  });
});
