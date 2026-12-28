import { expect, it } from "vitest";
import { detailPlan } from "./detailLayers";
import { finishGain } from "./detailSettings";
import { textures } from "./textures";

it("packs only used detail layers and freezes each job's gains", () => {
  const tiles = new Float32Array([0, 12, 3, 12, 13, 1].flatMap((layer) => [layer, 0, 0, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0]));
  const gain = finishGain(textures[2]);
  const saved = gain.clone();
  try {
    gain.set(0, 0, gain.z);
    const { images, settings } = detailPlan(tiles);
    gain.copy(saved);
    expect(images).toHaveLength(2);
    expect(images[0].url).toContain(textures[11].asset);
    expect(settings[0]).toBe(2);
    expect(settings[8]).toBe(0);
    expect(settings[44]).toBe(1);
    expect(detailPlan(tiles).images).toHaveLength(3);
  } finally {
    gain.copy(saved);
  }
});
