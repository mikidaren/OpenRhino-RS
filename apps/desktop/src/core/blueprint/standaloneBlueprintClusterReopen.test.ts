import { describe, expect, it, vi } from "vitest";
import { createOpenGate, readOpenFile } from "../../app/projectOpen";
import { packBlueprintCluster } from "./blueprintClusters";
import { buildCatalog } from "./catalog";
import { EvaluationRuntime } from "./evaluationRuntime";
import { parseGhxString } from "./ghImport";
import { serializeStandaloneBlueprint } from "./standaloneBlueprintFile";

const slider = "3cece80d-3803-4330-9463-000000000001";
const sphere = "3cece80d-3803-4330-9463-000000000002";
const { graph: imported, commentGroups } = parseGhxString(`
  <Archive><chunk name="DefinitionObjects">
    <chunk name="Object"><item name="GUID">57da07bd-ecab-415d-9d86-af36d7073abc</item>
      <chunk name="Container"><item name="Name">Number Slider</item>
        <item name="InstanceGuid">${slider}</item><item name="Value">0.625</item>
      </chunk>
    </chunk>
    <chunk name="Object"><item name="GUID">dabc854d-f50e-408a-b001-d043c7de151d</item>
      <chunk name="Container"><item name="Name">Sphere</item><item name="InstanceGuid">${sphere}</item>
        <chunk name="param_input"><item name="Name">Radius</item><item name="NickName">R</item>
          <item name="Source" index="0">${slider}</item>
        </chunk>
      </chunk>
    </chunk>
  </chunk></Archive>`);
const open = (raw: string) =>
  readOpenFile(createOpenGate(() => ({ session: {}, revision: 0, graph: imported }))(),
    { name: "Imported.orbp", text: async () => raw }, true);

describe("Standalone Blueprint cold open after packing imported GH nodes", () => {
  it("keeps the original wire and cluster port, and defers evaluation in manual mode", async () => {
    expect(imported.nodes.find(n => n.id === slider)?.params.value).toEqual({kind: "Float", value: 0.625});
    const graph = packBlueprintCluster(imported, [slider], buildCatalog(), "radius-owner", "Size");
    expect(graph.clusters?.[0].ports).toEqual([
      expect.objectContaining({ direction: "Output", nodeId: slider, pinId: "value" }),
    ]);
    expect(graph.wires).toEqual(imported.wires);
    expect(graph.wires.filter(w => w.from_node === slider)).toEqual([
      expect.objectContaining({ from_node: slider, from_pin: "value", to_node: sphere, to_pin: "radius" }),
    ]);

    const opened = await open(serializeStandaloneBlueprint(graph, commentGroups));
    expect(opened).toMatchObject({
      kind: "project",
      payload: { kind: "legacy", standaloneBlueprint: true, project: { blueprint: graph } },
    });
    if (opened.kind !== "project" || opened.payload.kind !== "legacy") throw Error("Expected standalone graph");

    expect(opened.payload.project.blueprint).toEqual(graph);
    const evaluate = vi.fn(async () => { throw Error("Unexpected evaluation in manual mode"); });
    const runtime = new EvaluationRuntime(opened.payload.project.blueprint,
      { evaluate, dispose() {} }, () => {}, () => {});
    runtime.setAutomatic(false);
    expect(await runtime.buildAfterOpen(opened.payload.standaloneBlueprint)).toEqual({ state: "deferred" });
    expect(evaluate).not.toHaveBeenCalled();
  });

  it("keeps the pre-cluster standalone route for an unclustered legacy graph", async () => {
    const raw = serializeStandaloneBlueprint(imported, commentGroups);
    expect(await open(JSON.stringify({ ...JSON.parse(raw), schemaVersion: 1 }))).toMatchObject({
      kind: "project",
      payload: { kind: "legacy", standaloneBlueprint: true, project: { blueprint: imported } },
    });
  });

  it("does not admit an unsupported schema or a cluster referring to a non-existent node", async () => {
    const graph = packBlueprintCluster(imported, [slider], buildCatalog(), "radius-owner", "Size");
    expect(await open(JSON.stringify({ ...graph, schemaVersion: 99 }))).toMatchObject({
      kind: "error", message: expect.stringContaining("Unsupported TOMO3D project schemaVersion"),
    });
    const [cluster] = graph.clusters!;
    expect(await open(JSON.stringify({ ...graph, clusters: [{ ...cluster, nodeIds: ["missing"] }] }))).toMatchObject({
      kind: "error", message: expect.stringContaining("Blueprint cluster has missing or overlapping members"),
    });
  });
});
