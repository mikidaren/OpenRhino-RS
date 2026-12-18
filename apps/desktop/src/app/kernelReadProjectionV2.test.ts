import {describe, expect, it} from "vitest";
import {kernelDisplayPickV2, projectKernelReadReplyV2} from "./kernelReadProjectionV2";

const lease = {documentId: "cold-project/incarnation-5", revision: 13};
const first = "9007199254740992";
const second = "9007199254740993";
const face = "18446744073709551615";
const placement = {
  origin: {x: 40_000_000, y: -5_000_000, z: 3},
  x_axis: {x: 0, y: 1, z: 0},
  y_axis: {x: -1, y: 0, z: 0},
  normal: {x: 0, y: 0, z: 1},
};
const ready = () => ({
  kind: "body", status: "ready", placement: structuredClone(placement),
  positions: [[0, 0, 0], [0.125, 0, 0], [0, 1, 0]],
  normals: [[0, 0, 1], [0, 0, 1], [0, 0, 1]],
  indices: [0, 1, 2], edges: [[0, 0, 0], [0.125, 0, 0], [0.125, 0, 0], [0, 1, 0]],
  triangleFaceIds: [face], edgeSegmentIds: ["e0", "e0"],
});
const entry = (entityId: unknown, display: unknown = ready()) => ({entityId, display});
const reply = (...views: ReturnType<typeof entry>[]) => ({
  protocolVersion: 2, ok: true, ...lease,
  result: {op: "read", undoDepth: 2, redoDepth: 1, views},
});

describe("v2 exact display projection", () => {
  it("keeps body-local display and full Rust placement; preserves large opaque identity without coercion", () => {
    const source = ready();
    const view = projectKernelReadReplyV2(reply(entry(first, source), entry(second)), lease)!;
    expect(view).toMatchObject({documentId: lease.documentId, revision: 13, undoDepth: 2, redoDepth: 1});
    expect(view.caches.map(cache => cache.bodyId)).toEqual([first, second]);
    expect(view.caches[0]).toEqual({bodyId: first, placement, positions: source.positions,
      normals: source.normals, indices: source.indices, edges: source.edges,
      triangleFaceIds: [face], edgeSegmentIds: ["e0", "e0"]});
    source.placement.origin.x = 7; source.positions[1][0] = 500; source.triangleFaceIds[0] = "alien";
    expect(view.caches[0].positions[1][0]).toBe(0.125);
    expect(view.caches[0].placement.origin.x).toBe(40_000_000);
    expect(view.caches[0].triangleFaceIds[0]).toBe(face);
    expect(Object.isFrozen(view.caches[0].positions[1])).toBe(true);
    expect(Object.isFrozen(view.caches[0].placement.origin)).toBe(true);
    expect(Object.isFrozen(view.caches)).toBe(true);
    expect(Object.isFrozen(view)).toBe(true);
  });

  it("uses exact triangle/segment ordinals with body namespace; rejects copied, foreign, and stale caches", () => {
    const view = projectKernelReadReplyV2(reply(entry(first), entry(second)), lease)!;
    const [a, b] = view.caches;
    expect(kernelDisplayPickV2(view, a, "face", 0, lease)).toEqual({...lease, bodyId: first, kind: "face", id: face});
    expect(kernelDisplayPickV2(view, b, "face", 0, lease)).toEqual({...lease, bodyId: second, kind: "face", id: face});
    expect(kernelDisplayPickV2(view, a, "edge", 1, lease)).toEqual({...lease, bodyId: first, kind: "edge", id: "e0"});
    expect(kernelDisplayPickV2(view, a, "face", 1, lease)).toBeUndefined();
    expect(kernelDisplayPickV2(view, a, "face", 0.5, lease)).toBeUndefined();
    expect(kernelDisplayPickV2(view, {...a}, "face", 0, lease)).toBeUndefined();
    const other = projectKernelReadReplyV2(reply(entry(first)), lease)!;
    expect(kernelDisplayPickV2(view, other.caches[0], "face", 0, lease)).toBeUndefined();
    expect(kernelDisplayPickV2(view, a, "face", 0, {...lease, revision: 14})).toBeUndefined();
    expect(kernelDisplayPickV2(view, a, "face", 0, {...lease, documentId: "reopened"})).toBeUndefined();
  });

  it("promotes no unavailable sidecar into a cache and preserves ready siblings", () => {
    const view = projectKernelReadReplyV2(reply(entry(first),
      entry("missing-display", {kind:"body", status:"unavailable", code:"tessellationRejected", message:"outside display budget"}),
      entry("curve1", {kind:"curve", status:"unavailable", code:"curveDisplayUnsupported"})), lease)!;
    expect(view.caches.map(cache => cache.bodyId)).toEqual([first]);
    expect(view.unavailable).toEqual([
      {entityId:"missing-display", kind:"body", code:"tessellationRejected", message:"outside display budget"},
      {entityId:"curve1", kind:"curve", code:"curveDisplayUnsupported"},
    ]);
    expect(Object.isFrozen(view.unavailable[0])).toBe(true);
    expect(projectKernelReadReplyV2(reply(), lease)?.caches).toEqual([]);
  });

  it.each([
    null, {ok:false, protocolVersion:2}, {...reply(), protocolVersion:1}, {...reply(), revision:14},
    {...reply(), revision:2**53}, {...reply(), revision:"13"}, {...reply(), documentId:"different"},
    {...reply(), result:{op:"execute", views:[], undoDepth:2, redoDepth:1}},
    {...reply(), result:{op:"read", views:[], undoDepth:-1, redoDepth:1}},
    {...reply(), result:{op:"read", views:null, undoDepth:2, redoDepth:1}},
  ])("rejects malformed, failure, or stale top-level reply %j", value => {
    expect(projectKernelReadReplyV2(value, lease)).toBeUndefined();
  });

  it.each([
    entry(2**53), entry(""), entry(first, null), entry(first, {kind:"curve", status:"ready"}),
    entry(first, {...ready(), positions:[[Infinity,0,0], [1,0,0], [0,1,0]]}),
    entry(first, {...ready(), normals:[[0,0,1], [0,0,1], [0,NaN,1]]}),
    entry(first, {...ready(), positions:[[0,0,0], [1,0,0], new Array(3)]}),
    entry(first, {...ready(), placement:{...placement, origin:{x:null, y:0, z:0}}}),
    entry(first, {...ready(), indices:[0, 1, 3]}),
    entry(first, {...ready(), indices:[0, 1, 1.5]}),
    entry(first, {...ready(), edges:[[0,0,0]]}),
    entry(first, {...ready(), triangleFaceIds:[2**53]}),
    entry(first, {...ready(), edgeSegmentIds:[null, "e0"]}),
    entry(first, {kind:"body", status:"unavailable"}),
  ])("rejects the entire malformed snapshot instead of publishing a misleading partial render %j", value => {
    expect(projectKernelReadReplyV2(reply(entry(second), value), lease)).toBeUndefined();
  });

  it("rejects duplicate ready or unavailable entity IDs", () => {
    expect(projectKernelReadReplyV2(reply(entry(first), entry(first)), lease)).toBeUndefined();
    expect(projectKernelReadReplyV2(reply(entry(first), entry(first, {
      kind:"body", status:"unavailable", code:"tessellationRejected",
    })), lease)).toBeUndefined();
  });

  it("accepts the largest safe native revision, but not rounded or fractional revision values", () => {
    const max = {...lease, revision:Number.MAX_SAFE_INTEGER};
    expect(projectKernelReadReplyV2({...reply(), ...max}, max)?.revision).toBe(Number.MAX_SAFE_INTEGER);
    const overflow = {...lease, revision:Number.MAX_SAFE_INTEGER + 1};
    expect(projectKernelReadReplyV2({...reply(), ...overflow}, overflow)).toBeUndefined();
    const fractional = {...lease, revision:13.125};
    expect(projectKernelReadReplyV2({...reply(), ...fractional}, fractional)).toBeUndefined();
  });
});
