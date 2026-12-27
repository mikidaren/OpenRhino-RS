import { describe, expect, it, vi } from "vitest";
import {
  createExactFaceCommandToolV2,
  isExactFaceCommandV2,
  type ExactFaceCommandPortsV2,
} from "./exactFaceCommandToolV2";
import type { ExactSolidFeatureHitV2 } from "./exactSolidBatchToolV2";
import type { KernelRenderCacheV2 } from "./kernelReadProjectionV2";

const lease = (revision = 1) => ({ documentId: "doc-1", revision });

function makeFaceHit(bodyId = "b1", faceId = "f1"): ExactSolidFeatureHitV2 {
  return {
    intent: "subObject",
    pick: {
      documentId: "doc-1",
      revision: 1,
      bodyId,
      kind: "face",
      id: faceId,
    },
  };
}

function makeBodyHit(bodyId = "s1"): ExactSolidFeatureHitV2 {
  return {
    intent: "body",
    pick: {
      documentId: "doc-1",
      revision: 1,
      bodyId,
      kind: "face",
      id: "f0",
    },
  };
}

function makeBoxCache(bodyId = "b1", size = 2): KernelRenderCacheV2 {
  return {
    bodyId,
    placement: {
      origin: { x: 0, y: 0, z: 0 },
      x_axis: { x: 1, y: 0, z: 0 },
      y_axis: { x: 0, y: 1, z: 0 },
      normal: { x: 0, y: 0, z: 1 },
    },
    positions: [
      [0, 0, size],
      [size, 0, size],
      [size, size, size],
      [0, size, size],
    ],
    normals: [
      [0, 0, 1],
      [0, 0, 1],
      [0, 0, 1],
      [0, 0, 1],
    ],
    indices: [0, 1, 2, 0, 2, 3],
    triangleFaceIds: ["f1", "f1"],
    edges: [],
    edgeSegmentIds: [],
  };
}

function makeSheetCache(bodyId = "s1"): KernelRenderCacheV2 & { planarSheet: true } {
  return {
    ...makeBoxCache(bodyId, 4),
    triangleFaceIds: ["f0", "f0"],
    planarSheet: true,
  };
}

function setup(opts?: {
  selected?: ExactSolidFeatureHitV2[];
  authored?: boolean;
  layer?: string | null;
  caches?: Record<string, KernelRenderCacheV2>;
}) {
  let rev = 1;
  let seq = 0;
  let curSel = opts?.selected ?? [];
  const modes: Array<"body" | "face" | "adjust" | undefined> = [];
  const reports: Array<{ level: string; message: string }> = [];
  const execute = vi.fn(async (_l, _cmd) => {
    rev++;
    return { kind: "published" };
  });
  const caches = opts?.caches ?? { b1: makeBoxCache("b1", 2), s1: makeSheetCache("s1") };
  const ports: ExactFaceCommandPortsV2 = {
    current: () => lease(rev),
    selected: () => curSel,
    owns: () => true,
    publish: (hits) => {
      curSel = [...hits];
      return true;
    },
    readCache: (id) => caches[id],
    readFaceFrame: () => ({ center: [1, 1, 2], normal: [0, 0, 1], tangent: [1, 0, 0] }),
    readLayerFor: () => ({
      authored: opts?.authored ?? false,
      layer: opts?.layer ?? null,
    }),
    retainSelection: () => vi.fn(),
    execute,
    mode: (p) => modes.push(p),
    report: (level, message) => reports.push({ level, message }),
    mintId: (prefix) => `${prefix}-${++seq}`,
    mintObjectId: () => `00000000-0000-4000-8000-00000000000${++seq}`,
  };
  const tool = createExactFaceCommandToolV2(ports);
  return { tool, execute, modes, reports, setRev: (r: number) => { rev = r; } };
}

const flush = () => new Promise((r) => setTimeout(r, 0));

describe("exactFaceCommandToolV2", () => {
  it("recognizes all 6 Wave 2 face commands", () => {
    for (const name of ["Inset", "ExtractSrf", "MoveFace", "RotateFace", "OffsetSrf", "ExtrudeSrf"]) {
      expect(isExactFaceCommandV2(name)).toBe(true);
    }
    expect(isExactFaceCommandV2("FilletEdge")).toBe(false);
    expect(isExactFaceCommandV2("Box")).toBe(false);
  });

  it("Inset runs with pre-selected face and inline distance or Enter default", async () => {
    const { tool, execute } = setup({ selected: [makeFaceHit("b1", "f1")] });
    expect(tool.start("Inset", "300mm", "m")).toBe(true);
    await flush();
    expect(execute).toHaveBeenCalledWith(lease(1), {
      type: "inset_face",
      target: { body: "b1", face: "f1" },
      distance: 0.3,
      new_face: "inset-1",
    });

    const d = setup({ selected: [makeFaceHit("b1", "f1")] });
    d.tool.start("Inset", "", "m");
    expect(d.tool.active()).toBe(true);
    d.tool.text("");
    await flush();
    expect(d.execute).toHaveBeenCalledWith(lease(1), {
      type: "inset_face",
      target: { body: "b1", face: "f1" },
      distance: 0.2,
      new_face: "inset-1",
    });
  });

  it("Inset clamps oversized distance smoothly instead of refusing", async () => {
    const { tool, execute, reports } = setup({ selected: [makeFaceHit("b1", "f1")] });
    tool.start("Inset", "5", "m");
    await flush();
    const sent = execute.mock.calls[0]?.[1] as { distance: number };
    expect(sent.distance).toBeGreaterThan(0);
    expect(sent.distance).toBeLessThan(1);
    expect(reports.some((r) => r.message.includes("clamped smoothly"))).toBe(true);
  });

  it("ExtractSrf executes immediately for pre-selected faces and omits layer when unauthored", async () => {
    const { tool, execute } = setup({ selected: [makeFaceHit("b1", "f1"), makeFaceHit("b1", "f2")] });
    tool.start("ExtractSrf", "", "m");
    await flush();
    expect(execute).toHaveBeenCalledTimes(2);
    expect(execute).toHaveBeenNthCalledWith(1, lease(1), {
      type: "extract_subobject",
      source: { kind: "face", body: "b1", face: "f1" },
      output_id: "sheet-1",
      world_displacement: { x: 0, y: 0, z: 0 },
    });
    expect(execute).toHaveBeenNthCalledWith(2, lease(2), {
      type: "extract_subobject",
      source: { kind: "face", body: "b1", face: "f2" },
      output_id: "sheet-2",
      world_displacement: { x: 0, y: 0, z: 0 },
    });
  });

  it("ExtractSrf attaches layer and object_id when authored", async () => {
    const { tool, execute } = setup({
      selected: [makeFaceHit("b1", "f1")],
      authored: true,
      layer: "layer-uuid",
    });
    tool.start("ExtractSrf", "", "m");
    await flush();
    expect(execute).toHaveBeenCalledWith(lease(1), {
      type: "extract_subobject",
      source: { kind: "face", body: "b1", face: "f1" },
      output_id: "sheet-1",
      world_displacement: { x: 0, y: 0, z: 0 },
      layer: "layer-uuid",
      object_id: "00000000-0000-4000-8000-000000000002",
    });
  });

  it("MoveFace sends push_pull for scalar distance and transform_subobject for 3D vector", async () => {
    const a = setup({ selected: [makeFaceHit("b1", "f1")] });
    a.tool.start("MoveFace", "-0.5", "m");
    await flush();
    expect(a.execute).toHaveBeenCalledWith(lease(1), {
      type: "push_pull",
      target: { body: "b1", face: "f1" },
      signed_distance: -0.5,
    });

    const b = setup({ selected: [makeFaceHit("b1", "f1")] });
    b.tool.start("MoveFace", "1,0,2", "m");
    await flush();
    expect(b.execute).toHaveBeenCalledWith(lease(1), {
      type: "transform_subobject",
      target: { kind: "face", body: "b1", face: "f1" },
      transform: { kind: "move", world_displacement: { x: 1, y: 0, z: 2 } },
    });
  });

  it("RotateFace uses face centroid and tangent by default and supports Axis override", async () => {
    const { tool, execute } = setup({ selected: [makeFaceHit("b1", "f1")] });
    tool.start("RotateFace", "30 Axis=Z", "m");
    await flush();
    expect(execute).toHaveBeenCalledWith(lease(1), {
      type: "transform_subobject",
      target: { kind: "face", body: "b1", face: "f1" },
      transform: {
        kind: "rotate_angle",
        world_pivot: { x: 1, y: 1, z: 2 },
        world_axis: { x: 0, y: 0, z: 1 },
        radians: Math.PI / 6,
      },
    });
  });

  it("OffsetSrf routes face, open sheet, and closed solid appropriately", async () => {
    const face = setup({ selected: [makeFaceHit("b1", "f1")] });
    face.tool.start("OffsetSrf", "0.25", "m");
    await flush();
    expect(face.execute).toHaveBeenCalledWith(lease(1), {
      type: "offset_face",
      target: { body: "b1", face: "f1" },
      signed_distance: 0.25,
    });

    const sheet = setup({ selected: [makeBodyHit("s1")] });
    sheet.tool.start("OffsetSrf", "0.5 Solid=Yes", "m");
    await flush();
    expect(sheet.execute).toHaveBeenCalledWith(lease(1), {
      type: "extrude_sources_batch",
      world_displacement: { x: 0, y: 0, z: 0.5 },
      layer: null,
      sources: [{ source: { kind: "sheet", body: "s1" }, entity_id: "body-1", object_id: null }],
    });

    const sheetOpen = setup({ selected: [makeBodyHit("s1")] });
    sheetOpen.tool.start("OffsetSrf", "0.5", "m");
    await flush();
    expect(sheetOpen.execute).toHaveBeenCalledWith(lease(1), {
      type: "extract_subobject",
      source: { kind: "face", body: "s1", face: "f0" },
      output_id: "sheet-1",
      world_displacement: { x: 0, y: 0, z: 0.5 },
    });

    const solid = setup({ selected: [makeBodyHit("b1")] });
    solid.tool.start("OffsetSrf", "0.2", "m");
    await flush();
    expect(solid.execute).toHaveBeenCalledWith(lease(1), {
      type: "offset_solid",
      body: "b1",
      signed_distance: 0.2,
    });
  });

  it("ExtrudeSrf routes planar sheet to extrude_sources_batch and face to push_pull_with_mode", async () => {
    const sheet = setup({ selected: [makeBodyHit("s1")] });
    sheet.tool.start("ExtrudeSrf", "2", "m");
    await flush();
    expect(sheet.execute).toHaveBeenCalledWith(lease(1), {
      type: "extrude_sources_batch",
      world_displacement: { x: 0, y: 0, z: 2 },
      layer: null,
      sources: [{ source: { kind: "sheet", body: "s1" }, entity_id: "body-1", object_id: null }],
    });

    const face = setup({ selected: [makeFaceHit("b1", "f1")] });
    face.tool.start("ExtrudeSrf", "1.5", "m");
    await flush();
    expect(face.execute).toHaveBeenCalledWith(lease(1), {
      type: "push_pull_with_mode",
      target: { body: "b1", face: "f1" },
      signed_distance: 1.5,
      mode: "extrude",
    });
  });

  it("supports post-selection flow and cancels cleanly on stale lease", async () => {
    const { tool, execute, setRev, reports } = setup({ selected: [] });
    tool.start("Inset", "", "m");
    expect(tool.picking()).toBe(true);
    expect(tool.wantsFaces()).toBe(true);

    tool.pick([makeFaceHit("b1", "f1")], "add");
    expect(tool.finish()).toBe(true); // enters adjust phase
    expect(tool.picking()).toBe(false);
    tool.text("0.4");
    await flush();
    expect(execute).toHaveBeenCalledWith(lease(1), expect.objectContaining({ type: "inset_face", distance: 0.4 }));

    const stale = setup({ selected: [] });
    stale.tool.start("Inset", "", "m");
    setRev(99);
    stale.setRev(99);
    expect(stale.tool.finish()).toBe(true);
    expect(stale.tool.active()).toBe(false);
    expect(stale.reports.some((r) => r.message.includes("document changed"))).toBe(true);
    expect(reports.length).toBeGreaterThan(0);
  });

  it("gives friendly prompt on invalid input without throwing", () => {
    const { tool, execute, reports } = setup({ selected: [makeFaceHit("b1", "f1")] });
    expect(tool.start("MoveFace", "0", "m")).toBe(true);
    expect(execute).not.toHaveBeenCalled();
    expect(reports[0]?.message).toContain("nonzero");
  });
});
