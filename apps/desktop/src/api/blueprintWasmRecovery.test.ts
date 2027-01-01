import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { EvaluationReply } from "../core/blueprint/workerBackend";
import {PreviewPublicationReceiver} from "../core/blueprint/previewPublicationDelta";
import type { BlueprintGraph } from "../types/blueprint";

const { init, catalogue, evaluate } = vi.hoisted(() => ({
  init: vi.fn(), catalogue: vi.fn(), evaluate: vi.fn(),
}));
vi.mock("tomo-body-wasm", () => ({
  default: init,
  exact_blueprint_body_ports_v2: catalogue,
  evaluate_exact_blueprint_v2: evaluate,
}));

const graph: BlueprintGraph = {
  version: "1", name: "Box", description: "", wires: [],
  nodes: [{ id: "box", kind: "solid.box", position: [0, 0], params: {} }],
};

beforeEach(() => {
  vi.resetModules();
  vi.resetAllMocks();
  init.mockResolvedValue(undefined);
  catalogue.mockReturnValue('{"solid.box":["geometry"]}');
  evaluate.mockImplementation((input: string) => {
    const { outputs, displayProfile } = JSON.parse(input);
    return JSON.stringify({ ok: true, views: [{
      entityId: outputs[0].body, display: {
        kind: displayProfile === "blueprint_preview_mesh_v1" ? displayProfile : "body", status: "ready", positions: [[0, 0, 0], [1, 0, 0], [0, 1, 0]],
        normals: [[0, 0, 1], [0, 0, 1], [0, 0, 1]], indices: [0, 1, 2], edges: [],
        triangleFaceIds: ["f"], edgeSegmentIds: [], placement: {
          origin: { x: 0, y: 0, z: 0 }, x_axis: { x: 1, y: 0, z: 0 },
          y_axis: { x: 0, y: 1, z: 0 }, normal: { x: 0, y: 0, z: 1 },
        },
      },
    }] });
  });
});
afterEach(() => vi.unstubAllGlobals());

async function buildIn(host: "worker" | "main-thread fallback") {
  if (host === "main-thread fallback") {
    vi.stubGlobal("Worker", class { constructor() { throw Error("Worker unavailable"); } });
    const { createEvaluationBackend } = await import("./bridge");
    return createEvaluationBackend().evaluate;
  }
  const postMessage = vi.fn<(reply: EvaluationReply) => void>();
  const scope: { postMessage: typeof postMessage; onmessage?: (event: { data: BlueprintGraph }) => Promise<void> } =
    { postMessage };
  vi.stubGlobal("self", scope);
  await import("../core/blueprint/evaluation.worker");
  const publication=new PreviewPublicationReceiver();
  return async (data: BlueprintGraph) => {
    await scope.onmessage!({ data });
    const reply = postMessage.mock.lastCall![0];
    if ("error" in reply) throw Error(reply.error);
    const result=publication.accept(reply);
    if(!result)throw Error("Invalid worker preview generation");
    return result;
  };
}

const ready = {
  diagnostics: [],
  exactBlueprint: { complete: true, pins: [{ node: "box", port: "geometry", status: "ready" }] },
  meshes: [{ positions: [[0, 0, 0], [1, 0, 0], [0, 1, 0]] }],
};

describe.each(["worker", "main-thread fallback"] as const)("Blueprint Web %s", host => {
  it("reuses the initialized Rust engine across Builds", async () => {
    const build = await buildIn(host);
    expect(await build(graph)).toMatchObject(ready);
    expect(await build(graph)).toMatchObject(ready);
    expect(init).toHaveBeenCalledOnce();
    expect(evaluate).toHaveBeenCalledTimes(2);
    expect(evaluate.mock.calls.map(([input]) => JSON.parse(input).displayProfile)).toEqual(
      Array(2).fill(host === "worker" ? "blueprint_preview_mesh_v1" : undefined));
  });

  it("lets the next Build recover after a transient WASM fetch failure", async () => {
    init.mockRejectedValueOnce(new TypeError("Connection interrupted"));
    const build = await buildIn(host);
    expect(await build(graph)).toMatchObject({
      exactBlueprint: { complete: false, pins: [] },
      meshes: [], diagnostics: [{ message: "Connection interrupted" }],
    });
    expect(init).toHaveBeenCalledOnce();
    expect(evaluate).not.toHaveBeenCalled();

    expect(await build(graph)).toMatchObject(ready);
    expect(await build(graph)).toMatchObject(ready);
    expect(init).toHaveBeenCalledTimes(2);
    expect(catalogue).toHaveBeenCalledOnce();
    expect(evaluate.mock.calls.map(([input]) => JSON.parse(input).graph)).toEqual([graph, graph]);
  });
});
