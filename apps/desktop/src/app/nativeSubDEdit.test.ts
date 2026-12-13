import { describe, expect, it } from "vitest";
import { createSubDBoxCage } from "../core/geometry/subd";
import { isNativeSubDEdit, stageNativeSubDEdit } from "./nativeSubDEdit";

const edge = (a: number, b: number, meshId = "a") => ({
  meshId, controlComponent: { kind: "edge" as const, vertices: [a, b] as [number, number] },
});
const face = (index: number) => ({ meshId: "a", controlComponent: { kind: "face" as const, index } });

describe("stageNativeSubDEdit", () => {
  it("does not route other geometry commands through component edits", () => {
    expect(["Loft", "Scale1D", "FillSubD"].some(isNativeSubDEdit)).toBe(false);
    expect(["Crease", "RemoveCrease", "Fill", "Delete", "DeleteFaces", "Bridge", "InsertEdge"]
      .every(isNativeSubDEdit)).toBe(true);
  });
  it("stages exact deletion and fill, removing a cage only after its last face", async () => {
    const cage = createSubDBoxCage();
    const source = new Map([["a", cage]]);
    const removed = await stageNativeSubDEdit("DeleteFaces", {}, [face(5)], source);
    if (!removed.ok) throw Error(removed.message);
    const restored = await stageNativeSubDEdit("Fill", { FaceType: "singleface" },
      [edge(4, 5), edge(7, 6), edge(4, 7), edge(5, 6)], removed.nextCages);
    if (!restored.ok) throw Error(restored.message);
    expect(restored.nextCages.get("a")?.faces).toEqual(cage.faces);
    const deleted = await stageNativeSubDEdit("Delete", {}, cage.faces.map((_, i) => face(i)), source);
    if (!deleted.ok) throw Error(deleted.message);
    expect(deleted.nextCages.size).toBe(0);
    expect(deleted.touched).toEqual(new Set(["a"]));
    expect(source.get("a")?.faces).toHaveLength(6);
  });
  it("preserves seam order when Bridge picks are interleaved", async () => {
    const cage = createSubDBoxCage();
    cage.faces = [cage.faces[0]!, cage.faces[5]!];
    const picks = [edge(0, 1), edge(4, 7), edge(2, 1), edge(7, 6),
      edge(2, 3), edge(5, 6), edge(3, 0), edge(4, 5)];
    const result = await stageNativeSubDEdit("Bridge", {}, picks, new Map([["a", cage]]));
    if (!result.ok) throw Error(result.message);
    expect(result.changed).toBe(4);
    expect(result.nextCages.get("a")?.faces[2]).toEqual([0, 1, 5, 4]);
  });
  it("does not leak partial edits if a second object's edge is invalid", async () => {
    const source = new Map([["a", createSubDBoxCage()], ["b", createSubDBoxCage()]]);
    await expect(stageNativeSubDEdit("Crease", {}, [edge(0, 1), edge(0, 2, "b")], source)).rejects.toThrow();
    expect(source.get("a")?.creases).toBeUndefined();
    const creased = await stageNativeSubDEdit("Crease", {}, [edge(0, 1)], source);
    if (!creased.ok) throw Error(creased.message);
    const cleared = await stageNativeSubDEdit("RemoveCrease", {}, [edge(0, 1)], creased.nextCages);
    expect(cleared).toMatchObject({ ok: true, changed: 1 });
  });
  it("keeps unsupported options informational and accepts a proportional ring", async () => {
    const source = new Map([["a", createSubDBoxCage()]]);
    const picks = [edge(0, 1)];
    for (const [name, options] of [["Fill", { Mode: "Automatic" }], ["Bridge", { Segments: "2" }],
      ["InsertEdge", { Type: "Loop" }]] as const) {
      expect((await stageNativeSubDEdit(name, options, picks, source)).ok).toBe(false);
    }
    expect(await stageNativeSubDEdit("InsertEdge", { Ratio: "0.25" }, picks, source))
      .toMatchObject({ ok: true, changed: 4 });
  });
});
