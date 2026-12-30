import { describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { Comparison } from "./Comparison";
import { Presentation } from "./Presentation";
import { regionPixels } from "./Region";
import type { StillRecord } from "./history";

describe("render panels 2 audit", () => {
  it("Comparison renders null safely for empty frame list without throwing", () => {
    const html = renderToStaticMarkup(
      <Comparison frames={[]} zh={false} close={vi.fn()} report={vi.fn()} />,
    );
    expect(html).toBe("");
  });

  it("Comparison handles non-finite EV and mismatched matrix lengths without crashing", () => {
    const makeFrame = (id: number, matrix: number[], ev: number): StillRecord => ({
      id,
      style: 0,
      sky: "Clear",
      format: "16:9",
      revision: 1,
      matrix,
      camera: { ev } as StillRecord["camera"],
      png: new Blob(["png"], { type: "image/png" }),
    } as StillRecord);
    const html = renderToStaticMarkup(
      <Comparison
        frames={[makeFrame(1, [1, 0], Number.NaN), makeFrame(2, [1, 0, 0], 1.5)]}
        zh={false}
        close={vi.fn()}
        report={vi.fn()}
      />,
    );
    expect(html).toContain("EV –");
    expect(html).toContain("Different cameras or frames");
    expect(html).toContain('type="button"');
  });

  it("Presentation renders explicit button types and disables export without studio", () => {
    const html = renderToStaticMarkup(
      <Presentation
        settings={{} as Parameters<typeof Presentation>[0]["settings"]}
        studio={undefined}
        width={640}
        zh={false}
        report={vi.fn()}
      />,
    );
    expect(html).toContain('type="button"');
    expect(html).toContain("disabled");
  });

  it("regionPixels rejects non-finite dimensions", () => {
    expect(regionPixels({ x: 0, y: 0, w: 0.5, h: 0.5 }, 0, 100)).toEqual({ x: 0, y: 0, w: 0, h: 0 });
    expect(regionPixels({ x: Number.NaN, y: 0, w: 0.5, h: 0.5 }, 100, 100)).toEqual({ x: 0, y: 0, w: 0, h: 0 });
  });
});
