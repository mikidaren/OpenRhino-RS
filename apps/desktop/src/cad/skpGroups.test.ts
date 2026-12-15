import { expect, it } from "vitest";
import { DocumentStore } from "../app/documentStore";
import { makeBox } from "../core/geometry/meshBuilders";
import { deserializeOpenRhinoProject, serializeOpenRhinoProject } from "../core/projectIO";
import { expandSelectionForGroupsAndBlocks } from "../rhino/groupEdit";
import { allocateCadIds } from "./allocateCadIds";
import { importArrival } from "./importArrival";
import { skpGroups } from "./skpGroups";

const existing = [{ name: "CHAIR", ids: ["face", "line"] }];
const mesh = (id: string, x: number) => ({ ...makeBox(2, 2, 2, { x, y: 0, z: 1 }), id });
const batch = allocateCadIds({
  meshes: [mesh("face", 0), mesh("face", 4), mesh("loose", 8)],
  curves: [0, 4].map(x => ({ id: "line", kind: "Line", closed: false,
    points: [{ x, y: 0, z: 0 }, { x, y: 1, z: 0 }] })),
  layers: [], annotations: [], warnings: [], originOffset: [0, 0, 0],
  stats: { curves: 2, meshes: 3, annotations: 0, layers: 0, scaleApplied: 1 },
}, existing[0]!.ids);
const owner = (n: number) => ({ name: " Chair ", path: "root/" + n, meshIndices: [n], curveIndices: [n] });

it("maps two occurrences to fresh authored IDs without merging existing names or loose geometry", () => {
  const groups = skpGroups(batch, [owner(0), owner(1)], existing);
  expect(groups).toEqual([
    { name: "Chair (2)", ids: ["face-2", "line-2"] },
    { name: "Chair (3)", ids: ["face-3", "line-3"] },
  ]);
  expect(skpGroups(batch, [owner(0)], [...existing, ...groups])).toEqual([
    { name: "Chair (4)", ids: ["face-2", "line-2"] },
  ]);
});

it("ignores absent metadata and singletons, refuses dangling or overlapping membership", () => {
  expect(skpGroups(batch, undefined, existing)).toEqual([]);
  expect(skpGroups(batch, [{ ...owner(0), meshIndices: [0, 0], curveIndices: [] }], existing)).toEqual([]);
  for (const invalid of [{ ...owner(1), meshIndices: [0] }, { ...owner(1), path: "root/0" },
    { ...owner(1), curveIndices: [2] }, { ...owner(1), meshIndices: [-1] }]) {
    expect(() => skpGroups(batch, [owner(0), invalid], existing)).toThrow(/SKP/);
  }
});

it("publishes one reversible import and keeps independent selections across project roundtrip", () => {
  const arrival = importArrival(batch, []);
  const store = new DocumentStore<typeof existing>();
  let groups = existing;
  const capture = () => groups;
  const restore = (next: typeof existing) => { groups = next; };
  const patch = { sceneMeshes: batch.meshes, sceneCurves: batch.curves,
    groups: [...groups, ...skpGroups(batch, [owner(0), owner(1)], groups)],
    selectedMeshIds: arrival.selectedMeshIds, selectedCurveIds: arrival.selectedCurveIds };
  expect(store.commit(patch, capture, () => restore(patch.groups))).toBe(true);
  expect(arrival.selectedMeshIds).toEqual(["face-2", "face-3", "loose"]);
  expect(arrival.selectedCurveIds).toEqual(["line-2", "line-3"]);
  expect(arrival.bounds).toEqual({ min: [-1, -1, 0], max: [9, 1, 2] });
  expect(store.undo(capture, restore)).toBe(true);
  expect(store.getSnapshot().sceneMeshes).toHaveLength(0);
  expect(groups).toBe(existing);
  expect(store.undo(capture, restore)).toBe(false);
  expect(store.redo(capture, restore)).toBe(true);
  const { sceneMeshes: meshes, sceneCurves: curves } = store.getSnapshot();
  const opened = deserializeOpenRhinoProject(serializeOpenRhinoProject({ groups, meshes, curves }));
  if (!opened.ok) throw Error(opened.error);
  const restored = opened.project.groups ?? [];
  expect(opened.project.meshes[1]?.positions).toEqual(mesh("face", 4).positions);
  expect(expandSelectionForGroupsAndBlocks(["face-2"], restored, [], null)).toEqual(["face-2", "line-2"]);
  expect(expandSelectionForGroupsAndBlocks(["line-3"], restored, [], null)).toEqual(["line-3", "face-3"]);
  expect(expandSelectionForGroupsAndBlocks(["loose"], restored, [], null)).toEqual(["loose"]);
});
