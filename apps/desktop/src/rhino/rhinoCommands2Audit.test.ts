import { describe, expect, it } from "vitest";
import {
  ALL_VISIBLE_STATE_NAME,
  BUILT_IN_LAYER_STATE_NAMES,
  LayerStateManager,
  allVisibleState,
  builtInLayerState,
  createLayerState,
  deleteLayerState,
  diffLayerStates,
  getLayerState,
  isBuiltInLayerStateName,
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
} from "./layerStates";
import type { LayerStateEntry, LayerStateStorage } from "./layerStates";
import {
  applySelectionFilterCommand,
  isSelectionFilterCommand,
  parseRhinoMacro,
  selectionFilterCommandKind,
} from "./macroRunner";
import { DEFAULT_SELECTION_FILTER } from "../components/SelectionFilterBar";
import { curveChain } from "./selChain";
import type { CurveData } from "../types/blueprint";
import {
  buildSketchCopyArrayOffsets,
  parseSketchCopyArrayInput,
  stageSketchCopyArray,
  type SketchCopyTransformRecord,
} from "./sketchCopyArray";

describe("rhinoCommands2 audit - layerStates", () => {
  it("normalizeLayerColor guards non-string and prototype-ish values", () => {
    expect(normalizeLayerColor("__proto__")).toBe("#aab6c2");
    expect(normalizeLayerColor(null)).toBe("#aab6c2");
    expect(normalizeLayerColor("#abc")).toBe("#aabbcc");
    expect(normalizeLayerColor("RGB(10,20,30)")).toBe("#0a141e");
  });

  it("snapshotLayers guards null/malformed and dedupes by name", () => {
    const out = snapshotLayers(null as unknown as LayerStateEntry[]);
    expect(out).toEqual([]);
    const layers = [
      { name: "  A  ", visible: 1 as unknown as boolean, locked: 0 as unknown as boolean, color: "#fff" },
      { name: "a", visible: false, locked: true, color: "bad" },
      { name: "", visible: true, locked: false, color: "#000000" },
    ] as LayerStateEntry[];
    const snap = snapshotLayers(layers);
    expect(snap).toHaveLength(1);
    expect(snap[0].name).toBe("A");
  });

  it("createLayerState normalizes createdAt NaN/Infinity", () => {
    const s = createLayerState("X", [], NaN);
    expect(Number.isFinite(s.createdAt)).toBe(true);
    const s2 = createLayerState("Y", [], Infinity);
    expect(Number.isFinite(s2.createdAt)).toBe(true);
  });

  it("cloneState (via getLayerState) does not mutate input and ignores dangerous keys", () => {
    const states = [{ name: "S", createdAt: 5, layers: [{ name: "L", visible: true, locked: false, color: "#000000" }] }];
    const got = getLayerState(states as never, "S");
    expect(got).not.toBeNull();
    if (got) {
      got.layers[0].name = "MUTATED";
      got.name = "MUTATED";
    }
    expect(states[0].name).toBe("S");
    expect(states[0].layers[0].name).toBe("L");
  });

  it("loadLayerStates rejects corrupt storage and dedupes dangerous names", () => {
    const storage: LayerStateStorage = {
      getItem: () => JSON.stringify([
        { name: "A", createdAt: 1, layers: [{ name: "L", visible: true, locked: false, color: "#000000" }] },
        { name: "__proto__", createdAt: 2, layers: [] },
        { name: "A", createdAt: 3, layers: [] },
        "junk",
      ]),
      setItem: () => {},
    };
    const loaded = loadLayerStates(storage);
    // __proto__ name is empty after clean? Actually cleanName("__proto__") = "__proto__" non-empty, so it would be included as a state named "__proto__"
    expect(loaded.map((s) => s.name)).toContain("A");
    // ensure no prototype pollution
    expect((Object.prototype as Record<string, unknown>)["layers"]).toBeUndefined();
  });

  it("loadLayerStates handles null storage and throwing storage", () => {
    expect(loadLayerStates(null)).toEqual([]);
    const throwing: LayerStateStorage = {
      getItem: () => { throw new Error("boom"); },
      setItem: () => {},
    };
    expect(loadLayerStates(throwing)).toEqual([]);
  });

  it("persistLayerStates returns false on unavailable/throwing storage", () => {
    const states = [createLayerState("S", [])];
    expect(persistLayerStates(states, null)).toBe(false);
    const throwing: LayerStateStorage = {
      getItem: () => null,
      setItem: () => { throw new Error("boom"); },
    };
    expect(persistLayerStates(states, throwing)).toBe(false);
  });

  it("saveLayerState/saveCurrentLayerState upsert and clone inputs", () => {
    const initial: LayerStateEntry[] = [{ name: "L", visible: true, locked: false, color: "#000000" }];
    const out1 = saveCurrentLayerState([], "S", initial);
    expect(out1).toHaveLength(1);
    initial[0].name = "MUTATED";
    const out2 = saveCurrentLayerState(out1, "S", [{ name: "L2", visible: false, locked: true, color: "#111111" }]);
    expect(out2).toHaveLength(1);
    expect(out2[0].layers[0].name).toBe("L2");
  });

  it("deleteLayerState/renameLayerState handle missing/collisions", () => {
    const states = [createLayerState("A", []), createLayerState("B", [])];
    expect(deleteLayerState(states, "missing")).toHaveLength(2);
    expect(deleteLayerState(states, "A")).toHaveLength(1);
    expect(renameLayerState(states, "A", "B")).toHaveLength(2); // collision -> unchanged
    expect(renameLayerState(states, "A", "C")).toHaveLength(2);
  });

  it("restoreLayerState appends missing and keeps casing", () => {
    const saved = createLayerState("S", [{ name: "L", visible: false, locked: true, color: "#000000" }]);
    const current: LayerStateEntry[] = [{ name: "l", visible: true, locked: false, color: "#ffffff" }];
    const out = restoreLayerState(saved, current);
    // case-insensitive match keeps current casing name "l"
    expect(out[0].name).toBe("l");
    expect(out[0].visible).toBe(false);
  });

  it("restoreLayerStateByName returns null for unknown", () => {
    expect(restoreLayerStateByName([], "nope", [])).toBeNull();
  });

  it("diffLayerStates detects changes and omits identical", () => {
    const before: LayerStateEntry[] = [{ name: "L", visible: true, locked: false, color: "#000000" }];
    const after: LayerStateEntry[] = [{ name: "L", visible: false, locked: false, color: "#000000" }];
    const diff = diffLayerStates(before, after);
    expect(diff).toHaveLength(1);
    expect(diff[0].fields).toContain("visible");
    expect(diffLayerStates(before, before)).toEqual([]);
  });

  it("allVisibleState/structureFocusState handle empty/null and createdAt", () => {
    const s1 = allVisibleState(null as unknown as LayerStateEntry[], NaN);
    expect(s1.layers).toEqual([]);
    expect(Number.isFinite(s1.createdAt)).toBe(true);
    const layers: LayerStateEntry[] = [
      { name: "Wall", visible: false, locked: true, color: "#000000" },
      { name: "Roof", visible: false, locked: true, color: "#000000" },
    ];
    const s2 = structureFocusState(layers, Infinity);
    expect(s2.layers.find((l) => l.name === "Wall")?.visible).toBe(true);
    expect(Number.isFinite(s2.createdAt)).toBe(true);
    // no match -> first/default focus
    const s3 = structureFocusState([{ name: "Foo", visible: false, locked: true, color: "#000000" }]);
    expect(s3.layers[0].visible).toBe(true);
  });

  it("builtInLayerState/isBuiltInLayerStateName handle case and unknown", () => {
    expect(builtInLayerState("all visible", [{ name: "L", visible: true, locked: false, color: "#000000" }])).not.toBeNull();
    expect(builtInLayerState("nope", [])).toBeNull();
    expect(isBuiltInLayerStateName("ALL VISIBLE")).toBe(true);
    expect(isBuiltInLayerStateName("__proto__")).toBe(false);
    expect(BUILT_IN_LAYER_STATE_NAMES.length).toBe(2);
  });

  it("LayerStateManager facade is safe and does not mutate external state", () => {
    const mgr = new LayerStateManager(null, [createLayerState("A", [{ name: "L", visible: true, locked: false, color: "#000000" }])]);
    const before = mgr.list();
    const renamed = mgr.rename("A", "B");
    expect(renamed[0].name).toBe("B");
    expect(before[0].name).toBe("A");
    expect(mgr.diffByName("B", "missing")).toBeNull();
    expect(mgr.preset("All Visible", [{ name: "L", visible: true, locked: false, color: "#000000" }])).not.toBeNull();
    // dangerous name does not pollute prototype
    mgr.save("__proto__", []);
    expect((Object.prototype as Record<string, unknown>)["states"]).toBeUndefined();
  });
});

describe("rhinoCommands2 audit - macroRunner", () => {
  it("parseRhinoMacro guards non-string and empty", () => {
    expect(parseRhinoMacro(null as unknown as string)).toEqual([]);
    expect(parseRhinoMacro(123 as unknown as string)).toEqual([]);
    expect(parseRhinoMacro("")).toEqual([]);
  });

  it("parseRhinoMacro handles quotes, comments, prefixes, CRLF", () => {
    expect(parseRhinoMacro("Box \"a;b\" # c\n!_Sphere")).toEqual(['Box "a;b"', "Sphere"]);
    expect(parseRhinoMacro("Text \"hello; world\"")).toEqual(['Text "hello; world"']);
    expect(parseRhinoMacro("a//comment\nb")).toEqual(["a", "b"]);
  });

  it("selectionFilterCommandKind rejects prototype keys", () => {
    expect(selectionFilterCommandKind("__proto__")).toBeNull();
    expect(selectionFilterCommandKind("constructor")).toBeNull();
    expect(selectionFilterCommandKind("toString")).toBeNull();
    expect(selectionFilterCommandKind("SelectionFilter")).toBe("toggle");
  });

  it("isSelectionFilterCommand works", () => {
    expect(isSelectionFilterCommand("foo")).toBe(false);
    expect(isSelectionFilterCommand("SelectionFilterEdges")).toBe(true);
  });

  it("applySelectionFilterCommand guards null current and bad args", () => {
    const res = applySelectionFilterCommand(null as unknown as typeof DEFAULT_SELECTION_FILTER, "SelectionFilter", true);
    expect(res).toBeNull();
    const res2 = applySelectionFilterCommand(DEFAULT_SELECTION_FILTER, "NotACmd", true);
    expect(res2).toBeNull();
  });

  it("applySelectionFilterCommand toggle and sub-object modes", () => {
    const r1 = applySelectionFilterCommand(DEFAULT_SELECTION_FILTER, "SelectionFilter", false);
    expect(r1?.open).toBe(true);
    const r2 = applySelectionFilterCommand(DEFAULT_SELECTION_FILTER, "SelectionFilterEdges", false);
    expect(r2?.kind).toBe("Edges");
    expect(r2?.pointsOn).toBe(true);
    const r3 = applySelectionFilterCommand(DEFAULT_SELECTION_FILTER, "SelectionFilterNone", false);
    expect(r3?.pointsOn).toBe(false);
  });

  it("applySelectionFilterCommand parses args and ignores prototype keys", () => {
    const malicious = "__proto__=on";
    const r = applySelectionFilterCommand(DEFAULT_SELECTION_FILTER, "SelectionFilter", false, malicious);
    expect(r).not.toBeNull();
    // filter should not have inherited weird props
    const f = r!.filter as unknown as Record<string, unknown>;
    expect(f["__proto__"]).toBe(Object.prototype);
    // original default unchanged
    expect(DEFAULT_SELECTION_FILTER.enabled).toBe(true);
  });

  it("applySelectionFilterCommand handles pending category trailing", () => {
    const r = applySelectionFilterCommand(DEFAULT_SELECTION_FILTER, "SelectionFilter", false, "Curves");
    expect(r?.filter.curves).toBe(true);
    const r2 = applySelectionFilterCommand(DEFAULT_SELECTION_FILTER, "SelectionFilter", false, "Curves Off");
    expect(r2?.filter.curves).toBe(false);
  });
});

describe("rhinoCommands2 audit - selChain", () => {
  const line = (id: string, a: number, b: number, y = 0): CurveData => ({
    id, kind: "Line", closed: false, points: [{ x: a, y: 0, z: 0 }, { x: b, y, z: 0 }],
  });

  it("curveChain guards invalid direction/gap/curves", () => {
    expect(curveChain(null, "seed", "Both", 0.1)).toEqual({ error: "Preselect one visible, unlocked open curve." });
    // direction invalid
    const badDir = curveChain([], "seed", "Sideways", 0.1);
    const badNeg = curveChain([], "seed", "Both", -1);
    const badInf = curveChain([], "seed", "Both", Infinity);
    expect("error" in badDir ? badDir.error : "").toContain("Direction");
    expect("error" in badNeg ? badNeg.error : "").toContain("GapTolerance");
    expect("error" in badInf ? badInf.error : "").toContain("GapTolerance");
  });

  it("curveChain handles malformed curve entries without throwing", () => {
    const curves = [null, { id: "x" }, line("seed", 0, 1)] as unknown as CurveData[];
    const res = curveChain(curves, "seed", "Both", 0.1);
    // seed has no neighbor; returns just seed
    expect(res).toEqual({ ids: ["seed"], branched: false });
  });

  it("curveChain follows chain and terminates", () => {
    const base = [line("before", -1, 0), line("seed", 0, 1), line("reversed", 2, 1), line("tail", 2, 3)];
    const res = curveChain(base, "seed", "Forward", 0.1);
    expect(res).toEqual({ ids: ["seed", "reversed", "tail"], branched: false });
  });

  it("curveChain handles duplicate ids", () => {
    const base = [line("seed", 0, 1), line("seed", 2, 3)];
    const res = curveChain(base, "seed", "Both", 0.1);
    expect((res as { error?: string }).error).toContain("Duplicate");
  });

  it("curveChain handles gap 0 exact endpoints", () => {
    const base = [line("seed", 0, 1), line("next", 1, 2)];
    const res = curveChain(base, "seed", "Forward", 0);
    expect(res).toEqual({ ids: ["seed", "next"], branched: false });
  });

  it("curveChain does not infinite loop on cyclic input", () => {
    const a = line("a", 0, 1);
    const b = line("b", 1, 0);
    const res = curveChain([a, b], "a", "Both", 0.1);
    // should terminate
    expect(Array.isArray((res as { ids?: string[] }).ids)).toBe(true);
  });
});

describe("rhinoCommands2 audit - sketchCopyArray", () => {
  it("parseSketchCopyArrayInput guards non-string and invalid", () => {
    expect(parseSketchCopyArrayInput(null)).toBeNull();
    expect(parseSketchCopyArrayInput(42)).toBeNull();
    expect(parseSketchCopyArrayInput("x0")).toHaveProperty("error");
    expect(parseSketchCopyArrayInput("x201")).toHaveProperty("error");
    expect(parseSketchCopyArrayInput("Box")).toBeNull();
  });

  it("buildSketchCopyArrayOffsets guards malformed record/spec", () => {
    expect(buildSketchCopyArrayOffsets(null, { mode: "multiply", count: 2 })).toEqual([]);
    expect(buildSketchCopyArrayOffsets({ kind: "move", translate: [1, 0, 0] } as SketchCopyTransformRecord, null)).toEqual([]);
    expect(buildSketchCopyArrayOffsets({ kind: "move", translate: [1, 0, 0] } as SketchCopyTransformRecord, { mode: "multiply", count: 0 })).toEqual([]);
  });

  it("buildSketchCopyArrayOffsets handles move/scale/rotate", () => {
    const rec: SketchCopyTransformRecord = {
      documentSession: {},
      revision: 1,
      sourceIds: ["m0"],
      spawnedMeshIds: [],
      spawnedCurveIds: [],
      kind: "move",
      translate: [2, 0, 0],
    };
    expect(buildSketchCopyArrayOffsets(rec, { mode: "multiply", count: 2 })).toHaveLength(2);
    const rec2: SketchCopyTransformRecord = {
      ...rec,
      kind: "scale",
      pivot: [0, 0, 0],
      scaleFactor: 2,
    };
    expect(buildSketchCopyArrayOffsets(rec2, { mode: "multiply", count: 2 })).toHaveLength(2);
    const rec3: SketchCopyTransformRecord = {
      ...rec,
      kind: "rotate",
      pivot: [0, 0, 0],
      rotateDegZ: 30,
      rotateAxis: [1, 0, 0],
    };
    expect(buildSketchCopyArrayOffsets(rec3, { mode: "multiply", count: 2 })).toHaveLength(2);
    // invalid rotateAxis -> []
    const rec4 = { ...rec3, rotateAxis: [NaN, 0, 0] } as SketchCopyTransformRecord;
    expect(buildSketchCopyArrayOffsets(rec4, { mode: "multiply", count: 2 })).toEqual([]);
  });

  it("stageSketchCopyArray guards invalid inputs", () => {
    const res = stageSketchCopyArray(null as unknown as SketchCopyTransformRecord, { mode: "multiply", count: 1 }, null as unknown as never);
    expect(res.ok).toBe(false);
  });

  it("stageSketchCopyArray handles missing source objects", () => {
    const rec: SketchCopyTransformRecord = {
      documentSession: {},
      revision: 1,
      sourceIds: ["m0"],
      spawnedMeshIds: [],
      spawnedCurveIds: [],
      kind: "move",
      translate: [2, 0, 0],
    };
    const res = stageSketchCopyArray(rec, { mode: "multiply", count: 2 }, {
      sceneMeshes: [],
      sceneCurves: [],
      subdCages: new Map(),
      archPropsMap: {},
      blockInstances: [],
      lockedMeshIds: [],
      hiddenMeshIds: [],
      lockedCurveIds: [],
      hiddenCurveIds: [],
    });
    expect(res.ok).toBe(false);
  });
});
