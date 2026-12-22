import { describe, expect, it } from "vitest";
import { prepareEdgeSrfV2 } from "./edgeSrfCommandV2";
import type { EditHit } from "./orderedExactEditV2";
const curve = (id: string, owns = () => true): EditHit => ({ kind: "curve", id, owns });
describe("EdgeSrf boundary authority", () => {
  it("passes only the selected exact references in order; it never serializes viewport geometry", () => {
    const source = [curve("r3"), curve("r1"), curve("r2")];
    const msg = prepareEdgeSrfV2("surface", source);
    source.pop();
    expect(msg).toEqual({ type: "edge_srf", id: "surface", boundaries: ["r3", "r1", "r2"] });
  });
  it("reruns every proof at commit so a formerly previewable surface cannot use a revoked curve", () => {
    let visible = true;
    const curves = [curve("a"), curve("b", () => visible)];
    expect(prepareEdgeSrfV2("surface", curves).boundaries.length).toBe(2);
    visible = false;
    expect(() => prepareEdgeSrfV2("surface", curves)).toThrow(/live/);
  });
  it("consumes invalid curve sets without manufacturing a sheet", () => {
    for (const set of [[curve("a")], [curve("a"), curve("a")], [curve("a"), { ...curve("b"), kind: "body" as const }],
      [curve("a"), curve("b"), curve("c"), curve("d"), curve("e")]]) {
      expect(() => prepareEdgeSrfV2("s", set)).toThrow(/EdgeSrf/);
    }
  });
});
