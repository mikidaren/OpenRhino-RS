import { expect, it, describe } from "vitest";
import type { CurveData } from "../types/blueprint";
import {
  beginChamfer,
  changeChamfer,
  finishChamfer,
  pickChamferLine,
  previewChamfer,
} from "./chamferCommand";
import {
  EMPTY_COMMAND_USAGE,
  rankSuggestedCommands,
  recordCommandUsage,
  resolveFastAutocompleteCommand,
} from "./commandAutocompleteRank";
import { explicitTwist } from "./explicitTwist";
import { lockFacePlane } from "./facePlane";
import {
  beginFillet,
  changeFillet,
  finishFillet,
  pickFilletLine,
  previewFillet,
} from "./filletCommand";
import { makeBox } from "../core/geometry/meshBuilders";
import { extractCoplanarFaceRegion } from "./arch";
import type { Pt } from "../core/geometry/math";

const lineA: CurveData = { id: "a", name: "A", kind: "Line", closed: false, layer: "Walls", points: [{ x: 0, y: 0, z: 8 }, { x: 12, y: 0, z: 8 }] };
const lineB: CurveData = { id: "b", name: "B", kind: "Line", closed: false, layer: "Walls", points: [{ x: 0, y: 6, z: 8 }, { x: 0, y: 0, z: 8 }] };

describe("chamferCommand audit", () => {
  it("handles null/undefined selected without throwing", () => {
    const out = beginChamfer(null as any, "", "mm", false);
    expect(out.status).toBe("continue");
  });
  it("rejects zero/negative distances", () => {
    const out = beginChamfer([lineA, lineB], "DistanceA=0 DistanceB=1", "mm", true);
    expect(out.status).toBe("cancel");
    const out2 = beginChamfer([lineA, lineB], "DistanceA=-5 DistanceB=1", "mm", true);
    expect(out2.status).toBe("cancel");
  });
  it("previewChamfer handles null session", () => {
    const r = previewChamfer(null as any);
    expect(r.ok).toBe(false);
  });
  it("changeChamfer handles null session", () => {
    const out = changeChamfer(null as any, "1,2", "mm");
    expect(out.status).toBe("cancel");
  });
  it("finishChamfer handles null session", () => {
    const out = finishChamfer(null as any);
    expect(out.status).toBe("cancel");
  });
  it("pickChamferLine handles null session", () => {
    const out = pickChamferLine(null as any, lineA, [0, 0, 0]);
    expect(out.status).toBe("cancel");
  });
  it("pickChamferLine handles non-finite hit", () => {
    const first = beginChamfer([], "", "mm", false).session!;
    const out = pickChamferLine(first, lineA, [NaN, 0, 0]);
    expect(out).toBeDefined();
  });
});

describe("commandAutocompleteRank audit", () => {
  it("empty query returns specs unchanged", () => {
    const specs = [{ name: "Move", aliases: [] } as any];
    const out = rankSuggestedCommands("", specs, EMPTY_COMMAND_USAGE);
    expect(out).toEqual(specs);
  });
  it("handles null specs/query", () => {
    const out = rankSuggestedCommands(null as any, null as any, null as any);
    expect(Array.isArray(out)).toBe(true);
  });
  it("resolveFastAutocompleteCommand empty input", () => {
    expect(resolveFastAutocompleteCommand("", [], undefined, undefined)).toBe("");
  });
  it("handles prototype keys in usage counts", () => {
    const usage = recordCommandUsage("__proto__", EMPTY_COMMAND_USAGE);
    expect(() => rankSuggestedCommands("mo", [{ name: "Move", aliases: [] } as any], usage)).not.toThrow();
  });
  it("handles regex metacharacters in prefix", () => {
    const specs = [{ name: "Move", aliases: [] } as any];
    expect(() => rankSuggestedCommands(".*", specs, EMPTY_COMMAND_USAGE)).not.toThrow();
    const out = resolveFastAutocompleteCommand(".*", specs);
    expect(typeof out).toBe("string");
  });
  it("recordCommandUsage handles empty name", () => {
    const out = recordCommandUsage("", EMPTY_COMMAND_USAGE);
    expect(out).toBeDefined();
  });
  it("recordCommandUsage handles null", () => {
    const out = recordCommandUsage(null as any, EMPTY_COMMAND_USAGE);
    expect(out).toBeDefined();
  });
});

describe("explicitTwist audit", () => {
  it("handles null args", () => {
    expect(explicitTwist(null as any, {})).toBeNull();
  });
  it("handles null options", () => {
    expect(explicitTwist("", null as any)).toBeNull();
  });
  it("rejects NaN/Infinity angle", () => {
    expect(explicitTwist("Angle=NaN", {})).toBeNull();
    expect(explicitTwist("Angle=Infinity", {})).toBeNull();
    expect(explicitTwist("", { Angle: "1e309" })).toBeNull();
  });
  it("rejects bad axis", () => {
    expect(explicitTwist("Angle=45 Axis=0,0,0", {})).toBeNull();
    expect(explicitTwist("Angle=45 Axis=1,0,0", {})).toBeNull();
  });
  it("handles prototype keys in options", () => {
    const opts = Object.create(null);
    opts.__proto__ = "45";
    expect(() => explicitTwist("", opts)).not.toThrow();
  });
});

describe("facePlane audit", () => {
  it("lockFacePlane handles null source/face", () => {
    expect(lockFacePlane(null as any, null as any, () => true)).toBeUndefined();
  });
  it("lockFacePlane handles non-function current", () => {
    const mesh = makeBox(1, 1, 1, { x: 0, y: 0, z: 0 });
    const face = extractCoplanarFaceRegion(mesh, 0)!;
    expect(lockFacePlane(mesh, face, null as any)).toBeUndefined();
  });
  it("lockFacePlane handles bad face normal", () => {
    const mesh = makeBox(1, 1, 1, { x: 0, y: 0, z: 0 });
    const face = extractCoplanarFaceRegion(mesh, 0)!;
    const badFace = { ...face, normal: [NaN, 0, 0] as any };
    expect(lockFacePlane(mesh, badFace, () => true)).toBeUndefined();
  });
  it("intersect handles non-finite inputs", () => {
    const mesh = makeBox(1, 1, 1, { x: 0, y: 0, z: 0 });
    const face = extractCoplanarFaceRegion(mesh, 0)!;
    const plane = lockFacePlane(mesh, face, () => true)!;
    expect(plane).toBeDefined();
    expect(plane.intersect([NaN, 0, 0], [1, 0, 0])).toBeUndefined();
  });
  it("fourthCorner handles non-finite points", () => {
    const mesh = makeBox(1, 1, 1, { x: 0, y: 0, z: 0 });
    const face = extractCoplanarFaceRegion(mesh, 0)!;
    const plane = lockFacePlane(mesh, face, () => true)!;
    expect(plane.fourthCorner([[NaN, 0, 0], [1, 0, 0], [1, 1, 0]])).toBeUndefined();
  });
});

describe("filletCommand audit", () => {
  it("handles null selected/options", () => {
    const out = beginFillet(null as any, null as any, "mm", false);
    expect(out).toBeDefined();
  });
  it("rejects zero/negative radius", () => {
    const out = beginFillet([], { Radius: "0" }, "mm", true);
    expect(out.status).toBe("cancel");
    const out2 = beginFillet([], { Radius: "-5" }, "mm", true);
    expect(out2.status).toBe("cancel");
  });
  it("previewFillet handles null session", () => {
    const r = previewFillet(null as any);
    expect(r.ok).toBe(false);
  });
  it("changeFillet handles null session", () => {
    const out = changeFillet(null as any, "1", "mm");
    expect(out.status).toBe("cancel");
  });
  it("finishFillet handles null session", () => {
    const out = finishFillet(null as any);
    expect(out.status).toBe("cancel");
  });
  it("pickFilletLine handles null session", () => {
    const out = pickFilletLine(null as any, lineA, [0, 0, 0]);
    expect(out.status).toBe("cancel");
  });
});