import { expect, it } from "vitest";
import { findCommandSpec, resolveCommandInput, RHINO_COMMAND_CATALOG, suggestCommands } from "./commands";

it("preserves first match for every built-in name and alias, including collisions", () => {
  for (const spec of RHINO_COMMAND_CATALOG) {
    for (const value of [spec.name, ...spec.aliases]) {
      const key = value.trim().replace(/^_+/, "").replace(/[^a-zA-Z0-9]+$/, "").toLowerCase();
      const first = key ? RHINO_COMMAND_CATALOG.find(entry =>
        entry.name.toLowerCase() === key || entry.aliases.some(alias => alias.toLowerCase() === key),
      ) : null;
      expect(findCommandSpec("_" + value.toUpperCase())).toBe(first ?? null);
    }
  }
  expect(findCommandSpec("Box", { Box: "intermediateAlias", intermediateAlias: "Line" })?.name).toBe("Line");
  expect(findCommandSpec("Box")?.name).toBe("Box");
  expect(findCommandSpec("unknownToken")).toBeNull();
});

const exact = { authority: "exactV2" } as const;
const exactEdits = [
  "Line", "Split", "Rotate", "Rotate3D", "Scale", "Scale1D", "Scale2D", "ScaleNU",
  "Mirror", "PushPull", "OffsetFace", "MoveEdge",
];

it("describes only explicit Rust-owned input for exact catalog edits", () => {
  for (const name of exactEdits) {
    const parsed = resolveCommandInput(name, undefined, exact);
    expect(parsed?.spec.summary, name).toContain("exact");
    expect(parsed?.spec.interactive, name).toBeUndefined();
    expect(parsed?.options, name).toEqual({});
    expect(parsed?.spec.options?.every(option => option.explicitOnly) ?? true, name).toBe(true);
    expect(suggestCommands(name, 1, undefined, exact)[0], name).toBe(parsed?.spec);
  }
});

it("preserves raw unit suffixes and resolves aliases to the owner-specific metadata", () => {
  const lineRaw = "From=0,0,0 To=100cm,0,0";
  expect(resolveCommandInput("L " + lineRaw, undefined, exact)).toMatchObject({
    rawArgs: lineRaw, options: { From: "0,0,0", To: "100cm,0,0" },
  });
  const splitRaw = "Point=1m,0,0 Normal=1,0,0";
  expect(resolveCommandInput("Split " + splitRaw, undefined, exact)).toMatchObject({
    rawArgs: splitRaw, options: { Point: "1m,0,0", Normal: "1,0,0" },
  });
  expect(findCommandSpec("s1", undefined, exact)).toBe(findCommandSpec("Scale1D", undefined, exact));
  expect(findCommandSpec("ro", undefined, exact)).toBe(findCommandSpec("Rotate", undefined, exact));
  const nonuniform = findCommandSpec("ScaleNU", undefined, exact);
  expect(findCommandSpec("Scale3D", undefined, exact)).toBe(nonuniform);
  expect(suggestCommands("Scale3D", 1, undefined, exact)).toEqual([nonuniform]);
  expect(findCommandSpec("Scale3D")).toBeNull();
  expect(findCommandSpec("L")?.interactive).toBe(true);
  expect(resolveCommandInput("Split")?.options).toEqual({ Axis: "z", Point: "0,0,0" });
});

it.each([["A","Arc"],["IC","InterpCrv"],["EXD","Extend"],["X","Explode"],
  ["Extrude","ExtrudeCrv"],["Ext","ExtrudeCrv"],["SP","Split"],["TR","Trim"]])(
  "resolves %s to %s in legacy and exact command catalogs",
  (alias, name) => {
    expect(findCommandSpec(alias)?.name).toBe(name);
    expect(findCommandSpec(alias, undefined, exact)?.name).toBe(name);
    expect(resolveCommandInput(alias, undefined, exact)?.spec.name).toBe(name);
    expect(findCommandSpec("C")?.name).toBe("Copy");
  },
);


it("keeps fast exact EX and F on curve editing without changing legacy or user aliases", () => {
  for (const [alias, name] of [["EX", "Extend"], ["F", "Fillet"], ["O", "Offset"]]) {
    expect(resolveCommandInput(alias, undefined, exact)?.spec.name).toBe(name);
    expect(suggestCommands(alias, 1, undefined, exact)[0]?.name).toBe(name);
  }
  expect(findCommandSpec("ex")?.name).toBe("Explode");
  expect(findCommandSpec("F")).toBeNull();
  expect(findCommandSpec("Explode", undefined, exact)?.name).toBe("Explode");
  expect(findCommandSpec("EX", { ex: "Explode" }, exact)?.name).toBe("Explode");
  expect(findCommandSpec("F", { f: "Flip" }, exact)?.name).toBe("Flip");
});

it("routes exact Reverse aliases to curves without changing legacy and exact Flip", () => {
  for (const token of ["Reverse", "_Reverse", "ReverseCrv", "FlipCurve"]) {
    expect(resolveCommandInput(token, undefined, exact)?.spec.name).toBe("Reverse");
  }
  expect(suggestCommands("Reverse", 1, undefined, exact)[0]?.name).toBe("Reverse");
  expect(findCommandSpec("Flip", undefined, exact)?.name).toBe("Flip");
  expect(findCommandSpec("Reverse")?.name).toBe("Flip");
});
