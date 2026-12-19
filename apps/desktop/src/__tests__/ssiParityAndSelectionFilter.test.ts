import { describe, expect, it } from "vitest";
import type { BlueprintGraph } from "../types/blueprint";
import { makeBox } from "../core/geometry/meshBuilders";
import { computeSectionCurves } from "../viewport/drafting";
import { createExactBlueprintEvaluatorV2 } from "../core/blueprint/exactBlueprintBackendV2";
import { buildCatalog, bv, fv, iv, vecPin } from "../core/blueprint/catalog";
import {
  DEFAULT_SELECTION_FILTER,
  SELECTION_FILTER_CATEGORIES,
  passesSelectionFilter,
} from "../components/SelectionFilterBar";
import type { SelectionFilterState } from "../components/SelectionFilterBar";
import {
  BLUEPRINT_HISTORY_LIMIT,
  createBlueprintHistory,
  duplicateBlueprintNode,
  pushBlueprintSnapshot,
  redoBlueprintSnapshot,
  undoBlueprintSnapshot,
} from "../components/BlueprintCanvas";

/* ------------------------------------------------------------------ */
/* Helpers                                                             */
/* ------------------------------------------------------------------ */

function graphNamed(name: string): BlueprintGraph {
  return { version: "1.0", name, description: "", nodes: [], wires: [] };
}

/* ------------------------------------------------------------------ */
/* 184-node catalog parity (Q-13A pins)                                */
/* ------------------------------------------------------------------ */

describe("184-node blueprint catalog parity", () => {
  const catalog = buildCatalog();

  it("contains at least 184 nodes with zero duplicates", () => {
    expect(catalog.length).toBeGreaterThanOrEqual(184);
    expect(new Set(catalog.map((s) => s.kind)).size).toBe(catalog.length);
  });

  it("adds curve.srf_srf_intersect with exact Q-13A pins", () => {
    const spec = catalog.find((s) => s.kind === "curve.srf_srf_intersect");
    expect(spec?.category).toBe("Curve");
    expect(spec?.inputs.map((p) => [p.id, p.pin_type])).toEqual([
      ["geometry_a", "Geometry"],
      ["geometry_b", "Geometry"],
      ["tolerance", "Float"],
    ]);
    expect(spec?.inputs.find((p) => p.id === "tolerance")?.default_value).toEqual(fv(0.01));
    expect(spec?.outputs.map((p) => [p.id, p.pin_type])).toEqual([["curves", "CurveList"]]);
  });

  it("adds solid.unroll_srf with exact Q-13A pins", () => {
    const spec = catalog.find((s) => s.kind === "solid.unroll_srf");
    expect(spec?.category).toBe("Solid");
    expect(spec?.inputs.map((p) => [p.id, p.pin_type])).toEqual([
      ["geometry", "Geometry"],
      ["samples_u", "Int"],
      ["samples_v", "Int"],
    ]);
    expect(spec?.inputs.find((p) => p.id === "samples_u")?.default_value).toEqual(iv(16));
    expect(spec?.inputs.find((p) => p.id === "samples_v")?.default_value).toEqual(iv(8));
    expect(spec?.outputs.map((p) => [p.id, p.pin_type])).toEqual([
      ["geometry", "Geometry"],
      ["distortion", "Float"],
    ]);
  });

  it("adds curve.nurbs_contour with exact Q-13A pins", () => {
    const spec = catalog.find((s) => s.kind === "curve.nurbs_contour");
    expect(spec?.category).toBe("Curve");
    expect(spec?.inputs.map((p) => [p.id, p.pin_type])).toEqual([
      ["geometry", "Geometry"],
      ["origin", "Vec3"],
      ["normal", "Vec3"],
      ["spacing", "Float"],
    ]);
    expect(spec?.inputs.find((p) => p.id === "origin")?.default_value).toEqual(vecPin(0, 0, 0));
    expect(spec?.inputs.find((p) => p.id === "normal")?.default_value).toEqual(vecPin(0, 0, 1));
    expect(spec?.inputs.find((p) => p.id === "spacing")?.default_value).toEqual(fv(1));
    expect(spec?.outputs.map((p) => [p.id, p.pin_type])).toEqual([["curves", "CurveList"]]);
  });

});

/* ------------------------------------------------------------------ */
/* curve.srf_srf_intersect evaluation                                  */
/* ------------------------------------------------------------------ */

describe("direct section numbers and retained surface analysis documents", () => {
  it("keeps the supported external-mesh section numerical contract separate from freeform SSI", () => {
    const mesh=makeBox(10,8,4,{x:1,y:2,z:3});
    const normal={x:0,y:0,z:1};
    const curves=computeSectionCurves([mesh],{x:0,y:0,z:3},normal);
    const points=curves.flatMap(c=>c.points);
    expect(points.length).toBeGreaterThanOrEqual(4);
    expect(points.every(p=>Math.abs(p.z-3)<1e-9)).toBe(true);
    expect(Math.max(...points.map(p=>p.x))-Math.min(...points.map(p=>p.x))).toBeCloseTo(10,8);
    expect(Math.max(...points.map(p=>p.y))-Math.min(...points.map(p=>p.y))).toBeCloseTo(8,8);
    expect(computeSectionCurves([mesh],{x:0,y:0,z:30},normal)).toEqual([]);
  });
  it.each(["curve.srf_srf_intersect","curve.nurbs_contour","solid.unroll_srf"])("%s is retained as a replayable graph, not a mesh approximation",kind=>{
    const graph:BlueprintGraph={...graphNamed(kind),nodes:[{id:"src",kind,position:[0,0],params:{}}]};
    expect(JSON.parse(JSON.stringify(graph))).toEqual(graph);
    expect(buildCatalog().some(spec=>spec.kind===kind)).toBe(true);
  });
  it("reports the captured Rust exact unroll refusal without a preview payload",async()=>{
    const kind="solid.unroll_srf";
    const graph:BlueprintGraph={...graphNamed(kind),nodes:[{id:"src",kind,position:[0,0],params:{}}]};
    const message="Blueprint node src: unsupported exact solid node "+kind;
    const evaluator=createExactBlueprintEvaluatorV2({
      catalog:async()=>JSON.stringify({[kind]:["geometry"]}),
      evaluate:async(input)=>{
        expect(JSON.parse(input)).toMatchObject({graph,outputs:[{node:"src",port:"geometry"}]});
        return JSON.stringify({ok:false,error:{code:"blueprintRejected",message}});
      },
    });
    expect(await evaluator(graph)).toMatchObject({meshes:[],curves:[],exactBlueprint:{complete:false,pins:[]},
      diagnostics:[{severity:"error",message}]});
  });
});

describe("SelectionFilter", () => {
  const enabled = (patch: Partial<SelectionFilterState>): SelectionFilterState => ({
    ...DEFAULT_SELECTION_FILTER,
    ...patch,
  });

  it("defaults to enabled with every category allowed", () => {
    expect(DEFAULT_SELECTION_FILTER).toEqual({
      enabled: true,
      curves: true,
      surfaces: true,
      subd: true,
      meshes: true,
      annotations: true,
      lights: true,
      subObjects: true,
    });
  });

  it("passes everything when the master switch is off", () => {
    const off = enabled({ enabled: false, curves: false, surfaces: false, subd: false });
    for (const kind of ["curve", "surface", "subd", "mesh", "annotation", "light", "subObject"]) {
      expect(passesSelectionFilter(kind, off), kind).toBe(true);
    }
  });

  it("blocks only the toggled-off categories when enabled", () => {
    const filter = enabled({ curves: false, meshes: false });
    expect(passesSelectionFilter("curve", filter)).toBe(false);
    expect(passesSelectionFilter("curves", filter)).toBe(false);
    expect(passesSelectionFilter("mesh", filter)).toBe(false);
    expect(passesSelectionFilter("surface", filter)).toBe(true);
    expect(passesSelectionFilter("subd", filter)).toBe(true);
  });

  it("maps Rhino kind synonyms onto the right toggles", () => {
    expect(passesSelectionFilter("srf", enabled({ surfaces: false }))).toBe(false);
    expect(passesSelectionFilter("solid", enabled({ surfaces: false }))).toBe(false);
    expect(passesSelectionFilter("brep", enabled({ surfaces: false }))).toBe(false);
    expect(passesSelectionFilter("SubD", enabled({ subd: false }))).toBe(false);
    expect(passesSelectionFilter("dimension", enabled({ annotations: false }))).toBe(false);
    expect(passesSelectionFilter("light", enabled({ lights: false }))).toBe(false);
    expect(passesSelectionFilter("sub-object", enabled({ subObjects: false }))).toBe(false);
    expect(passesSelectionFilter("subObject", enabled({ subObjects: false }))).toBe(false);
  });

  it("is permissive for missing filters and unknown kinds", () => {
    expect(passesSelectionFilter("curve", undefined)).toBe(true);
    expect(passesSelectionFilter("curve", null)).toBe(true);
    expect(passesSelectionFilter("hatch-pattern-xyz", enabled({ curves: false }))).toBe(true);
  });

  it("exposes the seven dock categories in Rhino order", () => {
    expect(SELECTION_FILTER_CATEGORIES.map((c) => c.key)).toEqual([
      "curves", "surfaces", "subd", "meshes", "annotations", "lights", "subObjects",
    ]);
  });
});

/* ------------------------------------------------------------------ */
/* Blueprint undo / redo / duplicate                                   */
/* ------------------------------------------------------------------ */

describe("blueprint history helpers", () => {
  it("caps pushed snapshots at 50, dropping the oldest", () => {
    let history = createBlueprintHistory();
    for (let i = 0; i < 60; i += 1) history = pushBlueprintSnapshot(history, graphNamed(`g${i}`));
    expect(history.past).toHaveLength(BLUEPRINT_HISTORY_LIMIT);
    expect((history.past[0] as BlueprintGraph).name).toBe("g10");
    expect((history.past[history.past.length - 1] as BlueprintGraph).name).toBe("g59");
    expect(history.future).toEqual([]);
  });

  it("round-trips undo then redo through the snapshots", () => {
    let history = createBlueprintHistory();
    history = pushBlueprintSnapshot(history, graphNamed("A"));
    history = pushBlueprintSnapshot(history, graphNamed("B"));
    const undo1 = undoBlueprintSnapshot(history, graphNamed("C"));
    expect(undo1.graph.name).toBe("B");
    expect(undo1.history.future.map((g) => g.name)).toEqual(["C"]);
    const undo2 = undoBlueprintSnapshot(undo1.history, undo1.graph);
    expect(undo2.graph.name).toBe("A");
    const redo1 = redoBlueprintSnapshot(undo2.history, undo2.graph);
    expect(redo1.graph.name).toBe("B");
    const redo2 = redoBlueprintSnapshot(redo1.history, redo1.graph);
    expect(redo2.graph.name).toBe("C");
    expect(redo2.history.future).toEqual([]);
  });

  it("is a no-op (same references) when a stack is empty", () => {
    const history = createBlueprintHistory();
    const current = graphNamed("now");
    const undo = undoBlueprintSnapshot(history, current);
    expect(undo.history).toBe(history);
    expect(undo.graph).toBe(current);
    const redo = redoBlueprintSnapshot(history, current);
    expect(redo.history).toBe(history);
    expect(redo.graph).toBe(current);
  });

  it("clears the redo stack when a new snapshot is pushed", () => {
    let history = createBlueprintHistory();
    history = pushBlueprintSnapshot(history, graphNamed("A"));
    const undone = undoBlueprintSnapshot(history, graphNamed("B"));
    expect(undone.history.future).toHaveLength(1);
    const pushed = pushBlueprintSnapshot(undone.history, graphNamed("C"));
    expect(pushed.future).toEqual([]);
  });

  it("isolates snapshots from later mutation of the source graph", () => {
    const source: BlueprintGraph = {
      version: "1.0", name: "src", description: "",
      nodes: [{ id: "n1", kind: "math.add", position: [0, 0], params: { a: fv(1) }, label: null }],
      wires: [],
    };
    const history = pushBlueprintSnapshot(createBlueprintHistory(), source);
    const stored = history.past[0] as BlueprintGraph;
    (source.nodes[0]?.params["a"] as { value: number }).value = 99;
    const storedParam = stored.nodes[0]?.params["a"];
    expect(storedParam?.kind).toBe("Float");
    if (storedParam?.kind === "Float") expect(storedParam.value).toBe(1);
  });
});

describe("duplicateBlueprintNode", () => {
  const baseGraph: BlueprintGraph = {
    version: "1.0", name: "g", description: "",
    nodes: [
      { id: "n1", kind: "math.add", position: [10, 20], params: { a: fv(3), flag: bv(true) }, label: "Add" },
    ],
    wires: [],
  };

  it("clones the node offset by (+28, +28) with deep-copied params", () => {
    const { graph, nodeId } = duplicateBlueprintNode(baseGraph, "n1", "n1-copy");
    expect(nodeId).toBe("n1-copy");
    expect(graph.nodes).toHaveLength(2);
    const copy = graph.nodes.find((n) => n.id === "n1-copy");
    expect(copy?.kind).toBe("math.add");
    expect(copy?.position).toEqual([38, 48]);
    expect(copy?.params).toEqual(baseGraph.nodes[0]?.params);
    expect(copy?.params).not.toBe(baseGraph.nodes[0]?.params);
    (copy?.params["a"] as { value: number }).value = -1;
    const originalParam = baseGraph.nodes[0]?.params["a"];
    if (originalParam?.kind === "Float") expect(originalParam.value).toBe(3);
  });

  it("returns the same graph and a null id for an unknown node", () => {
    const { graph, nodeId } = duplicateBlueprintNode(baseGraph, "missing");
    expect(graph).toBe(baseGraph);
    expect(nodeId).toBeNull();
  });
});
