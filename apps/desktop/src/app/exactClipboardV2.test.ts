import {describe, expect, it, vi} from "vitest";
import {createExactClipboardV2} from "./exactClipboardV2";
import {createExactInteractionSelectionV2} from "./exactInteractionSelectionV2";
import {bindKernelViewportV2} from "./kernelViewportV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";

const placement = {origin: {x: 0, y: 0, z: 0}, x_axis: {x: 1, y: 0, z: 0}, y_axis: {x: 0, y: 1, z: 0}, normal: {x: 0, y: 0, z: 1}};
const lease = {documentId: "doc-1", revision: 2};

function makeView(): KernelReadProjectionV2 {
  return {
    ...lease, undoDepth: 1, redoDepth: 0, unavailable: [],
    caches: [{
      bodyId: "body-1", placement,
      positions: [[0, 0, 0], [1, 0, 0], [0, 1, 0]],
      normals: [[0, 0, 1], [0, 0, 1], [0, 0, 1]],
      indices: [0, 1, 2],
      edges: [[0, 0, 0], [1, 0, 0]],
      triangleFaceIds: ["face-1"],
      edgeSegmentIds: ["edge-1"],
    }],
    curveCaches: [{
      entityId: "curve-1", representation: "line", placement,
      positions: [[0, 0, 0], [2, 0, 0]],
    }],
  };
}

describe("createExactClipboardV2", () => {
  it("copies, pastes, and duplicates exact selected bodies through copy_batch", async () => {
    const view = makeView();
    const binding = bindKernelViewportV2(view, () => lease);
    const picks = createExactInteractionSelectionV2();
    const execute = vi.fn(async () => ({kind: "published"}));
    const logs: [string, string][] = [];
    const clipboard = createExactClipboardV2(() => ({
      exactPicks: picks.get,
      viewV2: () => binding,
      readView: () => view,
      lease: () => lease,
      execute,
      log: (kind, msg) => logs.push([kind, msg]),
    }));

    expect(clipboard.copy()).toBe(false);
    expect(clipboard.paste()).toBe(false);
    expect(clipboard.duplicate()).toBe(false);

    const bodyPick = binding.resolveBody(view.caches[0]!)!;
    picks.body(view, {intent: "body", pick: bodyPick});

    expect(clipboard.copy()).toBe(true);
    expect(logs[logs.length - 1]?.[1]).toContain("1 exact object(s) copied");

    expect(clipboard.paste([5, 0, 0])).toBe(true);
    await Promise.resolve();
    expect(execute).toHaveBeenCalledTimes(1);
    expect(execute).toHaveBeenLastCalledWith(lease, expect.objectContaining({
      type: "copy_batch",
      transform: {kind: "move", world_displacement: {x: 5, y: 0, z: 0}},
      copies: [expect.objectContaining({source: {kind: "entity", id: "body-1"}})],
    }));

    expect(clipboard.duplicate([0, 3, 0])).toBe(true);
    await Promise.resolve();
    expect(execute).toHaveBeenCalledTimes(2);
    expect(execute).toHaveBeenLastCalledWith(lease, expect.objectContaining({
      type: "copy_batch",
      transform: {kind: "move", world_displacement: {x: 0, y: 3, z: 0}},
    }));
  });
});


it("rejects an entire copied selection when one source disappeared; never silently pastes a subset",()=>{
  const original=makeView();let current=original;
  const binding=bindKernelViewportV2(original,()=>lease),picks=createExactInteractionSelectionV2();
  const body=binding.resolveBody(original.caches[0]!)!;
  const curve={...lease,kind:"curve" as const,entityId:"curve-1"};binding.mintCurveAuthority(curve,()=>true);
  picks.marquee(original,{bodies:[body],curves:[curve]},"replace");
  const execute=vi.fn(async()=>({kind:"published"})),log=vi.fn();
  const clip=createExactClipboardV2(()=>({exactPicks:picks.get,viewV2:()=>binding,readView:()=>current,lease:()=>lease,execute,log}));
  expect(clip.copy()).toBe(true);
  current={...original,curveCaches:[]};
  expect(clip.paste()).toBe(false);expect(execute).not.toHaveBeenCalled();
  expect(log).toHaveBeenLastCalledWith("info",expect.stringContaining("Nothing was pasted"));
});
