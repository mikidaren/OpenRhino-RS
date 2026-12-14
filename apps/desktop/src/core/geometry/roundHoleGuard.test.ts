import { expect, it, vi } from "vitest";
import { makeBox } from "./meshBuilders";
import { executeGapFillR67Command, cutRoundHole, meshTriPts, soupMesh } from "./gapFillR67";
import { hasClosedTriangleShell } from "../meshVolumeGate";

const box = () => ({ ...makeBox(4, 3, 2, { x: 0, y: 0, z: 0 }), id: "box", name: "box" });

it.each([2, 0.5])("guards the actual rebuilt RoundHole candidate (depth %s) before commit", depth => {
  const source = box();
  const before = structuredClone(source);
  expect(hasClosedTriangleShell(source)).toBe(true);
  const cut = cutRoundHole(meshTriPts(source), [0, 0, 1], 1, depth, [0, 0, 1]);
  expect(cut.removed).toBeGreaterThan(0);
  // Both through and blind candidates previously reported success with
  // non-manifold edges. If the cutter improves, a closed result may commit.
  const closed = hasClosedTriangleShell(soupMesh("candidate", cut.tris));
  const updateMesh = vi.fn(), log = vi.fn();
  expect(executeGapFillR67Command("_RoundHole", "", {
    selectedMeshes: [source], options: { Radius: "1", Center: "0,0,1", Depth: String(depth) }, updateMesh, log,
  })).toBe(true);
  expect(source).toEqual(before);
  expect(updateMesh).toHaveBeenCalledTimes(closed ? 1 : 0);
  if (closed) {
    expect(hasClosedTriangleShell(updateMesh.mock.calls[0][0])).toBe(true);
  } else {
    expect(log).toHaveBeenCalledWith("error", expect.stringMatching(/RoundHole.*closed.*unchanged/));
  }
});

it("does not guess the last mesh or first of several for RoundHole", () => {
  const a = box(), b = { ...box(), id: "second" };
  const updateMesh = vi.fn(), log = vi.fn();
  for (const selectedMeshes of [[], [a, b]]) {
    expect(executeGapFillR67Command("RoundHole", "", {
      meshes: [a, b], selectedMeshes, options: { Radius: "1", Center: "0,0,1", Depth: "2" }, updateMesh, log,
    })).toBe(true);
  }
  expect(log).toHaveBeenCalledTimes(2);
  expect(log).toHaveBeenCalledWith("error", expect.stringMatching(/select one/i));
  expect(updateMesh).not.toHaveBeenCalled();
});
