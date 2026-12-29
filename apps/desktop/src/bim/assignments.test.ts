import { expect, it } from "vitest";
import { assignments, applyAssignments } from "./assignments";
import { buildIndex, type Item, type Semantic } from "./index";
import type { KernelReadProjectionV2 } from "../app/kernelReadProjectionV2";

it("moves three slabs without losing an earlier landing correction or mutating imported labels", () => {
  const ids = ["a", "b", "c"],
    items = ids.map((objectId) => ({ objectId }) as Item);
  const initial = assignments(items, undefined, "slab", "LANDING", "");
  const moved = assignments(items, initial, "", "", "upper");
  const graph = {
    status: "ready",
    layers: [],
    objects: ids.map((id) => ({
      id,
      entityId: "ifc4:" + id,
      owner: { kind: "model" },
    })),
    ifc: moved,
  };
  const view = {
    documentGraph: graph,
    caches: [],
    unavailable: ids.map((id) => ({ kind: "body", entityId: "ifc4:" + id })),
  } as unknown as KernelReadProjectionV2;
  const labels = new Map<string, Semantic>(
    [...ids, "d"].map((guid) => [
      guid,
      {
        guid,
        type: "IFCSLAB",
        tag: "",
        subtype: "FLOOR",
        floor: { key: guid === "d" ? "upper" : "base", name: "L" },
      },
    ]),
  );
  const revised = buildIndex(
    view,
    applyAssignments(view.documentGraph, labels),
  );
  expect(revised.levels[0].key).toBe("upper");
  expect(revised.counts.get("Stair")).toBe(3);
  expect(buildIndex(view, labels).counts.get("Slab")).toBe(3);
  expect(applyAssignments(undefined, labels)).toBe(labels);
});
it("keeps independent floor choices when editing only class", () => {
  const items = [{ objectId: "one" }, { objectId: "two" }] as Item[];
  const previous = assignments(items.slice(0, 1), undefined, "", "", "l1");
  const revised = assignments(
    items,
    previous,
    "curtain_wall",
    "NOTDEFINED",
    "",
  );
  expect(revised.map((r) => r.storey)).toEqual(["l1", null]);
});
