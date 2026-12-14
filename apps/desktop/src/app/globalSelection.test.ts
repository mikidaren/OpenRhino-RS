import { expect, it, vi } from "vitest";
import { planGlobalSelection, planLastSelection } from "./globalSelection";
import { DocumentStore } from "./documentStore";

const items = {
  meshes: ["a", "locked", "hidden", "b"].map(id => ({ id })),
  curves: ["locked", "c", "hidden", "d"].map(id => ({ id })),
  hiddenMeshes: ["hidden"], hiddenCurves: ["hidden"], lockedMeshes: ["locked"], lockedCurves: ["locked"],
};
const all = { selectedMeshIds: ["a", "b"], selectedCurveIds: ["c", "d"] };
const none = { selectedMeshIds: [], selectedCurveIds: [] };

it("filters both source collections without reordering; true changes still checkpoint", () => {
  expect(planGlobalSelection(none, false, items)).toEqual({ patch: all, record: true });
  expect(planGlobalSelection(all, false, null)).toEqual({ patch: none, record: true });
  expect(planGlobalSelection({ ...all, selectedMeshIds: ["b", "a"] }, false, items).record).toBe(true);
  expect(planGlobalSelection({ ...all, selectedCurveIds: ["d", "c"] }, false, items).record).toBe(true);
  expect(planGlobalSelection(all, true, items).record).toBe(true);
  expect(planGlobalSelection(none, true, null).record).toBe(true);
});

it.each([["SelAll", all, items], ["SelNone", none, null]] as const)(
  "%s repeats revoke old picks but never snapshot or destroy redo", (_, current, candidates) => {
    const store = new DocumentStore<number>();
    let value = 0;
    const capture = vi.fn(() => value);
    const restore = (n: number) => { value = n; };
    const repeat = () => {
      const { patch, record } = planGlobalSelection(current, false, candidates);
      expect(patch).toEqual(current);
      expect(patch.selectedMeshIds).not.toBe(current.selectedMeshIds);
      expect(patch.selectedCurveIds).not.toBe(current.selectedCurveIds);
      const { marker, revision } = store;
      capture.mockClear();
      store.commit(patch, capture, () => {}, record ? "record" : "update");
      expect(capture).not.toHaveBeenCalled();
      expect(store.marker).toBe(marker);
      expect(store.revision).toBe(revision + 1);
    };
    store.commit({}, capture, () => { value = 1; });
    repeat();
    expect(store.undo(capture, restore)).toBe(true);
    expect(value).toBe(0);
    repeat();
    expect(store.redo(capture, restore)).toBe(true);
    expect(value).toBe(1);
  },
);

it("routes mixed receipts in creation order, without falling back to scene order", () => {
  const receipt = ["d", "b", "c", "a"];
  const patch = { selectedMeshIds: ["b", "a"], selectedCurveIds: ["d", "c"] };
  expect(planLastSelection(none, false, items, receipt, [])).toEqual({ patch, record: true });
  expect(planLastSelection(patch, false, items, receipt, [])?.record).toBe(false);
  expect(planLastSelection(none, false, items, ["c"], [])?.patch).toEqual({ ...none, selectedCurveIds: ["c"] });
  expect(planLastSelection(none, false, items, ["a"], [])?.patch).toEqual({ ...none, selectedMeshIds: ["a"] });
});

it("rejects incomplete, ambiguous or protected creation receipts atomically", () => {
  for (const ids of [[], ["a", "a"], ["a", "missing"]]) {
    expect(planLastSelection(none, false, items, ids, [])).toBeNull();
  }
  const scene = { ...items, curves: [{ id: "c", layer: "L" }] };
  for (const changed of [{ lockedMeshes: ["a"] }, { hiddenCurves: ["c"] },
    { curves: [{ id: "a" }, { id: "c" }] }, { meshes: [{ id: "a" }, { id: "a" }] }]) {
    expect(planLastSelection(none, false, { ...scene, ...changed }, ["a", "c"], [])).toBeNull();
  }
  for (const flag of ["layerLocked", "layerHidden"]) {
    const layer = { name: "L", color: [0, 0, 0] as [number, number, number], [flag]: { meshIds: [], curveIds: [] } };
    expect(planLastSelection(none, false, scene, ["a", "c"], [layer])).toBeNull();
  }
});
