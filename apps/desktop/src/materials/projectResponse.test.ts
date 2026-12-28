import { expect, it, vi } from "vitest";
import type { KernelReadProjectionV2 } from "../app/kernelReadProjectionV2";
import { Workspace } from "../tomoAsset/workspace";
import { unpack, pack } from "../tomoAsset/archive";
import { finishGain, tuneFinish } from "./detailSettings";
import { textures, placeFinish } from "./textures";

it("retains a single shared response for direct and placed finishes without changing another device's preferences", async () => {
  const local = new Map<string, string>();
  vi.stubGlobal("localStorage", {
    getItem: (id: string) => local.get(id),
    setItem: (id: string, value: string) => local.set(id, value),
    removeItem: (id: string) => local.delete(id),
  });
  const tile = textures[3];
  const materials = [{ render_material_id: tile.id }];
  const w = new Workspace(
    () => 0,
    () => ({ documentGraph: { status: "ready", materials } }) as unknown as KernelReadProjectionV2,
  );
  try {
    w.restore();
    const uniform = finishGain(tile);
    const stamp = w.editNumber;
    tuneFinish(tile, 1.85, 0);
    expect(w.editNumber).toBeGreaterThan(stamp);
    const direct = await unpack(w.resources("wall")!);
    expect(direct.assets.responses).toEqual([{ source: tile.id, normal: 1.85, variation: 0 }]);
    const placement = placeFinish(tile.id, { width: 2, height: 1, origin: [0, 0], angle: 0 });
    materials.push({ render_material_id: placement });
    const { assets } = await unpack(w.resources("wall")!);
    expect(assets.responses).toEqual(direct.assets.responses);
    expect(assets.textures).toHaveLength(0);
    tuneFinish(tile, 0.2, 1.7);
    w.restore(assets);
    expect(finishGain(tile)).toBe(uniform);
    expect(uniform).toMatchObject({ x: 1.85, y: 0 });
    w.restore((await unpack(pack("old", [], new Map()))).assets);
    expect(uniform).toMatchObject({ x: 0.2, y: 1.7 });
    materials.length = 0;
    expect(w.resources("plain")).toBeUndefined();
  } finally {
    vi.unstubAllGlobals();
    w.restore();
  }
});
