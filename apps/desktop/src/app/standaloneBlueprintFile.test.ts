import { expect, it } from "vitest";
import type { BlueprintGraph } from "../types/blueprint";
import { parseGhxString } from "../core/blueprint/ghImport";
import { serializeStandaloneBlueprint } from "../core/blueprint/standaloneBlueprintFile";
import { serializeTomo3DProjectStrict } from "../core/projectIO";
import { isTomo3DProjectFileName, probesProjectFile } from "../core/projectFileNames";
import { createOpenGate, readOpenFile } from "./projectOpen";

const graph: BlueprintGraph = {
  version: "1.0", name: "Pearl", description: "Sphere controlled by a slider",
  nodes: [
    { id: "slider", kind: "input.slider", position: [20, 140], params: {}, label: "Radius" },
    { id: "sphere", kind: "solid.sphere", position: [240, 20], params: {}, label: "Pearl" },
  ],
  wires: [{ id: "radius", from_node: "slider", from_pin: "value", to_node: "sphere", to_pin: "radius" }],
};

const load = (name: string, raw: string, sharedImport = false) =>
  readOpenFile(createOpenGate(() => ({ session: {}, revision: 0, graph }))(),
    {name, text: async () => raw}, sharedImport);

it("opens the downloaded graph with Grasshopper relay provenance and resolved wires", async () => {
  const sliderId = "3cece80d-3803-4330-9463-000000000001";
  const relayId = "3cece80d-3803-4330-9463-000000000002";
  const sphereId = "3cece80d-3803-4330-9463-000000000003";
  const { graph: imported, commentGroups } = parseGhxString(`
    <Archive><chunk name="DefinitionObjects">
      <chunk name="Object"><item name="GUID">57da07bd-ecab-415d-9d86-af36d7073abc</item>
        <chunk name="Container"><item name="Name">Number Slider</item>
          <item name="InstanceGuid">${sliderId}</item><item name="Value">1.25</item>
        </chunk>
      </chunk>
      <chunk name="Object"><item name="GUID">b6236720-8d88-4289-93c3-ac4c99f9b97b</item>
        <chunk name="Container"><item name="Name">Relay</item><item name="NickName">Radius route</item>
          <item name="InstanceGuid">${relayId}</item><item name="Bounds">140,100,24,19</item>
          <item name="Source" index="0">${sliderId}</item>
        </chunk>
      </chunk>
      <chunk name="Object"><item name="GUID">dabc854d-f50e-408a-b001-d043c7de151d</item>
        <chunk name="Container"><item name="Name">Sphere</item><item name="InstanceGuid">${sphereId}</item>
          <chunk name="param_input"><item name="Name">Radius</item><item name="NickName">R</item>
            <item name="Source" index="0">${relayId}</item>
          </chunk>
        </chunk>
      </chunk>
    </chunk></Archive>`);
  expect(imported.wires.filter(w => w.to_node === sphereId)).toEqual([expect.objectContaining({
    from_node: sliderId, from_pin: "value", to_node: sphereId, to_pin: "radius",
  })]);
  expect(commentGroups).toEqual([expect.objectContaining({
    id: `gh_relay_${relayId}`, label: "Radius route", nodeIds: [], x: 140, y: 100,
  })]);
  expect(await load("Pearl.orbp", serializeStandaloneBlueprint(imported, commentGroups))).toMatchObject({
    kind: "project", payload: { kind: "legacy", project: { blueprint: imported, commentGroups } },
  });
});

it("recognizes uppercase .ORBP in shared Import and preserves an ordinary comment box and its members", async () => {
  const commentGroups = [
    { id: "g1", label: "Parameters", nodeIds: ["slider"], x: 8, y: 111, width: 215, height: 195, color: "#c88a13" },
  ];
  expect(probesProjectFile("Pearl.ORBP")).toBe(true);
  expect(isTomo3DProjectFileName("Pearl.ORBP")).toBe(true);
  expect(await load("Pearl.ORBP", serializeStandaloneBlueprint(graph, commentGroups), true)).toMatchObject({
    kind: "project", payload: { kind: "legacy", project: { blueprint: graph, commentGroups } },
  });
});

it("still opens a bare graph from an older .orbp", async () => {
  const result = await load("Pearl.orbp", JSON.stringify(graph));
  expect(result).toMatchObject({ kind: "project", payload: { kind: "legacy", project: { blueprint: graph } } });
  if (result.kind === "project") expect(result.payload.project.commentGroups).toBeUndefined();
});

it("writes an unannotated .orbp with the same bare graph bytes as earlier versions", async () => {
  const raw = serializeStandaloneBlueprint(graph, []);
  expect(raw).toBe(JSON.stringify(graph, null, 2));
  expect(await load("Pearl.orbp", raw, true)).toMatchObject({
    kind: "project", payload: { kind: "legacy", project: { blueprint: graph } },
  });
});

it("only identifies a real .orbp graph as standalone, independent of filename case", async () => {
  const raw = serializeStandaloneBlueprint(graph, []);
  expect(await load("Pearl.ORBP", raw)).toMatchObject({
    kind: "project", payload: { kind: "legacy", standaloneBlueprint: true },
  });
  for (const [name, content] of [
    ["Pearl.blueprint.json", raw],
    ["renamed.orbp", serializeTomo3DProjectStrict({name: "Full CAD", meshes: [], curves: [], blueprint: graph})],
    ["bare-cad.orbp", JSON.stringify({...graph, meshes: []})],
  ]) {
    const result = await load(name, content);
    expect(result.kind).toBe("project");
    if (result.kind === "project") expect(result.payload).not.toHaveProperty("standaloneBlueprint");
  }
});

it("reports a malformed .orbp as a project error instead of falling through to CAD", async () => {
  expect(await load("broken.orbp", "{", true)).toMatchObject({ kind: "error", message: expect.stringMatching(/JSON/i) });
});
