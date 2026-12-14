import { LineSegments } from "three";
import { expect, it, vi } from "vitest";
import { buildDraftingGroup } from "./drafting";

it.each([Math.PI / 4, -Math.PI / 4])("connects the second witness line through its projected arrow at %s", angle => {
  vi.stubGlobal("document", { createElement: () => ({ getContext: () => ({
    fillText() {}, measureText: () => ({ width: 64 }),
  }) }) });
  try {
    const group = buildDraftingGroup([{
      id: "test", kind: "dim_rotated", p1: {x:0,y:0,z:2}, p2: {x:10,y:0,z:2}, angle, gap: 1,
    }]).children[0];
    const lines = group.children.find(node => node instanceof LineSegments) as LineSegments;
    const pos = lines.geometry.getAttribute("position");
    // Second extension spans p2 and the end of the dimension line, with overhang.
    const start = pos.getX(2);
    const end = pos.getX(3);
    for (const x of [10, pos.getX(5)]) expect((x - start) * (x - end)).toBeLessThan(0);
  } finally {
    vi.unstubAllGlobals();
  }
});
