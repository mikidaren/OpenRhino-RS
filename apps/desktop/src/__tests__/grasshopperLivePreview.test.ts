/**
 * Wave P-3.5C: Grasshopper live auto-preview + App wiring.
 *
 * Covers the pure-GRASSHOPPER workflow (no `event.on_build`, no
 * `output.viewport`, no Exec wires): every renderable battery previews live
 * with `gh-preview::` ids, per-node `preview: false` mutes it, curves preview
 * too, and the 18 existing showcases stay backward compatible.
 */
import { describe, expect, it } from "vitest";
import { fv, vecPin } from "../core/blueprint/catalog";
import { evaluateGraphLocal } from "../core/blueprint/localEval";
import {
  buildFifteenMinDistrictShowcase,
  buildTransitConcourseCrowdShowcase,
} from "./fixtures/legacyGraphs";
import type {
  BlueprintGraph,
  EvaluationResult,
  NodeInstance,
  PinValue,
  TriMeshData,
  Wire,
} from "../types/blueprint";
// @ts-expect-error -- Vite ?raw import
import rawAppSource from "../App.tsx?raw";
// @ts-expect-error -- Vite ?raw import
import rawBlueprintCanvasSource from "../components/BlueprintCanvas.tsx?raw";

/* ------------------------------------------------------------------ */
/* Mini-graph helpers                                                  */
/* ------------------------------------------------------------------ */

let wireSeq = 0;
function node(
  id: string,
  kind: string,
  params: Record<string, PinValue> = {},
): NodeInstance {
  return { id, kind, position: [0, 0], params, label: null };
}
function wire(fromNode: string, fromPin: string, toNode: string, toPin: string): Wire {
  wireSeq += 1;
  return { id: `w${wireSeq}`, from_node: fromNode, from_pin: fromPin, to_node: toNode, to_pin: toPin };
}
function makeGraph(nodes: NodeInstance[], wires: Wire[] = []): BlueprintGraph {
  return { version: "1.0", name: "grasshopper-live-preview", description: "", nodes, wires };
}

function errorsOf(res: EvaluationResult) {
  return res.diagnostics.filter((d) => d.severity === "error");
}
function xSpan(mesh: TriMeshData): number {
  const xs = mesh.positions.map((p) => p[0]);
  return Math.max(...xs) - Math.min(...xs);
}
function allPositionsFinite(mesh: TriMeshData): boolean {
  return mesh.positions.every((p) => p.every((v) => Number.isFinite(v)));
}

/* ------------------------------------------------------------------ */
/* 1. Pure Grasshopper box graph (slider -> width)                      */
/* ------------------------------------------------------------------ */

describe("pure Grasshopper box graph previews live with zero Exec wires", () => {
  const graph = makeGraph(
    [node("slider", "input.float_slider", { value: fv(16) }), node("box", "solid.box")],
    [wire("slider", "value", "box", "width")],
  );
  const res = evaluateGraphLocal(graph);

  it("contains no event.on_build, no output.viewport and no Exec wires", () => {
    expect(graph.nodes.some((n) => n.kind === "event.on_build")).toBe(false);
    expect(graph.nodes.some((n) => n.kind === "output.viewport")).toBe(false);
    expect(graph.wires.every((w) => w.to_pin !== "exec")).toBe(true);
  });

  it("emits exactly one live preview mesh", () => {
    expect(res.meshes).toHaveLength(1);
  });

  it("emits finite vertex positions", () => {
    expect(allPositionsFinite(res.meshes[0])).toBe(true);
  });

  it("spans 16 units along X (slider drives box width)", () => {
    expect(xSpan(res.meshes[0])).toBeCloseTo(16, 5);
  });

  it("tags the preview mesh with the gh-preview:: node id prefix", () => {
    expect(res.meshes[0].id.startsWith("gh-preview::")).toBe(true);
    expect(res.meshes[0].id.startsWith("gh-preview::box::")).toBe(true);
  });

  it("reports zero error diagnostics", () => {
    expect(errorsOf(res)).toHaveLength(0);
  });

  it("does not warn about a missing 'event.on_build'", () => {
    expect(res.diagnostics.some((d) => d.message.includes("No 'event.on_build'"))).toBe(false);
  });
});

/* ------------------------------------------------------------------ */
/* 2. Per-node preview:false mutes the preview                          */
/* ------------------------------------------------------------------ */

describe("per-node Grasshopper preview toggle", () => {
  const graph = makeGraph(
    [{ ...node("box", "solid.box", { width: fv(8) }), preview: false }],
  );
  const res = evaluateGraphLocal(graph);

  it("suppresses the preview mesh when preview is false", () => {
    expect(res.meshes).toHaveLength(0);
  });

  it("emits no gh-preview mesh for the muted node", () => {
    expect(res.meshes.some((m) => m.id.startsWith("gh-preview::box::"))).toBe(false);
  });
});

/* ------------------------------------------------------------------ */
/* 3. Pure Grasshopper curve graph                                     */
/* ------------------------------------------------------------------ */

describe("pure Grasshopper curve graph previews live curves", () => {
  const res = evaluateGraphLocal(
    makeGraph([node("circle", "curve.circle", { radius: fv(6) })]),
  );

  it("emits at least one live preview curve", () => {
    expect(res.curves.length).toBeGreaterThanOrEqual(1);
  });

  it("tags the preview curve with the gh-preview-crv:: node id prefix", () => {
    expect(res.curves[0].id?.startsWith("gh-preview-crv::")).toBe(true);
    expect(res.curves[0].id?.startsWith("gh-preview-crv::circle::")).toBe(true);
  });

  it("reports zero error diagnostics", () => {
    expect(errorsOf(res)).toHaveLength(0);
  });
});

/* ------------------------------------------------------------------ */
/* 4. Pure Grasshopper chain (slider -> box -> move)                    */
/* ------------------------------------------------------------------ */

describe("pure Grasshopper chain evaluates cleanly with live preview", () => {
  const graph = makeGraph(
    [
      node("slider", "input.float_slider", { value: fv(10) }),
      node("box", "solid.box"),
      node("move", "transform.move", { offset: vecPin(5, 0, 0) }),
    ],
    [
      wire("slider", "value", "box", "width"),
      wire("box", "geometry", "move", "geometry"),
    ],
  );
  const res = evaluateGraphLocal(graph);

  it("evaluates without error diagnostics", () => {
    expect(errorsOf(res)).toHaveLength(0);
  });

  it("emits live preview meshes for the chain", () => {
    expect(res.meshes.length).toBeGreaterThanOrEqual(1);
  });

  it("keeps every preview position finite", () => {
    expect(res.meshes.every(allPositionsFinite)).toBe(true);
  });
});

/* ------------------------------------------------------------------ */
/* 5. Backward compatibility with the existing showcases               */
/* ------------------------------------------------------------------ */

const SHOWCASES: Array<[string, () => BlueprintGraph]> = [
  ["buildFifteenMinDistrictShowcase", buildFifteenMinDistrictShowcase],
  ["buildTransitConcourseCrowdShowcase", buildTransitConcourseCrowdShowcase],
];

describe("existing showcases stay 100% backward compatible", () => {
  for (const [label, build] of SHOWCASES) {
    it(`${label} still emits its explicit (non-preview) meshes`, () => {
      const explicit = evaluateGraphLocal(build()).meshes.filter(
        (m) => !m.id.startsWith("gh-preview::"),
      );
      expect(explicit.length).toBeGreaterThan(0);
    });

    it(`${label} emits no duplicate gh-preview:: meshes`, () => {
      const previews = evaluateGraphLocal(build())
        .meshes.filter((m) => m.id.startsWith("gh-preview::"))
        .map((m) => m.id);
      expect(new Set(previews).size).toBe(previews.length);
    });

    it(`${label} reports zero error diagnostics`, () => {
      expect(errorsOf(evaluateGraphLocal(build()))).toHaveLength(0);
    });
  }
});

/* ------------------------------------------------------------------ */
/* 6. Raw source wiring                                               */
/* ------------------------------------------------------------------ */

describe("BlueprintCanvas Grasshopper-native UI wiring", () => {
  it("renders the gh-component-ribbon", () => {
    expect(rawBlueprintCanvasSource).toContain("gh-component-ribbon");
  });

  it("renders the Bake button", () => {
    expect(rawBlueprintCanvasSource).toContain("bp-bake-btn");
  });

  it("opens quick search on canvas double-click", () => {
    expect(rawBlueprintCanvasSource).toContain("onDoubleClick");
  });

  it("renders per-node preview toggles", () => {
    expect(rawBlueprintCanvasSource).toContain("preview");
  });
});

describe("App.tsx Grasshopper preview + bake wiring", () => {
  it("passes onSelectedNodeChange and onBakeToScene to BlueprintCanvas", () => {
    expect(rawAppSource).toContain("onSelectedNodeChange");
    expect(rawAppSource).toContain("onBakeToScene");
  });

  it("highlights the selected gh-preview node in Grasshopper green", () => {
    expect(rawAppSource).toContain("gh-preview::");
    expect(rawAppSource).toContain("[46, 213, 115]");
  });

  it("bakes exact Rust output once without promoting rendered preview meshes", () => {
    const [, after] = rawAppSource.split("const handleBakeBlueprintToScene=");
    expect(after).toBeDefined();
    const handler = after!.split("const exactContour=")[0];
    expect(handler).toContain("graphRef.currentEvaluation!==published");
    expect(handler).toContain("prepareExactBlueprintBakeV2");
    expect(handler.match(/controller\.bakeBlueprint\(/g)).toHaveLength(1);
    expect(handler).not.toMatch(/sceneMeshes:|uid\("mesh"\)|clone\(mesh/);
  });
});
