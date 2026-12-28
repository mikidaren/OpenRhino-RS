import { expect, it } from "vitest";
import { finishGain } from "./detailSettings";
import { liveDetailGains } from "./liveDetail";
import { textures } from "./textures";

it("uploads the complete slider range without changing adjacent finish slots", () => {
  const tile = textures[3];
  const gain = finishGain(tile);
  const saved = gain.clone();
  const initial = liveDetailGains();
  try {
    gain.x = 2;
    gain.y = 0;
    const next = liveDetailGains();
    const offset = tile.slot * 4;
    expect([...next.slice(offset, offset + 4)]).toEqual([200, 0, Math.round(tile.roughness * 100), 0]);
    initial.set([200, 0], offset);
    expect(next).toEqual(initial);
  } finally {
    gain.copy(saved);
  }
});
