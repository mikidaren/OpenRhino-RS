import { describe, expect, it } from "vitest";
import { buildCatalog } from "../core/blueprint/catalog";
import { OFFICIAL_PLUGINS } from "../plugins/officialPlugins";
import { loadResearchRibbonProvenance, resolveResearchRibbonProvenance } from "../plugins/researchRibbonProvenance";
import { GH_RIBBON_TABS, buildGhRibbon } from "./ghRibbonCatalog";

describe("Grasshopper ribbon ownership", () => {
  it("uses real official manifests; assigns every registered node to exactly one ribbon tab", async () => {
    const catalog = buildCatalog();
    const groups = await loadResearchRibbonProvenance();
    const ribbon = buildGhRibbon(catalog, groups);
    const actual = ribbon.Research.map(group => ({
      id: group.id,
      kinds: group.specs.map(spec => spec.kind).sort(),
    }));
    const expected = await Promise.all(OFFICIAL_PLUGINS.map(async ({ id, load }) => ({
      id,
      kinds: (await load()).manifest.nodes?.slice().sort(),
    })));
    const seen = new Set<string>();
    expect(actual).toEqual(expected.map(group => ({ ...group,
      kinds: group.kinds?.filter(kind => !seen.has(kind) && !!seen.add(kind)),
    })));
    const all = GH_RIBBON_TABS.flatMap(tab => ribbon[tab.id].flatMap(group => group.specs.map(spec => spec.kind)));
    expect(all.sort()).toEqual(catalog.map(spec => spec.kind).sort());
    expect(ribbon.Curve.flatMap(group => group.specs).map(spec => spec.kind)).toContain("curve.line");
    expect(ribbon.Solid.flatMap(group => group.specs).map(spec => spec.kind)).toContain("solid.box");
    expect(ribbon.Solid.find(group => group.id === "brep")?.specs.map(spec=>spec.kind)).toEqual(
      expect.arrayContaining(["brep.deconstruct_topology","brep.select_edges","solid.fillet_edges_exact","solid.shell_openings_exact"]));
    expect(ribbon.Sets.find(group=>group.id==="tree")?.zh).toBe("数据树");
    expect(ribbon.Sets.find(group=>group.id==="tree")?.specs.map(spec=>spec.kind)).toContain("tree.graft_points");
    expect(ribbon.Params.flatMap(group => group.specs).map(spec => spec.category)).toEqual(
      expect.arrayContaining(["Input", "Output", "Flow", "Event"]));
    expect(ribbon.Vector.flatMap(group => group.specs.map(spec => spec.kind))).toEqual(
      expect.arrayContaining(["vector.between_points", "plane.construct", "math.make_vec3", "vector.display"]));
    expect(ribbon.Physics.flatMap(group => group.specs.map(spec => spec.kind))).toEqual(
      expect.arrayContaining(["physics.solve", "physics.hinge", "physics.sphere_collision"]));
    expect(ribbon.Transform.find(group => group.id === "array")?.specs.map(spec => spec.kind)).toContain("transform.rectangular_array");
    expect(ribbon.Surface.flatMap(group => group.specs).every(spec => /^(nurbs|panel)\./.test(spec.kind))).toBe(true);
  });

  it("never admits a manifest kind absent from the live catalog or a matching prefix", async () => {
    const group = await loadResearchRibbonProvenance();
    const catalog = buildCatalog();
    const source = catalog.find(spec => spec.kind === "math.una_reach_gravity")!;
    const ribbon = buildGhRibbon([{ ...source, kind: "math.una_unknown" }, source], group);
    expect(ribbon.Research.flatMap(entry => entry.specs).map(spec => spec.kind)).toEqual([source.kind]);
    expect(ribbon.Maths.flatMap(entry => entry.specs).map(spec => spec.kind)).toEqual(["math.una_unknown"]);
  });

  it("rejects foreign IDs and custom masquerades; shared nodes keep one official slot", async () => {
    const entry = (id: string, manifest: { id: string; kind: "official" | "custom" }) => ({
      id, load: async () => ({ manifest: { ...manifest, name: id, version: "1", nodes: ["math.example"] } }),
    });
    await expect(resolveResearchRibbonProvenance([entry("official", { id: "elsewhere", kind: "official" })])).rejects.toThrow();
    await expect(resolveResearchRibbonProvenance([entry("official", { id: "official", kind: "custom" })])).rejects.toThrow();
    await expect(resolveResearchRibbonProvenance([
      entry("first", { id: "first", kind: "official" }),
      entry("second", { id: "second", kind: "official" }),
    ])).resolves.toMatchObject([
      { id: "first", kinds: ["math.example"] }, { id: "second", kinds: [] },
    ]);
  });
});
