import { describe, expect, it } from "vitest";
import { createSubDPlaneCage } from "./subd";
import { resolveSeamInputs, seamCurves } from "./subdSeams";

describe("SubDSeams with authored selections", () => {
  const cage = createSubDPlaneCage(8, 4, 2, 1);
  const cages = new Map([["facade", cage]]);
  const edge = { meshId: "facade", controlComponent: { kind: "edge" as const, vertices: [0, 1] as [number, number] } };
  const pick = (id: string, boundaryOnly = false) => resolveSeamInputs(cages, [id], [edge], () => true, boundaryOnly);

  it("extracts only the selected editable authored edge, even with no whole-cage selection", () => {
    const selected = pick("curve-not-a-cage");
    expect(selected).toHaveLength(1);
    expect(seamCurves(cage, selected[0]!.edges)).toEqual(seamCurves(cage, [[0, 1]]));
  });

  it("intersects component picks with the boundary and never substitutes all edges", () => {
    const inner = { ...edge, controlComponent: { ...edge.controlComponent, vertices: [1, 4] as [number, number] } };
    const only = resolveSeamInputs(cages, ["facade"], [inner], () => true, true);
    expect(only).toHaveLength(1);
    expect(seamCurves(cage, only[0]!.edges)).toEqual([]);
    expect(resolveSeamInputs(cages, ["facade"], [edge], () => false, false)).toEqual([]);
  });

  it("retains existing all-edge and boundary-only behavior for a whole selected cage", () => {
    const all = resolveSeamInputs(cages, ["facade"], [], () => true, false);
    const boundary = resolveSeamInputs(cages, ["facade"], [], () => true, true);
    expect(seamCurves(cage, all[0]!.edges)).toHaveLength(7);
    expect(seamCurves(cage, boundary[0]!.edges)).toHaveLength(6);
  });
});
