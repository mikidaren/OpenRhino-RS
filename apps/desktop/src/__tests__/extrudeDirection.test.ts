import { describe, expect, it } from "vitest";
import { applyInteractivePoint, applyInteractiveTextInput, computeInteractivePreview, startInteractiveSession } from "../rhino/interactive";
import type { CurveData, TriMeshData } from "../types/blueprint";

const plan: CurveData = {
  kind: "Rectangle", closed: true, id: "floor",
  points: [{x:0,y:0,z:8}, {x:12,y:0,z:8}, {x:12,y:6,z:8}, {x:0,y:6,z:8}],
};
const start = () => startInteractiveSession("ExtrudeCrv", {}, ["floor"], structuredClone(plan));
function span(mesh: TriMeshData) {
  const z = mesh.positions.map(p => p[2]);
  return [Math.min(...z), Math.max(...z)];
}

describe("ExtrudeCrv: numeric distance follows the preview direction", () => {
  it.each([5, 11])("same 3 m solid by picking or entering 3000 mm at Z=%i", z => {
    const session = start();
    const cursor: [number, number, number] = [7, 2, z];
    const preview = computeInteractivePreview(session, cursor, []).meshes[0]!;
    const click = applyInteractivePoint(session, cursor, "Walls", []);
    const typed = applyInteractiveTextInput(session, "3000", cursor, "Walls", [], "mm");
    expect(span(preview)).toEqual([Math.min(8, z), Math.max(8, z)]);
    expect(typed.newMeshes).toHaveLength(1);
    expect(typed.newMeshes![0]!.positions).toEqual(preview.positions);
    expect(typed.newMeshes![0]!.positions).toEqual(click.newMeshes![0]!.positions);
    expect(session.sourceCurve).toEqual(plan);
  });

  it("negative distance reverses a downward preview; explicit Height stays signed in world Z", () => {
    const cursor: [number, number, number] = [7, 2, 5];
    const typed = applyInteractiveTextInput(start(), "-150cm", cursor, "Walls", []);
    expect(span(typed.newMeshes![0]!)).toEqual([8, 9.5]);
    const staged = applyInteractiveTextInput(start(), "Height=-150cm", cursor, "Walls", []);
    const confirmed = applyInteractiveTextInput(staged.session!, "", cursor, "Walls", []);
    expect(span(confirmed.newMeshes![0]!)).toEqual([6.5, 8]);
  });
});
