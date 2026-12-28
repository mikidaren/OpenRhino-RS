import { describe, expect, it, vi } from "vitest";
import { MeshStandardMaterial, NoColorSpace, RepeatWrapping, Texture, TextureLoader } from "three";
import { bindDetail, detailUrl, shadeDetail } from "./surfaceDetail";
import { finishGain, tuneFinish, watchFinishDetail } from "./detailSettings";
import { textures } from "./textures";

describe("built-in finish detail", () => {
  it("links each preset by identity without matching imported filenames", () => {
    expect(new Set(textures.map(detailUrl)).size).toBe(12);
    for (const tile of textures)
      expect(detailUrl(tile)).toBe(import.meta.env.BASE_URL + "finishes/detail/" + tile.asset + ".webp");
    expect(detailUrl({ ...textures[0], id: "local" })).toBeUndefined();
  });
  it("shares linear maps and updates only the tuned preset", () => {
    const storage = { getItem: vi.fn(() => null), setItem: vi.fn(), removeItem: vi.fn() };
    vi.stubGlobal("localStorage", storage);
    const repaint = vi.fn();
    const stop = watchFinishDetail(repaint);
    const load = vi.spyOn(TextureLoader.prototype, "load").mockImplementation(() => new Texture());
    try {
      const surface = () => {
        const mat = new MeshStandardMaterial();
        bindDetail(mat, textures[0]);
        const uniforms: Record<string, { value: unknown }> = {};
        shadeDetail({ uniforms, fragmentShader: "" } as Parameters<typeof shadeDetail>[0], mat);
        return { mat, uniforms };
      };
      const a = surface(),
        b = surface();
      const map = a.uniforms.tomoDetail.value as Texture;
      expect(map).toBe(b.uniforms.tomoDetail.value);
      expect(map.colorSpace).toBe(NoColorSpace);
      expect(map.wrapS).toBe(RepeatWrapping);
      expect(load).toHaveBeenCalledTimes(1);
      tuneFinish(textures[0], 0.25, 0.6);
      expect(repaint).toHaveBeenCalledTimes(1);
      expect(storage.setItem).toHaveBeenCalledWith(expect.stringContaining(textures[0].id), "[0.25,0.6]");
      expect(a.uniforms.tomoDetailGain.value).toMatchObject({ x: 0.25, y: 0.6, z: textures[0].roughness });
      expect(b.uniforms.tomoDetailGain.value).toBe(a.uniforms.tomoDetailGain.value);
      bindDetail(a.mat, textures[1]);
      expect(a.uniforms.tomoDetail.value).not.toBe(map);
      expect(a.uniforms.tomoDetailGain.value).toMatchObject({ x: 1, y: 1 });
      expect(b.uniforms.tomoDetailGain.value).toMatchObject({ x: 0.25, y: 0.6 });
      bindDetail(a.mat, { ...textures[0], id: "local" });
      expect(a.uniforms.tomoDetail.value).toBeNull();
      expect(a.uniforms.tomoDetailGain.value).toMatchObject({ x: 0, y: 0 });
      expect(finishGain(textures[1])).toMatchObject({ x: 1, y: 1 });
      stop();
      tuneFinish(textures[0], 1, 1);
      expect(repaint).toHaveBeenCalledTimes(1);
      expect(storage.removeItem).toHaveBeenCalledWith(expect.stringContaining(textures[0].id));
    } finally {
      stop();
      vi.unstubAllGlobals();
      load.mockRestore();
    }
  });
});
