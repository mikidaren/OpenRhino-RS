import { expect, it, vi } from "vitest";
import { stripMtextFormatting } from "../cad/tomoCad";
import { buildDraftingGroup } from "./drafting";

it("draws imported MTEXT paragraphs on distinct baselines without shrinking the letters", () => {
  const fillText = vi.fn();
  const scale = vi.fn();
  const canvases: {width?: number; height?: number}[] = [];
  const ctx = { fillText, scale, measureText: (s: string) => ({ width: s.length * 64 }) };
  vi.stubGlobal("document", { createElement: () => {
    const canvas = { getContext: () => ctx, width: 0, height: 0 };
    canvases.push(canvas);
    return canvas;
  } });
  try {
    const draw = (value: string) => buildDraftingGroup([{
      kind: "text", id: "note", insertion: { x: 0, y: 0, z: 0 }, height: 1, value,
    }]).children[0].children[0].scale;
    const single = draw("入口");
    fillText.mockClear();
    const multi = draw(stripMtextFormatting("入口\\P\\P一层"));
    expect(fillText.mock.calls.map(([line]) => line)).toEqual(["入口", "一层"]);
    expect(fillText.mock.calls[1][2] - fillText.mock.calls[0][2]).toBeGreaterThanOrEqual(128);
    expect(multi.x).toBeCloseTo(single.x);
    expect(multi.y).toBeGreaterThan(single.y);
    const longNote = draw(Array(128).fill("入口").join("\n"));
    expect(canvases[canvases.length - 1]?.height ?? Infinity).toBeLessThanOrEqual(2048);
    expect(scale).toHaveBeenCalledOnce();
    expect(longNote.y).toBeCloseTo(1 + 127 * .8);
  } finally {
    vi.unstubAllGlobals();
  }
});
