import ts from "typescript";
import { probeWorkspaceCommand } from "./probeWorkspaceCommand";
import { submitNamedTool } from "./submitNamedTool";
import { createElement } from "react";
// @ts-expect-error -- Vite ?raw imports have no TS types here (no vite/client types in tsconfig); Vitest resolves the raw App.tsx source.
import rawAppSource from "../App.tsx?raw";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { createExactBlueprintEvaluatorV2 } from "../core/blueprint/exactBlueprintBackendV2";
import { buildCatalog, bv, fv, iv, sv, vecPin } from "../core/blueprint/catalog";
import type { BlueprintGraph } from "../types/blueprint";
import { getShowcaseBlueprint } from "./fixtures/legacyGraphs";
import {
  ALL_VISIBLE_STATE_NAME,
  BUILT_IN_LAYER_STATE_NAMES,
  STRUCTURE_FOCUS_STATE_NAME,
  LayerStateManager,
  allVisibleState,
  builtInLayerState,
  createLayerState,
  deleteLayerState,
  diffLayerStates,
  getLayerState,
  loadLayerStates,
  normalizeLayerColor,
  persistLayerStates,
  renameLayerState,
  restoreLayerState,
  restoreLayerStateByName,
  saveCurrentLayerState,
  saveLayerState,
  snapshotLayers,
  structureFocusState,
} from "../rhino/layerStates";
import type { LayerStateEntry, LayerStateStorage, SavedLayerState } from "../rhino/layerStates";
import RhinoLayerPanel from "../components/RhinoLayerPanel";
import type { RhinoLayerPanelProps } from "../components/RhinoLayerPanel";

/* ------------------------------------------------------------------ */
/* Helpers                                                             */
/* ------------------------------------------------------------------ */

const NEW_KINDS = [
  "solid.minimal_surface",
  "solid.tensile_membrane",
  "solid.space_frame",
  "solid.louvre_facade",
  "curve.streamlines_2d",
  "curve.medial_axis_2d",
  "math.viewshed_isovist",
  "math.daylight_factor",
] as const;

/* ------------------------------------------------------------------ */
/* Catalog parity (220 nodes, Spec Q-21A pins)                         */
/* ------------------------------------------------------------------ */

describe("Q-21B catalog parity (220 nodes)", () => {
  const catalog = buildCatalog();
  const byKind = new Map(catalog.map((s) => [s.kind, s]));

  it("contains at least 220 nodes with no duplicate kinds", () => {
    expect(catalog.length).toBeGreaterThanOrEqual(220);
    const kinds = catalog.map((s) => s.kind);
    expect(new Set(kinds).size).toBe(kinds.length);
  });

  it("registers each of the 8 new kinds exactly once, pure, in Solid/Curve/Math", () => {
    for (const kind of NEW_KINDS) {
      expect(catalog.filter((s) => s.kind === kind), kind).toHaveLength(1);
      const spec = byKind.get(kind);
      expect(spec?.is_pure, kind).toBe(true);
      const category = kind.startsWith("solid.") ? "Solid" : kind.startsWith("curve.") ? "Curve" : "Math";
      expect(spec?.category, kind).toBe(category);
    }
  });

  it("pins solid.minimal_surface exactly as Spec A (gyroid/8.0/1.5/10/0.0)", () => {
    const spec = byKind.get("solid.minimal_surface");
    expect(spec?.title).toBe("TPMS Minimal Surface");
    expect(spec?.inputs.map((p) => p.id)).toEqual(["kind", "size", "periods", "resolution", "iso_level"]);
    expect(spec?.inputs.map((p) => p.pin_type)).toEqual(["String", "Float", "Float", "Int", "Float"]);
    expect(spec?.inputs[0]?.default_value).toEqual(sv("gyroid"));
    expect(spec?.inputs[1]?.default_value).toEqual(fv(8.0));
    expect(spec?.inputs[2]?.default_value).toEqual(fv(1.5));
    expect(spec?.inputs[3]?.default_value).toEqual(iv(10));
    expect(spec?.inputs[4]?.default_value).toEqual(fv(0.0));
    expect(spec?.outputs.map((p) => p.id)).toEqual(["geometry"]);
    expect(spec?.outputs[0]?.pin_type).toBe("Geometry");
  });

  it("pins solid.tensile_membrane exactly as Spec A (12/10/12/10/5/1/-0.08/40)", () => {
    const spec = byKind.get("solid.tensile_membrane");
    expect(spec?.inputs.map((p) => p.id)).toEqual([
      "width", "depth", "nx", "ny", "high_z", "low_z", "load_z", "iterations",
    ]);
    expect(spec?.inputs.map((p) => p.pin_type)).toEqual([
      "Float", "Float", "Int", "Int", "Float", "Float", "Float", "Int",
    ]);
    expect(spec?.inputs[0]?.default_value).toEqual(fv(12.0));
    expect(spec?.inputs[1]?.default_value).toEqual(fv(10.0));
    expect(spec?.inputs[4]?.default_value).toEqual(fv(5.0));
    expect(spec?.inputs[5]?.default_value).toEqual(fv(1.0));
    expect(spec?.inputs[6]?.default_value).toEqual(fv(-0.08));
    expect(spec?.inputs[7]?.default_value).toEqual(iv(40));
    expect(spec?.outputs.map((p) => p.id)).toEqual(["geometry"]);
  });

  it("pins solid.space_frame exactly as Spec A (16/12/1.8/6/4/0.1)", () => {
    const spec = byKind.get("solid.space_frame");
    expect(spec?.inputs.map((p) => p.id)).toEqual([
      "width", "depth", "depth_z", "nx", "ny", "member_radius",
    ]);
    expect(spec?.inputs.map((p) => p.pin_type)).toEqual(["Float", "Float", "Float", "Int", "Int", "Float"]);
    expect(spec?.inputs[0]?.default_value).toEqual(fv(16.0));
    expect(spec?.inputs[1]?.default_value).toEqual(fv(12.0));
    expect(spec?.inputs[2]?.default_value).toEqual(fv(1.8));
    expect(spec?.inputs[3]?.default_value).toEqual(iv(6));
    expect(spec?.inputs[4]?.default_value).toEqual(iv(4));
    expect(spec?.inputs[5]?.default_value).toEqual(fv(0.1));
    expect(spec?.outputs.map((p) => p.id)).toEqual(["geometry"]);
  });

  it("pins solid.louvre_facade exactly as Spec A (14/6/14/0.45/sun/true)", () => {
    const spec = byKind.get("solid.louvre_facade");
    expect(spec?.inputs.map((p) => p.id)).toEqual([
      "width", "height", "count", "blade_depth", "sun_dir", "horizontal",
    ]);
    expect(spec?.inputs.map((p) => p.pin_type)).toEqual(["Float", "Float", "Int", "Float", "Vec3", "Bool"]);
    expect(spec?.inputs[0]?.default_value).toEqual(fv(14.0));
    expect(spec?.inputs[1]?.default_value).toEqual(fv(6.0));
    expect(spec?.inputs[2]?.default_value).toEqual(iv(14));
    expect(spec?.inputs[3]?.default_value).toEqual(fv(0.45));
    expect(spec?.inputs[4]?.default_value).toEqual(vecPin(0.5, -0.5, 1.0));
    expect(spec?.inputs[5]?.default_value).toEqual(bv(true));
    expect(spec?.outputs.map((p) => p.id)).toEqual(["geometry"]);
  });

  it("pins curve.streamlines_2d and curve.medial_axis_2d exactly as Spec A", () => {
    const stream = byKind.get("curve.streamlines_2d");
    expect(stream?.inputs.map((p) => p.id)).toEqual(["attractors", "seeds", "step_size", "steps", "vortex"]);
    expect(stream?.inputs.map((p) => p.pin_type)).toEqual(["Vec3List", "Vec3List", "Float", "Int", "Float"]);
    expect(stream?.inputs[0]?.default_value).toEqual({ kind: "Vec3List", value: [] });
    expect(stream?.inputs[2]?.default_value).toEqual(fv(0.4));
    expect(stream?.inputs[3]?.default_value).toEqual(iv(24));
    expect(stream?.inputs[4]?.default_value).toEqual(fv(0.5));
    expect(stream?.outputs.map((p) => p.id)).toEqual(["curves"]);
    const medial = byKind.get("curve.medial_axis_2d");
    expect(medial?.inputs.map((p) => p.id)).toEqual(["curve", "resolution"]);
    expect(medial?.inputs[0]?.pin_type).toBe("Curve");
    expect(medial?.inputs[1]?.default_value).toEqual(iv(14));
    expect(medial?.outputs.map((p) => p.id)).toEqual(["curves"]);
  });

  it("pins math.viewshed_isovist and math.daylight_factor exactly as Spec A", () => {
    const iso = byKind.get("math.viewshed_isovist");
    expect(iso?.inputs.map((p) => p.id)).toEqual(["observer", "obstacles", "max_radius", "rays"]);
    expect(iso?.inputs[0]?.default_value).toEqual(vecPin(0, 0, 0));
    expect(iso?.inputs[2]?.default_value).toEqual(fv(15.0));
    expect(iso?.inputs[3]?.default_value).toEqual(iv(72));
    expect(iso?.outputs.map((p) => p.id)).toEqual(["curve", "area", "perimeter", "compactness"]);
    expect(iso?.outputs[0]?.pin_type).toBe("Curve");
    const day = byKind.get("math.daylight_factor");
    expect(day?.inputs.map((p) => p.id)).toEqual(["points", "context", "sky_rays"]);
    expect(day?.inputs[2]?.default_value).toEqual(iv(32));
    expect(day?.outputs.map((p) => p.id)).toEqual(["values", "average"]);
    expect(day?.outputs[0]?.pin_type).toBe("FloatList");
  });
});

/* ------------------------------------------------------------------ */
/* solid.minimal_surface (TPMS marching tetrahedra)                    */
/* ------------------------------------------------------------------ */

describe("form-finding documents without a certified exact body output", () => {
  // Candidate ports and refusal captured from the production Rust WASM host.
  it.each([
    ["solid.minimal_surface", {kind:sv("gyroid"),resolution:iv(16)}],
    ["solid.tensile_membrane", {}],
    ["solid.space_frame", {nx:iv(8)}],
    ["solid.louvre_facade", {count:iv(14)}],
  ] as readonly (readonly [string, BlueprintGraph["nodes"][number]["params"]])[])("%s round-trips parameters and preserves Rust refusal", async (kind,params) => {
    const graph:BlueprintGraph={version:"1.0",name:kind,description:"",
      nodes:[{id:"src",kind,params,position:[0,0]}],wires:[]};
    const replay=JSON.parse(JSON.stringify(graph));
    expect(replay).toEqual(graph);
    const message="Blueprint node src: unsupported exact solid node "+kind;
    const evaluator=createExactBlueprintEvaluatorV2({
      catalog:async()=>JSON.stringify({[kind]:["geometry"]}),
      evaluate:async(input)=>{
        expect(JSON.parse(input)).toMatchObject({graph:replay,outputs:[{node:"src",port:"geometry"}]});
        return JSON.stringify({ok:false,error:{code:"blueprintRejected",message}});
      },
    });
    expect(await evaluator(replay)).toMatchObject({meshes:[],curves:[],exactBlueprint:{complete:false,pins:[]},
      diagnostics:[{severity:"error",message}]});
  });
});

function sampleLayers(): LayerStateEntry[] {
  return [
    { name: "Default", visible: true, locked: false, color: "#FFFFFF" },
    { name: "Structure", visible: false, locked: true, color: "rgb(255, 0, 0)" },
    { name: "Glazing", visible: true, locked: false, color: "#0f0" },
  ];
}

describe("layerStates pure functions", () => {
  it("normalizes colors to #rrggbb", () => {
    expect(normalizeLayerColor("#ABC")).toBe("#aabbcc");
    expect(normalizeLayerColor("#A1B2C3")).toBe("#a1b2c3");
    expect(normalizeLayerColor("rgb(10, 20, 30)")).toBe("#0a141e");
    expect(normalizeLayerColor("nonsense")).toBe("#aab6c2");
  });

  it("snapshots deep copies with normalized colors, isolated from the source", () => {
    const source = sampleLayers();
    const snap = snapshotLayers(source);
    expect(snap[1]?.color).toBe("#ff0000");
    expect(snap[2]?.color).toBe("#00ff00");
    source[0]!.visible = false;
    expect(snap[0]?.visible).toBe(true);
    snap[0]!.name = "Mutated";
    expect(source[0]?.name).toBe("Default");
  });

  it("upserts saved states case-insensitively, replacing in place", () => {
    let states: SavedLayerState[] = [];
    states = saveCurrentLayerState(states, "My State", sampleLayers(), 100);
    states = saveCurrentLayerState(states, "Other", sampleLayers(), 200);
    states = saveCurrentLayerState(
      states,
      "my state",
      [{ name: "Default", visible: false, locked: false, color: "#000000" }],
      300,
    );
    expect(states.map((s) => s.name)).toEqual(["my state", "Other"]);
    expect(states[0]?.createdAt).toBe(300);
    expect(states[0]?.layers).toHaveLength(1);
  });

  it("deletes states case-insensitively and tolerates missing names", () => {
    const states = saveCurrentLayerState([], "Alpha", sampleLayers());
    expect(deleteLayerState(states, "alpha")).toEqual([]);
    expect(deleteLayerState(states, "Missing")).toEqual(states);
  });

  it("renames states but refuses empty names and collisions", () => {
    let states = saveCurrentLayerState([], "Alpha", sampleLayers());
    states = saveCurrentLayerState(states, "Beta", sampleLayers());
    expect(renameLayerState(states, "Alpha", "Gamma").map((s) => s.name)).toEqual(["Gamma", "Beta"]);
    expect(renameLayerState(states, "Alpha", "beta").map((s) => s.name)).toEqual(["Alpha", "Beta"]);
    expect(renameLayerState(states, "Alpha", "  ").map((s) => s.name)).toEqual(["Alpha", "Beta"]);
    expect(renameLayerState(states, "Missing", "Gamma")).toEqual(states);
  });

  it("restores saved visibility/lock/color onto current layers, keeping current casing", () => {
    const saved = createLayerState("Snap", [
      { name: "default", visible: false, locked: true, color: "#112233" },
      { name: "NewLayer", visible: true, locked: false, color: "#445566" },
    ]);
    const restored = restoreLayerState(saved, sampleLayers());
    expect(restored[0]).toEqual({ name: "Default", visible: false, locked: true, color: "#112233" });
    expect(restored[1]).toEqual({ name: "Structure", visible: false, locked: true, color: "#ff0000" });
    expect(restored[3]).toEqual({ name: "NewLayer", visible: true, locked: false, color: "#445566" });
    expect(restoreLayerStateByName([], "Nope", sampleLayers())).toBeNull();
    expect(restoreLayerStateByName([saved], "snap", sampleLayers())).toEqual(restored);
  });

  it("diffs changed fields plus added and removed layers", () => {
    const before = sampleLayers();
    const after: LayerStateEntry[] = [
      { name: "Default", visible: false, locked: true, color: "#ffffff" },
      { name: "Structure", visible: false, locked: true, color: "#ff0000" },
      { name: "NewOne", visible: true, locked: false, color: "#010203" },
    ];
    const diff = diffLayerStates(before, after);
    expect(diff.map((d) => d.name)).toEqual(["Default", "Glazing", "NewOne"]);
    expect(diff[0]?.fields).toEqual(["visible", "locked"]);
    expect(diff[1]?.before?.name).toBe("Glazing");
    expect(diff[1]?.after).toBeNull();
    expect(diff[2]?.before).toBeNull();
    expect(diffLayerStates(before, before)).toEqual([]);
  });

  it("builds the All Visible preset with colors preserved", () => {
    const preset = allVisibleState(sampleLayers(), 42);
    expect(preset.name).toBe(ALL_VISIBLE_STATE_NAME);
    expect(preset.layers.every((l) => l.visible && !l.locked)).toBe(true);
    expect(preset.layers[1]?.color).toBe("#ff0000");
    expect(builtInLayerState("all visible", sampleLayers())?.name).toBe(ALL_VISIBLE_STATE_NAME);
  });

  it("builds the Structure Focus preset around structure-like layers", () => {
    const preset = structureFocusState(sampleLayers());
    expect(preset.name).toBe(STRUCTURE_FOCUS_STATE_NAME);
    const byName = new Map(preset.layers.map((l) => [l.name, l]));
    expect(byName.get("Structure")).toEqual({ name: "Structure", visible: true, locked: false, color: "#ff0000" });
    expect(byName.get("Glazing")?.visible).toBe(false);
    expect(byName.get("Glazing")?.locked).toBe(true);
    expect(builtInLayerState("Structure Focus", sampleLayers())?.name).toBe(STRUCTURE_FOCUS_STATE_NAME);
  });

  it("falls back to Default in Structure Focus when nothing matches", () => {
    const preset = structureFocusState([
      { name: "Default", visible: false, locked: true, color: "#101010" },
      { name: "Notes", visible: true, locked: false, color: "#202020" },
    ]);
    expect(preset.layers[0]).toEqual({ name: "Default", visible: true, locked: false, color: "#101010" });
    expect(preset.layers[1]?.visible).toBe(false);
  });

  it("exposes exactly the two built-in preset names and rejects unknown presets", () => {
    expect(BUILT_IN_LAYER_STATE_NAMES).toEqual(["All Visible", "Structure Focus"]);
    expect(builtInLayerState("Everything", sampleLayers())).toBeNull();
  });

  it("round-trips through the LayerStateManager class", () => {
    const manager = new LayerStateManager(null, []);
    manager.save("Work", sampleLayers(), 7);
    expect(manager.names()).toEqual(["Work"]);
    expect(manager.get("work")?.createdAt).toBe(7);
    const restored = manager.restore("Work", [
      { name: "Default", visible: true, locked: false, color: "#000000" },
    ]);
    expect(restored?.[0]?.color).toBe("#ffffff");
    expect(manager.restore("Structure Focus", sampleLayers())?.[1]?.visible).toBe(true);
    manager.rename("Work", "Play");
    expect(manager.names()).toEqual(["Play"]);
    expect(manager.diffByName("Play", "Missing")).toBeNull();
    manager.delete("play");
    expect(manager.names()).toEqual([]);
  });
});

/* ------------------------------------------------------------------ */
/* Layer state persistence                                             */
/* ------------------------------------------------------------------ */

class FakeStorage implements LayerStateStorage {
  readonly data = new Map<string, string>();
  getItem(key: string): string | null {
    return this.data.get(key) ?? null;
  }
  setItem(key: string, value: string): void {
    this.data.set(key, value);
  }
}

describe("layerStates persistence", () => {
  it("round-trips saved states through storage", () => {
    const storage = new FakeStorage();
    const states = saveCurrentLayerState([], "Persisted", sampleLayers(), 99);
    expect(persistLayerStates(states, storage)).toBe(true);
    const loaded = loadLayerStates(storage);
    expect(loaded).toHaveLength(1);
    expect(loaded[0]?.name).toBe("Persisted");
    expect(loaded[0]?.layers[1]?.color).toBe("#ff0000");
    expect(loaded[0]?.createdAt).toBe(99);
  });

  it("returns [] for corrupt JSON and non-array payloads", () => {
    const storage = new FakeStorage();
    storage.setItem("tomo3d.layerStates.v1", "{not json");
    expect(loadLayerStates(storage)).toEqual([]);
    storage.setItem("tomo3d.layerStates.v1", JSON.stringify({ nope: true }));
    expect(loadLayerStates(storage)).toEqual([]);
  });

  it("sanitizes malformed entries on load", () => {
    const storage = new FakeStorage();
    storage.setItem(
      "tomo3d.layerStates.v1",
      JSON.stringify([
        { name: "  ", layers: [] },
        { name: "Kept", createdAt: "soon", layers: [{ name: "Default", visible: 1, color: "rgb(1,2,3)" }, { nope: 1 }] },
        "garbage",
      ]),
    );
    const loaded = loadLayerStates(storage);
    expect(loaded).toHaveLength(1);
    expect(loaded[0]?.name).toBe("Kept");
    expect(loaded[0]?.layers).toEqual([{ name: "Default", visible: true, locked: false, color: "#010203" }]);
  });

  it("reports failure instead of throwing when storage writes throw", () => {
    const throwing: LayerStateStorage = {
      getItem: () => null,
      setItem: () => {
        throw new Error("quota exceeded");
      },
    };
    expect(persistLayerStates(saveCurrentLayerState([], "X", sampleLayers()), throwing)).toBe(false);
    expect(loadLayerStates(null)).toEqual([]);
  });
});

/* ------------------------------------------------------------------ */
/* RhinoLayerPanel Layer States toolbar                                */
/* ------------------------------------------------------------------ */

function panelProps(patch: Partial<RhinoLayerPanelProps> = {}): RhinoLayerPanelProps {
  return {
    layers: [
      { name: "Default", color: "#ffffff", visible: true, locked: false },
      { name: "Structure", color: "#ff0000", visible: true, locked: false },
    ],
    activeLayer: "Default",
    objectCounts: { Default: 1, Structure: 2 },
    language: "en",
    onSelectActiveLayer: () => undefined,
    onToggleVisible: () => undefined,
    onToggleLocked: () => undefined,
    onChangeColor: () => undefined,
    onAddLayer: () => undefined,
    onDeleteLayer: () => undefined,
    ...patch,
  };
}

describe("RhinoLayerPanel layer states", () => {
  it("renders the save form, preset chips and saved-state restore/delete chips", () => {
    const html = renderToStaticMarkup(
      createElement(RhinoLayerPanel, panelProps({
        layerStates: [createLayerState("My State", sampleLayers(), 1)],
        onSaveLayerState: () => undefined,
        onRestoreLayerState: () => undefined,
        onDeleteLayerState: () => undefined,
      })),
    );
    expect(html).toContain("Layer States");
    expect(html).toContain("Save State");
    expect(html).toContain("State name…");
    expect(html).toContain("My State");
    expect(html).toContain('aria-label="Restore layer state My State"');
    expect(html).toContain('aria-label="Delete layer state My State"');
    expect(html).toContain("All Visible");
    expect(html).toContain("Structure Focus");
  });

  it("renders the layer-states toolbar in Chinese", () => {
    const html = renderToStaticMarkup(
      createElement(RhinoLayerPanel, panelProps({
        language: "zh-CN",
        layerStates: [],
        onSaveLayerState: () => undefined,
        onRestoreLayerState: () => undefined,
        onDeleteLayerState: () => undefined,
      })),
    );
    expect(html).toContain("图层状态");
    expect(html).toContain("保存状态");
    expect(html).toContain("状态名称…");
    expect(html).not.toContain("Save State");
  });

  it("still renders without the optional layer-state props", () => {
    const html = renderToStaticMarkup(createElement(RhinoLayerPanel, panelProps()));
    expect(html).toContain("Layer States");
    expect(html).toContain("No saved states");
  });
});

/* ------------------------------------------------------------------ */
/* Showcase: V9 Tensile Space-Frame Pavilion                           */
/* ------------------------------------------------------------------ */

describe("ShowcaseTensilePavilion", () => {
  it("combines space_frame, tensile_membrane, sun_position and louvre_facade", () => {
    const graph = getShowcaseBlueprint("tensile_pavilion");
    expect(graph.name).toBe("showcase_v9_tensile_pavilion");
    const kinds = new Set(graph.nodes.map((n) => n.kind));
    expect(kinds.has("solid.space_frame")).toBe(true);
    expect(kinds.has("solid.tensile_membrane")).toBe(true);
    expect(kinds.has("math.sun_position")).toBe(true);
    expect(kinds.has("solid.louvre_facade")).toBe(true);
    expect(kinds.has("output.viewport")).toBe(true);
    expect(graph.wires.length).toBeGreaterThan(0);
  });

  it("wires sun_dir from math.sun_position into the louvre facade", () => {
    const graph = getShowcaseBlueprint("tensile_pavilion");
    const wire = graph.wires.find(
      (w) => w.from_node === "sun" && w.from_pin === "sun_dir" && w.to_node === "louvres" && w.to_pin === "sun_dir",
    );
    expect(wire).toBeDefined();
    const membrane = graph.nodes.find((n) => n.kind === "solid.tensile_membrane");
    expect(membrane?.params["high_z"]).toEqual(fv(6.2));
    const frame = graph.nodes.find((n) => n.kind === "solid.space_frame");
    expect(frame?.params["nx"]).toEqual(iv(6));
    expect(frame?.params["member_radius"]).toEqual(fv(0.1));
  });

  it("only wires pins that exist in the catalog", () => {
    const graph = getShowcaseBlueprint("tensile_pavilion");
    const byKind = new Map(buildCatalog().map((s) => [s.kind, s]));
    const kindById = new Map(graph.nodes.map((n) => [n.id, n.kind]));
    for (const wire of graph.wires) {
      const fromSpec = byKind.get(kindById.get(wire.from_node) as string);
      const toSpec = byKind.get(kindById.get(wire.to_node) as string);
      expect(fromSpec?.outputs.some((p) => p.id === wire.from_pin), wire.id).toBe(true);
      expect(toSpec?.inputs.some((p) => p.id === wire.to_pin), wire.id).toBe(true);
    }
  });

  it("round-trips the existing pavilion graph without asserting mesh approximation", () => {
    const graph=getShowcaseBlueprint("tensile_pavilion");
    expect(JSON.parse(JSON.stringify(graph))).toEqual(graph);
  });
});

/* ------------------------------------------------------------------ */
/* App wiring (source-level regression guards)                         */
/* ------------------------------------------------------------------ */

describe("App layer-state wiring", () => {
  const appSource: string = rawAppSource;

  it("dynamic-imports ./rhino/layerStates instead of statically importing it", () => {
    const source=ts.createSourceFile("App.tsx",appSource,ts.ScriptTarget.Latest,true,ts.ScriptKind.TSX);
    const statics=source.statements.filter(ts.isImportDeclaration).filter(declaration=>
      ts.isStringLiteral(declaration.moduleSpecifier) && declaration.moduleSpecifier.text==="./rhino/layerStates");
    expect(statics.every(declaration=>declaration.importClause?.isTypeOnly)).toBe(true);
    const loads:string[]=[];
    function visit(node:ts.Node) {
      if(ts.isCallExpression(node) && node.expression.kind===ts.SyntaxKind.ImportKeyword &&
        node.arguments[0] && ts.isStringLiteral(node.arguments[0])) loads.push(node.arguments[0].text);
      ts.forEachChild(node,visit);
    }
    visit(source);
    expect(loads).toContain("./rhino/layerStates");
  });

  it("intercepts layer-state commands before the first lazy gap-fill delegation", async () => {
    expect(await probeWorkspaceCommand("SaveLayerState", "layer")).toEqual(["layer"]);
  });

  it("intercepts layer-state tokens in the raw entry point before catalog resolution", async () => {
    for (const token of ["LayerStateManager", "SaveLayerState", "RestoreLayerState"]) {
      const entry = token+" Name=Design";
      expect(await submitNamedTool(entry)).toEqual(["command:"+entry, "last:"+token, "layer:"+token+":Name=Design"]);
    }
  });

  it("passes layer states and callbacks into RhinoLayerPanel", () => {
    expect(appSource).toContain("layerStates={savedLayerStates}");
    expect(appSource).toContain("onSaveLayerState={handleSaveLayerState}");
    expect(appSource).toContain("onRestoreLayerState={handleRestoreLayerState}");
    expect(appSource).toContain("onDeleteLayerState={handleDeleteLayerState}");
  });

  it("does not route ShowcaseTensilePavilion through any entry point", () => {
    const count = appSource.split("ShowcaseTensilePavilion").length - 1;
    expect(count).toBe(0);
    expect(appSource).not.toContain("ShowcaseTensilePavilion");
    expect(appSource).not.toContain('"tensile_pavilion"');
  });
});
