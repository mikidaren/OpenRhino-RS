import { describe, expect, it } from "vitest";
import { createExactBlueprintEvaluatorV2 } from "../core/blueprint/exactBlueprintBackendV2";
import { decodeExactMeasurementV2, prepareExactMeasurementV2 } from "../app/exactMeasurementV2";
import { buildCatalog, fv, iv, vecPin } from "../core/blueprint/catalog";
import {
  alignNodesPositions,
  computeFitTransform,
  createCommentGroupFromNodes,
  estimatedNodeHeight,
  NODE_WIDTH,
} from "../components/BlueprintCanvas";
import {
  TOMO_AI_TEMPLATES,
  TOMO_AI_TEMPLATE_CATEGORIES,
} from "../components/TomoAIPanel";
import type { BlueprintGraph, NodeInstance } from "../types/blueprint";

/* ------------------------------------------------------------------ */
/* Helpers                                                             */
/* ------------------------------------------------------------------ */

function bpNode(id: string, x: number, y: number): NodeInstance {
  return { id, kind: "solid.box", position: [x, y], params: {}, label: null };
}

/* ------------------------------------------------------------------ */
/* Catalog: 187-node parity                                            */
/* ------------------------------------------------------------------ */

describe("Q-14B catalog parity (187 nodes)", () => {
  const catalog = buildCatalog();
  const byKind = new Map(catalog.map((s) => [s.kind, s]));

  it("contains at least 187 nodes with no duplicate kinds", () => {
    expect(catalog.length).toBeGreaterThanOrEqual(187);
    const kinds = catalog.map((s) => s.kind);
    expect(new Set(kinds).size).toBe(kinds.length);
  });

  it("registers math.brep_mass_props (Math, pure) with geometry/density pins", () => {
    const spec = byKind.get("math.brep_mass_props");
    expect(spec).toBeDefined();
    expect(spec?.category).toBe("Math");
    expect(spec?.is_pure).toBe(true);
    expect(spec?.inputs.map((p) => p.id)).toEqual(["geometry", "density"]);
    expect(spec?.outputs.map((p) => p.id)).toEqual(
      expect.arrayContaining(["volume", "surface_area", "centroid", "center_of_mass", "mass"]),
    );
  });

  it("registers solid.brep_split_plane (Solid, pure) with origin/normal/cap and optional local frame pins", () => {
    const spec = byKind.get("solid.brep_split_plane");
    expect(spec).toBeDefined();
    expect(spec?.category).toBe("Solid");
    expect(spec?.is_pure).toBe(true);
    expect(spec?.inputs.map((p) => p.id)).toEqual(["geometry", "origin", "normal", "cap", "local_frame"]);
    expect(spec?.inputs.find((p) => p.id === "local_frame")).toMatchObject({
      pin_type: "Bool", default_value: { kind: "Bool", value: false },
    });
    expect(spec?.outputs.map((p) => p.id)).toEqual(["front", "back"]);
  });

  it("registers math.srf_curvature (Math, pure) with geometry/u/v pins", () => {
    const spec = byKind.get("math.srf_curvature");
    expect(spec).toBeDefined();
    expect(spec?.category).toBe("Math");
    expect(spec?.is_pure).toBe(true);
    expect(spec?.inputs.map((p) => p.id)).toEqual(["geometry", "u", "v"]);
    expect(spec?.outputs.map((p) => p.id)).toEqual(
      expect.arrayContaining(["point", "normal", "gaussian", "mean"]),
    );
  });

});

/* ------------------------------------------------------------------ */
/* math.brep_mass_props                                                */
/* ------------------------------------------------------------------ */

describe("exact measure and preserved Blueprint pin contracts", () => {
  it("uses a read-only certified box receipt at survey coordinates", () => {
    // Actual product WASM session response for Box 0.4 × 0.6 × 3 m
    // entered at its lower corner (500000.3,4500000.7,72.5), revision 1.
    const receipt = {documentId:"measure-c2",ok:true,protocolVersion:2,revision:1,
      result:{op:"execute",reply:{base_revision:1,revision:1,output:{kind:"mass_properties",
        value:{area:6.4799999999999995,volume:0.7200000000000001,
          centroid:{x:500000.5,y:4500001,z:74},bounds_min:{x:500000.3,y:4500000.7,z:72.5},
          bounds_max:{x:500000.7,y:4500001.3,z:75.5}}}}}};
    expect(receipt.result.reply.base_revision).toBe(receipt.result.reply.revision);
    const lease={documentId:receipt.documentId,revision:1};
    const prepared=prepareExactMeasurementV2(lease,{kind:"body",metric:"mass_properties",entityId:"sample"})!;
    const decoded=decodeExactMeasurementV2(prepared,receipt,lease);
    expect(decoded?.kind).toBe("body");
    if(decoded?.kind!=="body")throw Error("The certified measure receipt should decode");
    expect(decoded.value.volumeM3).toBeCloseTo(.72,9);
    expect(decoded.value.areaM2).toBeCloseTo(6.48,9);
    expect(decoded.value.centroidM).toEqual({x:500000.5,y:4500001,z:74});
    expect(decodeExactMeasurementV2(prepared,receipt,{...lease,revision:2})).toBeUndefined();
  });

  it("replays one analytic split node without substituting the legacy mesh splitter", async () => {
    const graph:BlueprintGraph={version:"1.0",name:"B-Rep Split",description:"",
      nodes:[{id:"src",kind:"solid.brep_split_plane",position:[0,0],params:{}}],
      wires:[]};
    const replay=JSON.parse(JSON.stringify(graph));
    expect(replay).toEqual(graph);
    const message="Blueprint node src: no declared exact geometry output front";
    const evaluator=createExactBlueprintEvaluatorV2({
      catalog:async()=>JSON.stringify({"solid.brep_split_plane":["front"]}),
      evaluate:async(input)=>{
        expect(JSON.parse(input)).toMatchObject({graph:replay,outputs:[{node:"src",port:"front"}]});
        return JSON.stringify({ok:false,error:{code:"blueprintRejected",message}});
      },
    });
    expect(await evaluator(replay)).toMatchObject({meshes:[],curves:[],exactBlueprint:{complete:false,pins:[]},
      diagnostics:[{severity:"error",message}]});
  });
});

describe("BlueprintCanvas comment groups", () => {
  it("wraps selected nodes in a padded frame containing them all", () => {
    const nodes = [bpNode("a", 100, 80), bpNode("b", 420, 260), bpNode("c", 900, 900)];
    const group = createCommentGroupFromNodes(nodes, ["a", "b"], "Facade");
    expect(group).not.toBeNull();
    expect(group?.label).toBe("Facade");
    expect(group?.nodeIds).toEqual(["a", "b"]);
    expect(group?.x).toBeLessThanOrEqual(100);
    expect(group?.y).toBeLessThanOrEqual(80);
    expect((group?.x ?? 0) + (group?.width ?? 0)).toBeGreaterThanOrEqual(420 + NODE_WIDTH);
    const maxBottom = 260 + estimatedNodeHeight(nodes[1] as NodeInstance);
    expect((group?.y ?? 0) + (group?.height ?? 0)).toBeGreaterThanOrEqual(maxBottom);
    expect(estimatedNodeHeight(nodes[0] as NodeInstance)).toBeGreaterThan(60);
  });

  it("accepts a Set of ids and returns null when nothing matches", () => {
    const nodes = [bpNode("a", 0, 0)];
    expect(createCommentGroupFromNodes(nodes, new Set(["a"]))?.nodeIds).toEqual(["a"]);
    expect(createCommentGroupFromNodes(nodes, [])).toBeNull();
    expect(createCommentGroupFromNodes(nodes, ["missing"])).toBeNull();
    expect(createCommentGroupFromNodes([], ["a"])).toBeNull();
  });
});

describe("BlueprintCanvas align tools", () => {
  it("Align Left sets every selected x to the minimum without mutating inputs", () => {
    const nodes = [bpNode("a", 300, 10), bpNode("b", 50, 90), bpNode("c", 700, 30)];
    const out = alignNodesPositions(nodes, ["a", "b", "c"], "left");
    expect(out.map((n) => n.position[0])).toEqual([50, 50, 50]);
    expect(out.map((n) => n.position[1])).toEqual([10, 90, 30]);
    expect(nodes[0]?.position[0]).toBe(300);
  });

  it("Align Top sets every selected y to the minimum", () => {
    const nodes = [bpNode("a", 10, 300), bpNode("b", 90, 40), bpNode("c", 30, 700)];
    const out = alignNodesPositions(nodes, new Set(["a", "b", "c"]), "top");
    expect(out.map((n) => n.position[1])).toEqual([40, 40, 40]);
    expect(out.map((n) => n.position[0])).toEqual([10, 90, 30]);
  });

  it("Distribute spaces three nodes evenly, keeping endpoints fixed", () => {
    const nodes = [bpNode("a", 0, 0), bpNode("b", 90, 0), bpNode("c", 600, 0)];
    const out = alignNodesPositions(nodes, ["a", "b", "c"], "distribute");
    expect(out.map((n) => n.position[0])).toEqual([0, 300, 600]);
    const v = alignNodesPositions(
      [bpNode("a", 0, 0), bpNode("b", 0, 90), bpNode("c", 0, 600)],
      ["a", "b", "c"],
      "distribute-v",
    );
    expect(v.map((n) => n.position[1])).toEqual([0, 300, 600]);
  });

  it("leaves unselected nodes untouched and no-ops for <2 selected or unknown modes", () => {
    const nodes = [bpNode("a", 0, 0), bpNode("b", 100, 100), bpNode("c", 200, 200)];
    const out = alignNodesPositions(nodes, ["a", "b"], "left");
    expect(out[2]?.position).toEqual([200, 200]);
    expect(alignNodesPositions(nodes, ["a"], "left").map((n) => n.position)).toEqual(
      nodes.map((n) => n.position),
    );
    expect(alignNodesPositions(nodes, ["a", "b", "c"], "bogus-mode").map((n) => n.position)).toEqual(
      nodes.map((n) => n.position),
    );
  });
});

describe("BlueprintCanvas computeFitTransform (F / Fit View)", () => {
  it("centers a single node in the viewport with a clamped zoom", () => {
    const fit = computeFitTransform([bpNode("a", 0, 0)], 800, 600);
    expect(fit.zoom).toBeGreaterThan(0);
    expect(fit.zoom).toBeLessThanOrEqual(1.05);
    expect(fit.scale).toBe(fit.zoom);
    expect(fit.panX).toBe(fit.x);
    // Node centre lands at the viewport centre.
    expect(fit.x + (NODE_WIDTH / 2) * fit.zoom).toBeCloseTo(400, 3);
  });

  it("zooms out further for a wider graph spread", () => {
    const tight = computeFitTransform([bpNode("a", 0, 0), bpNode("b", 300, 0)], 800, 600);
    const wide = computeFitTransform([bpNode("a", 0, 0), bpNode("b", 4000, 0)], 800, 600);
    expect(wide.zoom).toBeLessThan(tight.zoom);
    expect(wide.zoom).toBeGreaterThan(0);
  });

  it("falls back to the default home transform for an empty graph", () => {
    const fit = computeFitTransform([], 800, 600);
    expect(fit).toMatchObject({ x: 42, y: 34, zoom: 0.92 });
  });
});

/* ------------------------------------------------------------------ */
/* TomoAI architectural templates                                     */
/* ------------------------------------------------------------------ */

describe("TOMO_AI_TEMPLATES (12 Rhino 9 architectural templates)", () => {
  const runnable = (script: string[]): string[] =>
    script.map((l) => l.trim()).filter((l) => l && !l.startsWith("#"));

  it("ships at least 12 templates with unique ids and titles", () => {
    expect(TOMO_AI_TEMPLATES.length).toBeGreaterThanOrEqual(12);
    expect(new Set(TOMO_AI_TEMPLATES.map((t) => t.id)).size).toBe(TOMO_AI_TEMPLATES.length);
    expect(new Set(TOMO_AI_TEMPLATES.map((t) => t.title)).size).toBe(TOMO_AI_TEMPLATES.length);
  });

  it("covers Architecture, SubD, Drafting and Analysis with at least two templates each", () => {
    expect(TOMO_AI_TEMPLATE_CATEGORIES).toEqual([
      "Architecture",
      "SubD",
      "Drafting",
      "Analysis",
    ]);
    for (const cat of TOMO_AI_TEMPLATE_CATEGORIES) {
      const inCat = TOMO_AI_TEMPLATES.filter((t) => t.category === cat);
      expect(inCat.length, cat).toBeGreaterThanOrEqual(2);
    }
  });

  it("gives every template a prompt and a rich multi-command script (>= 4 runnable lines)", () => {
    for (const tpl of TOMO_AI_TEMPLATES) {
      expect(tpl.prompt.trim().length, tpl.id).toBeGreaterThan(0);
      expect(tpl.script.length, tpl.id).toBeGreaterThanOrEqual(4);
      expect(runnable(tpl.script).length, tpl.id).toBeGreaterThanOrEqual(4);
      expect(tpl.script.every((l) => typeof l === "string" && l.trim().length > 0), tpl.id).toBe(true);
    }
  });

  it("uses idiomatic commands per category (SubD primitives, Make2D, Volume/Area audits)", () => {
    const subd = TOMO_AI_TEMPLATES.filter((t) => t.category === "SubD");
    expect(subd.some((t) => t.script.some((l) => l.startsWith("SubD")))).toBe(true);
    const drafting = TOMO_AI_TEMPLATES.filter((t) => t.category === "Drafting");
    expect(drafting.every((t) => t.script.some((l) => l.startsWith("Make2D")))).toBe(true);
    const analysis = TOMO_AI_TEMPLATES.filter((t) => t.category === "Analysis");
    expect(analysis.every((t) => t.script.some((l) => l === "Volume" || l === "Area"))).toBe(true);
    const arch = TOMO_AI_TEMPLATES.filter((t) => t.category === "Architecture");
    expect(arch.some((t) => t.script.some((l) => l.startsWith("Box")))).toBe(true);
  });
});
