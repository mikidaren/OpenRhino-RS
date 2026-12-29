import { it, expect } from "vitest";
import type { Source } from "../render/scene";
import { captureOption, projectOption, saveOption } from "./options";
import { neutral } from "../render/atmosphere";
import { matrix, designMatrix } from "../render/matrix";
import { deserializeTomo3DProject, serializeTomo3DProject } from "../core/projectIO";
import { DEFAULT_RHINO_OPTIONS } from "../rhino/arch";

function fixture() {
  const layer = { id: "wall", material: "stone", color: [242, 242, 242, 0] };
  const graph = {
    status: "ready",
    objects: [{ id: "body", material: "oak", material_source: "object" }],
    instances: [],
    materials: [{ id: "oak", face_bindings: [["body", "face"]], diffuse: [200, 120, 70, 0] }],
    layers: [layer],
    definitionViews: [{ cache: { positions: [[1, 2, 3]] } }],
  };
  const mesh = { id: "1", layer: "wall", color: [210, 210, 210], positions: [[0, 0, 0]], indices: [0, 1, 2] };
  const source = {
    hidden: [],
    view: { caches: [], documentGraph: graph },
    meshes: [mesh],
  } as unknown as Source;
  const snapshot = (name: string) =>
    captureOption(source, [], {
      name,
      visibility: { layers: { "tag:wall": false } },
      atmosphere: neutral,
      lights: [],
      exposure: { ev: 0, altitude: 35, azimuth: 75 },
      sky: { visible: true, sky: "" },
    });
  return { source, mesh, graph, snapshot };
}

it("keeps saved face and object finishes separate, sharing geometry and placements", () => {
  const { source, mesh, graph, snapshot } = fixture();
  const a = snapshot("A");
  graph.objects[0].material = "glass";
  graph.materials[0].face_bindings = [];
  mesh.color[0] = 12;
  const b = snapshot("B");
  const first = projectOption(source, a),
    second = projectOption(source, b);
  expect(first.view?.documentGraph).toMatchObject({
    objects: [{ material: "oak" }],
    materials: [{ face_bindings: [["body", "face"]] }],
  });
  expect(second.view?.documentGraph).toMatchObject({
    objects: [{ material: "glass" }],
    materials: [{ face_bindings: [] }],
  });
  expect(first.view?.caches).toBe(source.view?.caches);
  expect(first.meshes[0].positions).toBe(mesh.positions);
  expect(first.meshes[0].color[0]).toBe(210);
  expect(first.hidden).toEqual(["1"]);
  expect(source.hidden).toEqual([]);
  expect(JSON.stringify(a)).not.toMatch(/positions|indices|definitionViews|transform/);
});
it("stores appearance in project settings and retains the previous state for undo", () => {
  const { snapshot } = fixture();
  const a = snapshot("A"),
    b = snapshot("B");
  const before = { items: [a, b], left: "A" };
  const next = saveOption(before, { ...a, lights: [], exposure: { ...a.exposure, ev: 1 } });
  expect(next.items).toHaveLength(2);
  expect(before.items[0].exposure.ev).toBe(0);
  const options = {
    ...DEFAULT_RHINO_OPTIONS,
    render: { ...DEFAULT_RHINO_OPTIONS.render, designOptions: next.items },
  };
  const read = deserializeTomo3DProject(serializeTomo3DProject({ options }));
  if (!read.ok) throw Error(read.error);
  expect(read.project.options?.render).toMatchObject({
    designOptions: JSON.parse(JSON.stringify(next.items)),
  });
});
it("pairs options within each view for side-by-side sheets", () => {
  const { snapshot } = fixture();
  const views = ["East", "West"].map((name) => ({
    name,
    id: name,
    createdAt: 0,
    position: [0, 0, 1] as [number, number, number],
    target: [0, 0, 0] as [number, number, number],
  }));
  const tasks = matrix(views, [], [], 0);
  expect(designMatrix(tasks, [])).toBe(tasks);
  expect(
    designMatrix(tasks, [snapshot("A"), snapshot("B")]).map((t) => t.view.name + t.option?.name),
  ).toEqual(["EastA", "EastB", "WestA", "WestB"]);
});
