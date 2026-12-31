/*
 * Q-22B: exact alias ranking + complete alias table, Rhino alias .txt
 * round-trip, group/block edit-mode helpers, and the v2 project fields
 * for groups/blocks/blockInstances/sunStudy/layerStates.
 */
import { describe, expect, it } from "vitest";
import {
  RHINO_COMMAND_CATALOG,
  findCommandSpec,
  suggestCommands,
} from "../rhino/commands";
import { formatRhinoAliasText, parseRhinoAliasText } from "../rhino/options";
import {
  computeDimmedIdsForEditMode,
  expandSelectionForGroupsAndBlocks,
  labelForEditContext,
  resolveDoubleClickTarget,
  syncBlockSiblingsDelta,
} from "../rhino/groupEdit";
import type { GroupEditContext } from "../rhino/groupEdit";
import {
  deserializeTomo3DProject,
  serializeTomo3DProject,
} from "../core/projectIO";

const NL = String.fromCharCode(10);
const firstName = (prefix: string, customAliases?: Record<string, string>) =>
  suggestCommands(prefix, 10, customAliases)[0]?.name;

/* ------------------------------------------------------------------ */
/* Exact alias ranking (Tier 1/2 beat every prefix match)              */
/* ------------------------------------------------------------------ */

describe("exact alias ranking", () => {
  it("resolves Save and SaveProject before clipping commands without accepting an unfinished prefix", () => {
    for (const text of ["Save", "saveproject", "SAVE"]) {
      expect(firstName(text)).toBe("Save");
      expect(findCommandSpec(text)?.name).toBe("Save");
    }
    expect(firstName("SaveProje")).toBe("Save");
    expect(findCommandSpec("SaveProje")).toBeNull();
    expect(findCommandSpec("SaveAs")?.name).toBe("SaveAs");
  });
  it("m resolves to Move first", () => {
    expect(firstName("m")).toBe("Move");
  });
  it("c resolves to Copy first (not Circle)", () => {
    expect(firstName("c")).toBe("Copy");
  });
  it("g resolves to Group first", () => {
    expect(firstName("g")).toBe("Group");
  });
  it("gg resolves to Group first", () => {
    expect(firstName("gg")).toBe("Group");
  });
  it("u resolves to Undo first", () => {
    expect(firstName("u")).toBe("Undo");
  });
  it("z resolves to Zoom first", () => {
    expect(firstName("z")).toBe("Zoom");
  });
  it("s resolves to Snap first", () => {
    expect(firstName("s")).toBe("Snap");
  });
  it("S (uppercase) resolves to Snap first", () => {
    expect(firstName("S")).toBe("Snap");
  });
  it("Ci resolves to Circle first", () => {
    expect(firstName("Ci")).toBe("Circle");
  });
  it("ZE resolves to ZoomExtents first", () => {
    expect(firstName("ZE")).toBe("ZoomExtents");
  });
  it("ZEA resolves to ZoomExtents first", () => {
    expect(firstName("ZEA")).toBe("ZoomExtents");
  });
  it("ZSA resolves to ZoomSelected first", () => {
    expect(firstName("ZSA")).toBe("ZoomSelected");
  });
  it("zz resolves to ZoomSelected first", () => {
    expect(firstName("zz")).toBe("ZoomSelected");
  });
  it("ZT resolves to ZoomTarget first", () => {
    expect(firstName("ZT")).toBe("ZoomTarget");
  });
  it("sc resolves to Scale1D first (not Scale)", () => {
    expect(firstName("sc")).toBe("Scale1D");
  });
  it("sc3 resolves to Scale first", () => {
    expect(firstName("sc3")).toBe("Scale");
  });
  it("W resolves to SelWindow first", () => {
    expect(firstName("W")).toBe("SelWindow");
  });
  it("P resolves to Planar first", () => {
    expect(firstName("P")).toBe("Planar");
  });
  it("O resolves to Ortho first", () => {
    expect(firstName("O")).toBe("Ortho");
  });
  it("findCommandSpec('C') is Copy, not Circle", () => {
    expect(findCommandSpec("C")?.name).toBe("Copy");
    expect(findCommandSpec("Circle")?.name).toBe("Circle");
  });
  it("an exact custom alias beats the builtin table (Tier 1)", () => {
    expect(firstName("m", { m: "Mirror" })).toBe("Mirror");
  });
  it("custom alias keys match case-insensitively", () => {
    expect(firstName("MYM", { mym: "Move" })).toBe("Move");
    expect(firstName("mym", { MYM: "Move" })).toBe("Move");
  });
  it("a custom alias may target another alias token", () => {
    expect(firstName("mm", { mm: "MI" })).toBe("Mirror");
  });
});

const ALIAS_TABLE: Array<[string, string]> = [
  ["arr", "ArrayCrv"],
  ["Break", "DeleteSubCrv"],
  ["C", "Copy"],
  ["COff", "CurvatureGraphOff"],
  ["COn", "CurvatureGraph"],
  ["DisplayAttrsMgr", "DisplayModes"],
  ["et", "Extend"],
  ["ex", "Explode"],
  ["G", "Group"],
  ["gg", "Group"],
  ["gh", "Grasshopper"],
  ["M", "Move"],
  ["Mi3", "Mirror"],
  ["O", "Ortho"],
  ["op", "Options"],
  ["P", "Planar"],
  ["POff", "PointsOff"],
  ["POn", "PointsOn"],
  ["qq", "PushPull"],
  ["ro3", "Rotate3D"],
  ["S", "Snap"],
  ["sc", "Scale1D"],
  ["sc3", "Scale"],
  ["shows", "ShowSelected"],
  ["sr", "Plane"],
  ["srf", "PlanarSrf"],
  ["ss", "SelLast"],
  ["U", "Undo"],
  ["unls", "UnlockSelected"],
  ["view", "View"],
  ["W", "SelWindow"],
  ["xyz", "SetPt"],
  ["Z", "Zoom"],
  ["ZE", "ZoomExtents"],
  ["ZEA", "ZoomExtents"],
  ["ZSA", "ZoomSelected"],
  ["zz", "ZoomSelected"],
  ["ZT", "ZoomTarget"],
  ["Ci", "Circle"],
  ["Cir", "Circle"],
];

describe("complete builtin alias table", () => {
  for (const [alias, target] of ALIAS_TABLE) {
    it(`alias ${alias} resolves to ${target} and ranks it first`, () => {
      expect(findCommandSpec(alias)?.name).toBe(target);
      expect(firstName(alias)).toBe(target);
    });
  }
});

/* ------------------------------------------------------------------ */
/* Suggestion tiers 3-5, limits, dedupe                                */
/* ------------------------------------------------------------------ */

describe("suggestion tiers", () => {
  it("name-prefix tier keeps catalog order (Scale before Scale1D)", () => {
    const names = suggestCommands("sca", 10).map((s) => s.name);
    expect(names[0]).toBe("Scale");
    expect(names[1]).toBe("Scale1D");
  });
  it("custom-alias prefix tier surfaces the custom target first for 'my'", () => {
    expect(firstName("my", { mymove: "Move" })).toBe("Move");
  });
  it("substring tier still finds Move for 'ove'", () => {
    expect(suggestCommands("ove", 10).map((s) => s.name)).toContain("Move");
  });
  it("substring tier still finds Copy for 'opy'", () => {
    expect(suggestCommands("opy", 10).map((s) => s.name)).toContain("Copy");
  });
  it("respects the limit", () => {
    expect(suggestCommands("s", 3)).toHaveLength(3);
    expect(suggestCommands("s", 1)).toHaveLength(1);
  });
  it("limit 0 returns no suggestions", () => {
    expect(suggestCommands("m", 0)).toEqual([]);
  });
  it("empty prefix returns the head of the catalog", () => {
    const out = suggestCommands("", 5);
    expect(out).toHaveLength(5);
    expect(out[0]?.name).toBe(RHINO_COMMAND_CATALOG[0]?.name);
  });
  it("never duplicates a command within one suggestion list", () => {
    const names = suggestCommands("s", 50).map((s) => s.name);
    expect(new Set(names).size).toBe(names.length);
  });
  it("works without custom aliases", () => {
    expect(() => suggestCommands("mov")).not.toThrow();
    expect(firstName("mov")).toBe("Move");
  });
});

describe("catalog integrity for the Q-22B additions", () => {
  it("contains each new command exactly once", () => {
    for (const name of ["Zoom", "ZoomTarget", "DisplayModes", "Planar", "Snap", "SelWindow"]) {
      expect(RHINO_COMMAND_CATALOG.filter((s) => s.name === name)).toHaveLength(1);
    }
  });
  it("Circle no longer claims C; Copy does", () => {
    const circle = RHINO_COMMAND_CATALOG.find((s) => s.name === "Circle");
    const copy = RHINO_COMMAND_CATALOG.find((s) => s.name === "Copy");
    expect(circle?.aliases.map((a) => a.toLowerCase())).not.toContain("c");
    expect(copy?.aliases).toContain("C");
  });
  it("Show no longer claims S; Snap does", () => {
    const show = RHINO_COMMAND_CATALOG.find((s) => s.name === "Show");
    const snap = RHINO_COMMAND_CATALOG.find((s) => s.name === "Snap");
    expect(show?.aliases.map((a) => a.toLowerCase())).not.toContain("s");
    expect(snap?.aliases).toContain("S");
  });
  it("Scale claims sc3 (not SC); Scale1D claims sc", () => {
    const scale = RHINO_COMMAND_CATALOG.find((s) => s.name === "Scale");
    const scale1d = RHINO_COMMAND_CATALOG.find((s) => s.name === "Scale1D");
    expect(scale?.aliases).toContain("sc3");
    expect(scale?.aliases.map((a) => a.toLowerCase())).not.toContain("sc");
    expect(scale1d?.aliases).toContain("sc");
  });
});

/* ------------------------------------------------------------------ */
/* Rhino alias .txt import/export                                      */
/* ------------------------------------------------------------------ */

describe("parseRhinoAliasText / formatRhinoAliasText", () => {
  it("parses alias=macro lines", () => {
    expect(parseRhinoAliasText(["m=Move", "c=Copy"].join(NL))).toEqual({ m: "Move", c: "Copy" });
  });
  it("parses whitespace, tab, comma and arrow separators", () => {
    const text = ["a Box", "b" + String.fromCharCode(9) + "Circle", "d,Delete", "e -> Exists"].join(NL);
    expect(parseRhinoAliasText(text)).toEqual({ a: "Box", b: "Circle", d: "Delete", e: "Exists" });
  });
  it("ignores blank lines and # / ; comment lines", () => {
    const text = ["# aliases", "", "; another comment", "m=Move"].join(NL);
    expect(parseRhinoAliasText(text)).toEqual({ m: "Move" });
  });
  it("later duplicate alias definitions win", () => {
    expect(parseRhinoAliasText(["m=Move", "m=Mirror"].join(NL))).toEqual({ m: "Mirror" });
  });
  it("preserves a leading ! macro prefix", () => {
    expect(parseRhinoAliasText("m=!Move")).toEqual({ m: "!Move" });
  });
  it("strips a trailing ; comment from the macro", () => {
    expect(parseRhinoAliasText("m=Move ; main move")).toEqual({ m: "Move" });
  });
  it("strips surrounding quotes from the macro", () => {
    expect(parseRhinoAliasText('m="Move"')).toEqual({ m: "Move" });
  });
  it("skips lines without a macro", () => {
    expect(parseRhinoAliasText(["lonely", "x=", "m=Move"].join(NL))).toEqual({ m: "Move" });
  });
  it("parses empty / comment-only text to {}", () => {
    expect(parseRhinoAliasText("")).toEqual({});
    expect(parseRhinoAliasText("# nothing here")).toEqual({});
  });
  it("formats sorted alias=macro lines with a trailing newline", () => {
    expect(formatRhinoAliasText({ c: "Copy", m: "Move" })).toBe(["c=Copy", "m=Move", ""].join(NL));
  });
  it("round-trips format -> parse", () => {
    const aliases = { m: "Move", ZE: "ZoomExtents", mybox: "!Box" };
    expect(parseRhinoAliasText(formatRhinoAliasText(aliases))).toEqual(aliases);
  });
  it("formats an empty alias table as an empty string", () => {
    expect(formatRhinoAliasText({})).toBe("");
  });
});

/* ------------------------------------------------------------------ */
/* Group / block edit-mode helpers                                     */
/* ------------------------------------------------------------------ */

const groups = [
  { name: "G1", ids: ["a", "b", "c"] },
  { name: "G2", memberIds: ["x", "y"] },
];
const blockInstances = [
  { id: "i1", blockName: "Chair", objectIds: ["m1", "m2"] },
  { instanceId: "i2", blockName: "Chair", memberIds: ["m3", "m4"] },
  { id: "i3", blockName: "Table", objectIds: ["t1"] },
];
const groupCtx: GroupEditContext = { kind: "group", name: "G1", memberIds: ["a", "b", "c"] };
const blockCtx: GroupEditContext = {
  kind: "block",
  instanceId: "i1",
  blockName: "Chair",
  memberIds: ["m1", "m2"],
};

describe("expandSelectionForGroupsAndBlocks", () => {
  it("expands a group member to the whole group outside edit mode", () => {
    expect(expandSelectionForGroupsAndBlocks(["b"], groups, blockInstances, null)).toEqual(["b", "a", "c"]);
  });
  it("expands a block member to the whole instance outside edit mode", () => {
    expect(expandSelectionForGroupsAndBlocks(["m2"], groups, blockInstances, null)).toEqual(["m2", "m1"]);
  });
  it("unions group and block expansion for an object in both", () => {
    const both = [{ name: "GB", ids: ["m2", "z"] }];
    expect(expandSelectionForGroupsAndBlocks(["m2"], both, blockInstances, null)).toEqual(["m2", "z", "m1"]);
  });
  it("leaves ungrouped, unblocked ids untouched", () => {
    expect(expandSelectionForGroupsAndBlocks(["solo"], groups, blockInstances, null)).toEqual(["solo"]);
  });
  it("does not expand inside an active edit context", () => {
    expect(expandSelectionForGroupsAndBlocks(["a"], groups, blockInstances, groupCtx)).toEqual(["a"]);
  });
  it("restricts clicks outside the edit context to nothing", () => {
    expect(expandSelectionForGroupsAndBlocks(["x"], groups, blockInstances, groupCtx)).toEqual([]);
  });
  it("dedupes repeated clicked ids", () => {
    expect(expandSelectionForGroupsAndBlocks(["a", "a"], groups, blockInstances, null)).toEqual(["a", "b", "c"]);
  });
});

describe("resolveDoubleClickTarget", () => {
  it("enters group edit on a group member", () => {
    expect(resolveDoubleClickTarget("b", groups, blockInstances, null)).toEqual({
      kind: "group",
      name: "G1",
      memberIds: ["a", "b", "c"],
    });
  });
  it("enters block edit on a block member (id spelling)", () => {
    expect(resolveDoubleClickTarget("m2", groups, blockInstances, null)).toEqual({
      kind: "block",
      instanceId: "i1",
      blockName: "Chair",
      memberIds: ["m1", "m2"],
    });
  });
  it("enters block edit with the instanceId spelling", () => {
    const ctx = resolveDoubleClickTarget("m4", groups, blockInstances, null);
    expect(ctx?.kind).toBe("block");
    if (ctx?.kind === "block") expect(ctx.instanceId).toBe("i2");
  });
  it("exits edit mode on an empty-space double-click", () => {
    expect(resolveDoubleClickTarget(null, groups, blockInstances, groupCtx)).toBeNull();
  });
  it("exits edit mode on a double-click outside the context", () => {
    expect(resolveDoubleClickTarget("x", groups, blockInstances, groupCtx)).toBeNull();
  });
  it("stays in edit mode on a double-click inside the context", () => {
    expect(resolveDoubleClickTarget("c", groups, blockInstances, groupCtx)).toEqual(groupCtx);
  });
  it("returns the active context for an ungrouped member inside it", () => {
    const ctx: GroupEditContext = { kind: "group", name: "Custom", memberIds: ["q"] };
    expect(resolveDoubleClickTarget("q", groups, blockInstances, ctx)).toEqual(ctx);
  });
  it("returns null for an ungrouped hit with no active edit", () => {
    expect(resolveDoubleClickTarget("solo", groups, blockInstances, null)).toBeNull();
  });
});

describe("computeDimmedIdsForEditMode / labelForEditContext", () => {
  it("dims nothing when not editing", () => {
    expect(computeDimmedIdsForEditMode(["a", "b"], null)).toEqual([]);
  });
  it("dims every mesh outside the group context, in order", () => {
    expect(computeDimmedIdsForEditMode(["a", "z", "b", "y", "c"], groupCtx)).toEqual(["z", "y"]);
  });
  it("dims every mesh outside the block context", () => {
    expect(computeDimmedIdsForEditMode(["m1", "m3", "t1"], blockCtx)).toEqual(["m3", "t1"]);
  });
  it("labels group, block and null contexts", () => {
    expect(labelForEditContext(groupCtx)).toBe("G1");
    expect(labelForEditContext(blockCtx)).toBe("Chair");
    expect(labelForEditContext(null)).toBeNull();
  });
});

describe("syncBlockSiblingsDelta", () => {
  const meshes = [
    { id: "m1", positions: [[0, 0, 0]] },
    { id: "m3", positions: [[5, 0, 0]] },
    { id: "m4", positions: [[6, 0, 0]] },
    { id: "t1", positions: [[9, 9, 9]] },
  ];
  it("translates sibling instances of the same block only", () => {
    const out = syncBlockSiblingsDelta(meshes, blockInstances, blockCtx, { translate: [10, 0, 0] });
    expect(out[0].positions).toEqual([[0, 0, 0]]);
    expect(out[1].positions).toEqual([[15, 0, 0]]);
    expect(out[2].positions).toEqual([[16, 0, 0]]);
    expect(out[3].positions).toEqual([[9, 9, 9]]);
  });
  it("does not mutate the input meshes", () => {
    syncBlockSiblingsDelta(meshes, blockInstances, blockCtx, { translate: [1, 1, 1] });
    expect(meshes[1].positions).toEqual([[5, 0, 0]]);
  });
  it("is a no-op outside block edit mode", () => {
    expect(syncBlockSiblingsDelta(meshes, blockInstances, null, { translate: [1, 0, 0] })[1].positions).toEqual([[5, 0, 0]]);
    expect(syncBlockSiblingsDelta(meshes, blockInstances, groupCtx, { translate: [1, 0, 0] })[1].positions).toEqual([[5, 0, 0]]);
  });
  it("rotates sibling points about the pivot", () => {
    const out = syncBlockSiblingsDelta(
      [{ id: "m3", positions: [[1, 0, 0]] }],
      blockInstances,
      blockCtx,
      { rotateDeg: [0, 0, 90] },
    );
    expect(out[0].positions[0][0]).toBeCloseTo(0, 10);
    expect(out[0].positions[0][1]).toBeCloseTo(1, 10);
  });
  it("scales sibling points about the pivot", () => {
    const out = syncBlockSiblingsDelta(
      [{ id: "m3", positions: [[2, 0, 0]] }],
      blockInstances,
      blockCtx,
      { scale: [2, 1, 1], pivot: [1, 0, 0] },
    );
    expect(out[0].positions).toEqual([[3, 0, 0]]);
  });
  it("also transforms curve points of siblings", () => {
    const curves = [{ id: "m4", points: [[0, 0, 0], [1, 0, 0]] }];
    const out = syncBlockSiblingsDelta(curves, blockInstances, blockCtx, { translate: [0, 2, 0] });
    expect(out[0].points).toEqual([[0, 2, 0], [1, 2, 0]]);
  });
  it("never touches ids that belong to the edited instance", () => {
    const shared = [
      { id: "iA", blockName: "Chair", objectIds: ["m1"] },
      { id: "iB", blockName: "Chair", objectIds: ["m1", "m2"] },
    ];
    const ctx: GroupEditContext = { kind: "block", instanceId: "iA", blockName: "Chair", memberIds: ["m1"] };
    const out = syncBlockSiblingsDelta(
      [{ id: "m1", positions: [[0, 0, 0]] }, { id: "m2", positions: [[1, 0, 0]] }],
      shared,
      ctx,
      { translate: [5, 0, 0] },
    );
    expect(out[0].positions).toEqual([[0, 0, 0]]);
    expect(out[1].positions).toEqual([[6, 0, 0]]);
  });
});

/* ------------------------------------------------------------------ */
/* Project v2: groups / blocks / blockInstances / sunStudy / layers   */
/* ------------------------------------------------------------------ */

describe("projectIO Q-22B fields", () => {
  // Block instances must point to both a definition and live scene geometry.
  const leg = (id: string, x = 0, y = 0, z = 0, height = 1) => ({
    id, kind: "Line" as const, closed: false,
    points: [{ x, y, z }, { x, y, z: z + height }],
  });
  const state = {
    name: "Q22B",
    curves: [leg("a", 1, 2, 3, 2), leg("b", 4)],
    groups: [{ name: "G1", ids: ["a", "b"] }],
    blocks: [{ name: "Chair", basePoint: [0, 0, 0] as [number, number, number], meshes: [], curves: [leg("chair-leg")] }],
    blockInstances: [
      {
        id: "i1",
        blockName: "Chair",
        insertion: [1, 2, 3] as [number, number, number],
        scale: 2,
        angleDeg: 45,
        objectIds: ["a"],
      },
    ],
    sunStudy: {
      latitudeDeg: 31.2,
      latitude: 31.2,
      longitudeDeg: 121.47,
      month: 3,
      day: 4,
      solarHour: 10,
      hour: 10,
      northAngleDeg: 15,
      northAngle: 15,
      shadows: true,
      city: "",
    },
    layerStates: [
      { name: "Mine", createdAt: 123, layers: [{ name: "Default", visible: false, locked: true, color: "#ff0000" }] },
    ],
  };

  it("serializes groups/blocks/blockInstances/sunStudy/layerStates", () => {
    const text = serializeTomo3DProject(state);
    const parsed = JSON.parse(text) as Record<string, unknown>;
    expect(parsed["groups"]).toBeDefined();
    expect(parsed["blocks"]).toBeDefined();
    expect(parsed["blockInstances"]).toBeDefined();
    expect(parsed["sunStudy"]).toBeDefined();
    expect(parsed["layerStates"]).toBeDefined();
  });

  it("round-trips groups with both ids and memberIds", () => {
    const res = deserializeTomo3DProject(serializeTomo3DProject(state));
    expect(res.ok).toBe(true);
    if (!res.ok) return;
    expect(res.project.groups?.[0]?.name).toBe("G1");
    expect(res.project.groups?.[0]?.ids).toEqual(["a", "b"]);
    expect(res.project.groups?.[0]?.memberIds).toEqual(["a", "b"]);
  });

  it("round-trips block instances (id/instanceId, insertion, scale, angle)", () => {
    const res = deserializeTomo3DProject(serializeTomo3DProject(state));
    expect(res.ok).toBe(true);
    if (!res.ok) return;
    const inst = res.project.blockInstances?.[0];
    expect(inst?.id).toBe("i1");
    expect(inst?.instanceId).toBe("i1");
    expect(inst?.blockName).toBe("Chair");
    expect(inst?.insertion).toEqual([1, 2, 3]);
    expect(inst?.scale).toBe(2);
    expect(inst?.angleDeg).toBe(45);
    expect(inst?.objectIds).toEqual(["a"]);
  });

  it("round-trips blocks, sun study and layer states", () => {
    const res = deserializeTomo3DProject(serializeTomo3DProject(state));
    expect(res.ok).toBe(true);
    if (!res.ok) return;
    expect(res.project.blocks?.[0]?.name).toBe("Chair");
    expect(res.project.sunStudy?.latitudeDeg).toBe(31.2);
    expect(res.project.sunStudy?.longitudeDeg).toBe(121.47);
    expect(res.project.sunStudy?.month).toBe(3);
    expect(res.project.layerStates?.[0]?.name).toBe("Mine");
    expect(res.project.layerStates?.[0]?.layers?.[0]?.locked).toBe(true);
  });

  it("old v2 files without the new fields still open (fields undefined)", () => {
    const old = JSON.stringify({
      schemaVersion: 2,
      app: "TOMO3D",
      name: "Old",
      meshes: [],
      curves: [],
      layers: [{ name: "Default", visible: true, locked: false, color: "#ffffff", linetype: "Continuous", plotWeight: 0 }],
      activeLayer: "Default",
      blueprint: { name: "Old", nodes: [], wires: [] },
    });
    const res = deserializeTomo3DProject(old);
    expect(res.ok).toBe(true);
    if (!res.ok) return;
    expect(res.project.groups).toBeUndefined();
    expect(res.project.blocks).toBeUndefined();
    expect(res.project.blockInstances).toBeUndefined();
    expect(res.project.sunStudy).toBeUndefined();
    expect(res.project.layerStates).toBeUndefined();
  });

  it("accepts group memberIds and instance instanceId spellings on load", () => {
    const raw = JSON.stringify({
      schemaVersion: 2,
      app: "TOMO3D",
      name: "Spellings",
      meshes: [],
      curves: [leg("a", 2), leg("b", 4), leg("m1")],
      blocks: state.blocks,
      layers: [{ name: "Default", visible: true, locked: false, color: "#ffffff", linetype: "Continuous", plotWeight: 0 }],
      activeLayer: "Default",
      blueprint: { name: "Spellings", nodes: [], wires: [] },
      groups: [{ name: "GG", memberIds: ["a", 7, "a", "b"] }],
      blockInstances: [{ instanceId: "inst9", blockName: "Chair", insertion: [0, 0, 0], scale: 1, angleDeg: 0, memberIds: ["m1"] }],
    });
    const res = deserializeTomo3DProject(raw);
    expect(res.ok).toBe(true);
    if (!res.ok) return;
    expect(res.project.groups?.[0]?.ids).toEqual(["a", "b"]);
    expect(res.project.blockInstances?.[0]?.id).toBe("inst9");
    expect(res.project.blockInstances?.[0]?.objectIds).toEqual(["m1"]);
  });

  it("still migrates a bare v1 blueprint graph", () => {
    const res = deserializeTomo3DProject(JSON.stringify({ name: "V1", nodes: [], wires: [] }));
    expect(res.ok).toBe(true);
    if (!res.ok) return;
    expect(res.migratedFromV1).toBe(true);
    expect(res.project.groups).toBeUndefined();
  });

  it("serializeTomo3DProject(undefined) never throws", () => {
    expect(() => serializeTomo3DProject(undefined)).not.toThrow();
  });
});
