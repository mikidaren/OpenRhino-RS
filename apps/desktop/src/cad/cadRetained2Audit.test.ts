import { describe, expect, it } from "vitest";
import { pruneRetainedDxfReference } from "./retainedDxfPrune";
import { planRetainedDxfLines } from "./retainedDxfLines";
import type { DxfLineReference } from "./retainedDxfLineGraph";

describe("cad retained DXF audit", () => {
  it("pruneRetainedDxfReference rejects cyclic definitions instead of overflowing the stack", () => {
    const cyclic = {
      schema: "tomo.dxf-line-reference/1",
      unit: "m",
      includeLayers: null,
      layers: [{ name: "0", color: [255, 255, 255], hidden: false, frozen: false, locked: false }],
      definitions: [
        {
          name: "LOOP",
          strokes: [],
          children: [{ sourceOrdinal: 0, definition: 0, layer: 0, affine: [1, 0, 0, 1, 0, 0, 1, 0] }],
        },
      ],
      placements: [{ sourceOrdinal: 0, definition: 0, layer: 0, affine: [1, 0, 0, 1, 0, 0, 1, 0] }],
    } as unknown as DxfLineReference;
    expect(() => pruneRetainedDxfReference(cyclic)).toThrow(/Cyclic/);
  });

  it("planRetainedDxfLines rejects non-string source cleanly", () => {
    expect(() => planRetainedDxfLines(null as unknown as string)).toThrow(/limit/);
  });
});
