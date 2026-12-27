import { describe, expect, it } from "vitest";
import {
  OBJECT_CONTEXT_COMMANDS,
  VIEW_CONTEXT_COMMANDS,
  contextTargetCommands,
  planContextTarget,
  type ContextSelection,
} from "./contextTarget";

const group = { meshIds: ["wall"], curveIds: ["edge"] };
const hit = { kind: "picked", type: "mesh", id: "wall", owner: group } as const;
const previous = { meshIds: ["other"], curveIds: ["wall"] };
const objectCommands = ["Group", "Ungroup", "Hide", "Lock", "Delete", "ZoomSelected", "SelNone"];

describe("SketchUp context targets", () => {
  it("offers view commands on blank space even with an old selection", () => {
    expect(VIEW_CONTEXT_COMMANDS).toEqual(["Show", "ZoomExtents", "UndoView"]);
    expect(contextTargetCommands(planContextTarget({ kind: "view" }, previous), previous))
      .toEqual(["Show", "ZoomExtents", "UndoView"]);
  });

  it("never treats blocked foreground or an invalid owner as a miss or an old target", () => {
    for (const target of [
      { kind: "blocked" } as const,
      { ...hit, owner: previous },
      { ...hit, owner: { meshIds: ["wall", "wall"], curveIds: [] } },
      { ...hit, id: "", owner: { meshIds: [""], curveIds: [] } },
    ]) {
      const plan = planContextTarget(target, previous);
      expect(plan.kind).toBe("blocked");
      expect(contextTargetCommands(plan, previous)).toEqual([]);
    }
  });

  it("requires the full replacement across both entity kinds before granting commands", () => {
    const plan = planContextTarget(hit, previous);
    expect(plan).toMatchObject({ kind: "picked", action: "replace", selection: group });
    expect(contextTargetCommands(plan, previous)).toEqual([]);
    expect(contextTargetCommands(plan, { meshIds: ["wall"], curveIds: [] })).toEqual([]);
    expect(contextTargetCommands(plan, group)).toEqual(objectCommands);
  });

  it("preserves an already selected mixed group and rejects stale live selections", () => {
    const selected: ContextSelection = { meshIds: ["wall", "roof"], curveIds: ["edge"] };
    const plan = planContextTarget({ ...hit, type: "curve", id: "edge" }, selected);
    expect(plan).toMatchObject({ kind: "picked", action: "keep", selection: selected });
    expect(contextTargetCommands(plan, { meshIds: ["roof", "wall"], curveIds: ["edge"] })).toEqual(objectCommands);
    expect(contextTargetCommands(plan, { meshIds: ["wall", "wall"], curveIds: ["edge"] })).toEqual([]);
    expect(contextTargetCommands(plan, group)).toEqual([]);
  });

  it("grants exact-selection object commands only when live exact selection exists", () => {
    expect(OBJECT_CONTEXT_COMMANDS).toEqual(objectCommands);
    expect(contextTargetCommands({ kind: "exact" }, previous, true)).toEqual(objectCommands);
    expect(contextTargetCommands({ kind: "exact" }, previous, false)).toEqual([]);
  });
});
