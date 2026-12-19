import { describe, expect, it } from "vitest";
import { buildCatalog } from "./catalog";

describe("Blueprint node catalogue versus exact preview support", () => {
  it("preserves stored Boolean and solid-edit types without advertising retired triangle approximations", () => {
    const catalog = new Map(buildCatalog().map(node => [node.kind, node]));
    for (const kind of [
      "solid.boolean_union", "solid.boolean_difference", "solid.boolean_intersection",
      "solid.slice_plane", "solid.fillet_edge", "solid.chamfer_edge", "solid.shell",
    ]) {
      const spec = catalog.get(kind);
      expect(spec, kind).toBeDefined();
      expect(spec!.description, kind).toMatch(/exact (?:Rust|Blueprint)/i);
      expect(spec!.description, kind).not.toMatch(/browser fallback|welded vertices|bounding-box|triangles/i);
    }
  });
});
