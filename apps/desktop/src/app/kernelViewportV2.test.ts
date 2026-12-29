import { DoubleSide, LineBasicMaterial, MeshBasicMaterial, Raycaster, Vector3 } from "three";
import { describe, expect, it } from "vitest";
import { projectKernelReadReplyV2 } from "./kernelReadProjectionV2";
import { exactEditV2Command } from "./exactEditV2";

import { bindKernelViewportV2, buildKernelViewportResidentV2 } from "./kernelViewportV2";

const doc = {documentId: "open-1", revision: 4};
const origin = {x: 40_000_000, y: 5_000_000, z: -20_000_000};
const display = {
  kind: "body", status: "ready",
  placement: {
    origin, x_axis: {x: 0, y: 1, z: 0}, y_axis: {x: 0, y: 0, z: 1}, normal: {x: 1, y: 0, z: 0},
  },
  positions: [[0,0,0], [0.125,0,0], [0,0.125,0]], normals: [[0,0,1], [0,0,1], [0,0,1]],
  indices: [0,1,2], edges: [[0,0,0], [0.125,0,0], [0,0,0], [0,0.125,0]],
  triangleFaceIds: ["f1"], edgeSegmentIds: ["e1", "e2"],
};
function project(revision = doc.revision) {
  const lease = {...doc, revision};
  const view = projectKernelReadReplyV2({protocolVersion: 2, ok: true, ...lease,
    result: {op: "read", undoDepth: 2, redoDepth: 0, views: [
      {entityId: "body-a", display},
      {entityId: "body-b", display},
      {entityId: "unavailable-body", display: {kind: "body", status: "unavailable", code: "tessellationRejected"}},
    ]},
  }, lease);
  expect(view).toBeDefined();
  return view!;
}

describe("exact v2 viewport adapter", () => {
  it("preserves a minted picked face separately from the unchanged whole body intent",()=>{
    const original=project(),view={...original,caches:original.caches.map(cache=>({...cache,triangleFaceIds:["compatibility-first","actual-click"]}))};
    const binding=bindKernelViewportV2(view,()=>doc),[cache,other]=view.caches;
    const face=binding.resolve(cache,"face",1)!;
    const retained=binding.resolveBody(cache,undefined,face,"front")!;
    expect(retained.id).toBe("compatibility-first");
    expect(binding.bodyEditSelection(retained)?.targets).toEqual([{kind:"body",bodyId:cache.bodyId}]);
    expect(binding.faceEditSelection([retained])).toBeUndefined();
    expect(binding.projectionTarget(retained)).toEqual({face:"actual-click",pane:"front"});
    expect(binding.projectionTarget(binding.resolveBody(other,undefined,face)!)).toBeUndefined();
    expect(binding.projectionTarget(binding.resolveBody(cache)!)).toBeUndefined();
    expect(binding.projectionTarget(binding.resolveBody(cache,undefined,{...face})!)).toBeUndefined();
  });

  it("keeps a far rotated CAD body's local tessellation and raycasts the placed triangle and segment", () => {
    const view = project();
    const surfaceMaterial = new MeshBasicMaterial({side: DoubleSide});
    const wireMaterial = new LineBasicMaterial();
    const item = buildKernelViewportResidentV2(view.caches[0], surfaceMaterial, wireMaterial)!;
    expect(item.cache).toBe(view.caches[0]);
    expect([...item.surface.geometry.attributes.position.array]).toEqual([0,0,0, 0.125,0,0, 0,0.125,0]);
    expect([...item.surface.geometry.attributes.normal.array]).toEqual([0,0,1, 0,0,1, 0,0,1]);
    const {x,y,z} = origin;
    const ray = new Raycaster(new Vector3(x + 2, y + 0.01, z + 0.02), new Vector3(-1, 0, 0));
    expect(ray.intersectObject(item.surface)[0].faceIndex).toBe(0);
    ray.ray.origin.set(x + 2, y + 0.0625, z);
    ray.params.Line.threshold = 0.0001;
    expect(ray.intersectObject(item.wire)[0].index).toBe(0);
    expect(item.root.children).toEqual([item.surface, item.wire]);
    item.dispose();
    expect(item.root.children).toHaveLength(0);
    surfaceMaterial.dispose();
    wireMaterial.dispose();
  });

  it("qualifies matching face IDs by entity, uses edge ordinals, and excludes diagnostics", () => {
    const view = project();
    const binding = bindKernelViewportV2(view, () => doc);
    const faceA = binding.resolve(view.caches[0], "face", 0)!;
    const faceB = binding.resolve(view.caches[1], "face", 0)!;
    expect(faceA).toEqual({...doc, bodyId: "body-a", kind: "face", id: "f1"});
    expect(faceB).toEqual({...doc, bodyId: "body-b", kind: "face", id: "f1"});
    const edge = binding.resolve(view.caches[1], "edge", 1)!;
    expect(edge).toEqual({...doc, bodyId: "body-b", kind: "edge", id: "e2"});
    expect(binding.faceEditSelection([edge])).toBeUndefined();
    expect(binding.resolve(view.caches[0], "face", 1)).toBeUndefined();
    expect(binding.resolve({...view.caches[0], bodyId: "unavailable-body"}, "face", 0)).toBeUndefined();
    const selection = binding.faceEditSelection([faceB])!;
    expect(exactEditV2Command({kind: "pushPull", signedDistance: 0.5}, selection, binding.editAuthority()!))
      .toMatchObject({kind: "ready", command: {target: {body: "body-b", face: "f1"}}});
  });

  it("refuses stale, refurbished or fabricated receipts before issuing a selection", () => {
    let current: typeof doc | undefined = doc;
    const view = project();
    const binding = bindKernelViewportV2(view, () => current);
    const face = binding.resolve(view.caches[0], "face", 0)!;
    expect(binding.faceEditSelection([{...face}])).toBeUndefined();
    expect(binding.faceEditSelection([face, face])).toBeUndefined();
    const fresh = bindKernelViewportV2(project(), () => current);
    expect(fresh.faceEditSelection([face])).toBeUndefined();
    current = {...doc, revision: 5};
    expect(binding.resolve(view.caches[0], "face", 0)).toBeUndefined();
    expect(binding.faceEditSelection([face])).toBeUndefined();
    expect(binding.editAuthority()).toBeUndefined();
    current = {...doc, documentId: "open-2"};
    expect(binding.faceEditSelection([face])).toBeUndefined();
    current = undefined;
    expect(binding.editAuthority()).toBeUndefined();
  });
});
