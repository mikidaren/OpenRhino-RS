import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { EvaluationRuntime, sameEvaluationInputs } from "../core/blueprint/evaluationRuntime";
import { workerBackend } from "../core/blueprint/workerBackend";
import {PreviewPublicationSender} from "../core/blueprint/previewPublicationDelta";
import type { BlueprintGraph, EvaluationResult, TriMeshData } from "../types/blueprint";

function graph(value = 1): BlueprintGraph {
  return {
    name: "test", version: "1.0", description: "", wires: [],
    nodes: [{
      id: "slider", kind: "input.float_slider", position: [0, 0],
      params: { value: { kind: "Float", value } },
    }],
  };
}

const output: EvaluationResult = {
  meshes: [], curves: [], diagnostics: [], timings: [],
  total_duration_ms: 1, freecad_sync_requested: false,
};

function fixture() {
  const pending: Array<{ resolve: (result: EvaluationResult) => void; reject: (e: Error) => void }> = [];
  const evaluate = vi.fn((_graph: BlueprintGraph) =>
    new Promise<EvaluationResult>((resolve, reject) => pending.push({ resolve, reject })));
  const publish = vi.fn(), busy = vi.fn(), dispose = vi.fn();
  const runtime = new EvaluationRuntime(graph(), { evaluate, dispose }, publish, busy);
  return { runtime, evaluate, publish, busy, dispose, pending };
}

describe("Blueprint runtime", () => {
  beforeEach(() => { vi.useFakeTimers(); });
  afterEach(() => { vi.useRealTimers(); });

  it("keeps a build valid across node drags without scheduling another", async () => {
    const { runtime, evaluate, pending, publish } = fixture();
    const done = runtime.build();
    for (let x = 1; x <= 100; ++x) {
      const previous = runtime.current;
      runtime.change({ ...previous, nodes: [{ ...previous.nodes[0], position: [x, 0] }] });
    }
    pending[0].resolve(output);
    await done;
    await vi.advanceTimersByTimeAsync(500);
    expect(evaluate).toHaveBeenCalledTimes(1);
    expect(publish).toHaveBeenCalledOnce();
    expect(runtime.current.nodes[0].position).toEqual([100, 0]);
  });

  it("invalidates parameters, topology, labels and preview toggles", () => {
    const a = graph();
    for (const patch of [{ params: {} }, { kind: "input.int_slider" },
      { id: "different" }, { label: "renamed" }, { preview: false }]) {
      expect(sameEvaluationInputs(a, { ...a, nodes: [{ ...a.nodes[0], ...patch }] })).toBe(false);
    }
    expect(sameEvaluationInputs(a, { ...a, wires: [...a.wires] })).toBe(false);
  });

  it("discards an old result even during the debounce window", async () => {
    const { runtime, pending, publish, evaluate } = fixture();
    const old = runtime.build();
    runtime.change(graph(2));
    pending[0].resolve(output);
    expect(await old).toEqual({ state: "superseded" });
    await vi.advanceTimersByTimeAsync(219);
    expect(publish).not.toHaveBeenCalled();
    expect(evaluate).toHaveBeenCalledOnce();
    await vi.advanceTimersByTimeAsync(1);
    expect(evaluate).toHaveBeenLastCalledWith(runtime.current);
    expect(evaluate).toHaveBeenCalledTimes(2);
  });

  it("keeps at most one pending snapshot and never publishes stale errors", async () => {
    const { runtime, evaluate, busy, publish, pending } = fixture();
    void runtime.build();
    for (let i = 2; i <= 100; ++i) {
      runtime.change(graph(i));
      void runtime.build();
    }
    expect(evaluate).toHaveBeenCalledOnce();
    pending[0].reject(new Error("old project"));
    await vi.advanceTimersByTimeAsync(0);
    expect(busy).toHaveBeenLastCalledWith(true);
    expect(evaluate).toHaveBeenCalledTimes(2);
    expect(evaluate).toHaveBeenLastCalledWith(graph(100));
    pending[1].resolve(output);
    await vi.advanceTimersByTimeAsync(500);
    expect(publish).toHaveBeenCalledOnce();
    expect(publish).toHaveBeenCalledWith({ state: "ready", result: output }, graph(100));
    expect(busy).toHaveBeenLastCalledWith(false);
  });

  it("shares a manual build and cancels the automatic duplicate on open", async () => {
    const { runtime, evaluate, pending } = fixture();
    runtime.change(graph(2));
    const done = runtime.build();
    expect(runtime.build()).toBe(done);
    pending[0].resolve(output);
    await done;
    await vi.advanceTimersByTimeAsync(500);
    expect(evaluate).toHaveBeenCalledOnce();
  });

  it("opens a standalone graph with Auto Eval off without solving, then explicitly builds the edited input", async () => {
    const { runtime, evaluate, pending, publish } = fixture();
    runtime.setAutomatic(false);
    runtime.resetProject();
    runtime.change(graph(6));
    expect(await runtime.buildAfterOpen(true)).toEqual({ state: "deferred" });
    expect(runtime.current).toEqual(graph(6));
    runtime.change(graph(7.2), "scrub");
    runtime.endScrub();
    await vi.advanceTimersByTimeAsync(500);
    expect(evaluate).not.toHaveBeenCalled();
    expect(runtime.currentEvaluation).toBeNull();
    const manual = runtime.build();
    expect(evaluate.mock.calls).toEqual([[graph(7.2)]]);
    pending[0].resolve(output);
    expect(await manual).toEqual({ state: "ready", result: output });
    expect(publish.mock.calls).toEqual([[{ state: "ready", result: output }, graph(7.2)]]);
  });

  it.each([[true, true], [false, false]])("builds a project on open (automatic=%s, standalone=%s)", async (automatic, standalone) => {
    const { runtime, evaluate, pending } = fixture();
    runtime.setAutomatic(automatic);
    runtime.resetProject();
    runtime.change(graph(6));
    const opened = runtime.buildAfterOpen(standalone);
    expect(evaluate.mock.calls).toEqual([[graph(6)]]);
    pending[0].resolve(output);
    expect(await opened).toEqual({ state: "ready", result: output });
    await vi.advanceTimersByTimeAsync(500);
    expect(evaluate).toHaveBeenCalledTimes(1);
  });

  it("retires a previous pending solve when opening a standalone graph in manual mode", async () => {
    const { runtime, pending, evaluate, dispose, publish } = fixture();
    const old = runtime.build();
    runtime.setAutomatic(false);
    runtime.resetProject();
    runtime.change(graph(6));
    expect(await runtime.buildAfterOpen(true)).toEqual({state:"deferred"});
    expect(await old).toEqual({state:"superseded"});
    pending[0].resolve(output);
    await vi.advanceTimersByTimeAsync(500);
    expect(dispose).toHaveBeenCalledOnce();
    expect(evaluate).toHaveBeenCalledOnce();
    expect(publish).not.toHaveBeenCalled();
  });

  it("allows a manual retry after failure while auto-build is disabled", async () => {
    const { runtime, pending, evaluate } = fixture();
    runtime.change(graph(2));
    runtime.setAutomatic(false);
    await vi.advanceTimersByTimeAsync(500);
    expect(evaluate).not.toHaveBeenCalled();
    const first = runtime.build();
    pending[0].reject(new Error("invalid"));
    expect((await first).state).toBe("failed");
    const retry = runtime.build();
    pending[1].resolve(output);
    expect((await retry).state).toBe("ready");
  });

  it("does not rebuild an already published final animation sample on idle", async () => {
    const { runtime, evaluate, pending, publish } = fixture();
    runtime.change(graph(2), true);
    pending[0].resolve(output);
    await vi.advanceTimersByTimeAsync(1);
    const final = runtime.currentEvaluation;
    expect(final?.result).toBe(output);
    await vi.advanceTimersByTimeAsync(500);
    expect(evaluate).toHaveBeenCalledOnce();
    expect(publish).toHaveBeenCalledOnce();
    expect(runtime.currentEvaluation).toBe(final);

    const manual = runtime.build();
    pending[1].resolve(output);
    expect((await manual).state).toBe("ready");
    expect(evaluate).toHaveBeenCalledTimes(2);
  });

  it("retains the idle retry if the final animation sample fails", async () => {
    const { runtime, evaluate, pending } = fixture();
    runtime.change(graph(2), true);
    pending[0].reject(new Error("transient"));
    await vi.advanceTimersByTimeAsync(220);
    expect(evaluate).toHaveBeenCalledTimes(2);
    pending[1].resolve(output);
    await vi.advanceTimersByTimeAsync(0);
    expect(runtime.currentEvaluation?.result).toBe(output);
  });

  it("samples a 40 Hz scrub and immediately flushes the latest value on release", async () => {
    vi.useRealTimers();
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "performance"] });
    const evaluate = vi.fn(async (_g: BlueprintGraph) => output);
    const publish = vi.fn();
    const runtime = new EvaluationRuntime(graph(), { evaluate, dispose() {} }, publish, vi.fn());
    for (let i = 1; i <= 40; i++) {
      runtime.change(graph(4 + i * 1.25), "scrub");
      await vi.advanceTimersByTimeAsync(25);
    }
    expect(publish.mock.calls.length).toBeGreaterThan(1);
    expect(evaluate.mock.calls.length).toBeLessThanOrEqual(7);
    runtime.endScrub();
    expect(evaluate).toHaveBeenLastCalledWith(graph(54));
    await vi.advanceTimersByTimeAsync(500);
    expect(publish).toHaveBeenLastCalledWith({ state: "ready", result: output }, graph(54));
    expect(evaluate.mock.calls.length).toBeLessThanOrEqual(8);
    const count = evaluate.mock.calls.length;
    await runtime.build();
    expect(evaluate).toHaveBeenCalledTimes(count + 1);
  });

  it("flushes only the last value behind a slow sample on cancel", async () => {
    const { runtime, evaluate, pending, publish } = fixture();
    runtime.change(graph(2), "scrub");
    runtime.change(graph(3), "scrub");
    await vi.advanceTimersByTimeAsync(400);
    runtime.change(graph(54), "scrub");
    runtime.endScrub();
    runtime.endScrub();
    pending[0].resolve(output);
    await vi.advanceTimersByTimeAsync(0);
    expect(publish).not.toHaveBeenCalled();
    expect(evaluate).toHaveBeenCalledTimes(2);
    expect(evaluate).toHaveBeenLastCalledWith(graph(54));
    pending[1].resolve(output);
    await vi.advanceTimersByTimeAsync(500);
    expect(publish).toHaveBeenCalledOnce();
  });

  it("respects manual mode and avoids repeating a settled scrub", async () => {
    const { runtime, evaluate, pending } = fixture();
    runtime.change(graph(3), "scrub");
    pending[0].resolve(output);
    await vi.advanceTimersByTimeAsync(500);
    runtime.endScrub();
    runtime.setAutomatic(false);
    runtime.change(graph(54), "scrub");
    runtime.endScrub();
    await vi.advanceTimersByTimeAsync(500);
    expect(evaluate).toHaveBeenCalledOnce();
    void runtime.build();
    expect(evaluate).toHaveBeenLastCalledWith(graph(54));
  });

  it("samples continuous motion and resolves the final frame on idle", async () => {
    const { runtime, evaluate, pending, publish } = fixture();
    runtime.change(graph(2), true);
    runtime.change(graph(3), true);
    pending[0].resolve(output);
    await vi.advanceTimersByTimeAsync(220);
    expect(publish).toHaveBeenCalledOnce();
    expect(evaluate).toHaveBeenLastCalledWith(graph(3));
    pending[1].resolve(output);
    await vi.advanceTimersByTimeAsync(0);
    expect(publish).toHaveBeenCalledTimes(2);
  });

  it("builds the replacement project even if the retired host responds later", async () => {
    const { runtime, evaluate, pending, publish, dispose } = fixture();
    const oldBuild = runtime.build();
    const next = { ...graph(4), name: "replacement project" };
    runtime.resetProject();
    runtime.change(next);
    const newBuild = runtime.build();

    expect(await oldBuild).toEqual({ state: "superseded" });
    expect(dispose).toHaveBeenCalledOnce();
    expect(evaluate).toHaveBeenLastCalledWith(next);
    expect(pending).toHaveLength(2);
    pending[1].resolve(output);
    expect(await newBuild).toEqual({ state: "ready", result: output });
    const replacement = runtime.currentEvaluation;

    pending[0].resolve({ ...output, total_duration_ms: 6 });
    await vi.advanceTimersByTimeAsync(500);
    expect(runtime.currentEvaluation).toBe(replacement);
    expect(publish.mock.calls).toEqual([[{ state: "ready", result: output }, next]]);
  });

  it("keeps the idle worker warm through replacement and ordinary parameter edits", async () => {
    const { runtime, evaluate, pending, publish, dispose } = fixture();
    const first = runtime.build();
    pending[0].resolve(output);
    await first;

    const next = { ...graph(2), name: "replacement project" };
    runtime.resetProject();
    expect(runtime.currentEvaluation).toBeNull();
    runtime.change(next);
    const second = runtime.build();
    pending[1].resolve(output);
    await second;

    const edited = { ...graph(5), name: next.name };
    runtime.change(edited);
    const third = runtime.build();
    pending[2].resolve(output);
    await third;
    expect(evaluate).toHaveBeenNthCalledWith(2, next);
    expect(publish).toHaveBeenLastCalledWith({ state: "ready", result: output }, edited);
    expect(dispose).not.toHaveBeenCalled();
  });

  it("does not overwrite a direct preview edit or a remounted workspace", async () => {
    const { runtime, pending, publish, dispose } = fixture();
    runtime.change(graph(2), true);
    runtime.invalidate();
    pending[0].resolve(output);
    await vi.advanceTimersByTimeAsync(500);
    void runtime.build();
    runtime.dispose();
    runtime.setAutomatic(true);
    const current = runtime.build();
    pending[1].resolve(output);
    pending[2].resolve(output);
    await current;
    expect(dispose).toHaveBeenCalledOnce();
    expect(publish).toHaveBeenCalledOnce();
  });
});

describe("browser evaluation transport", () => {
  function setup() {
    const port = { postMessage: vi.fn(), terminate: vi.fn() } as unknown as Worker;
    const fallback = vi.fn(async () => output);
    const spawn = vi.fn(() => port);
    return { backend: workerBackend(fallback, spawn), fallback, spawn, port };
  }

  it("reuses its worker and reports evaluator errors without rerunning locally", async () => {
    const { backend, fallback, spawn, port } = setup();
    const first = backend.evaluate(graph());
    port.onmessage!(new MessageEvent("message", { data: { error: "bad graph" } }));
    await expect(first).rejects.toThrow("bad graph");
    const second = backend.evaluate(graph(2));
    port.onmessage!(new MessageEvent("message", { data: { result: output } }));
    await expect(second).resolves.toEqual(output);
    expect(spawn).toHaveBeenCalledOnce();
    expect(fallback).not.toHaveBeenCalled();
    backend.dispose();
    expect(port.terminate).toHaveBeenCalledOnce();
  });

  it("clears idle project preview receipts without replacing the warm worker", async () => {
    const { backend, fallback, spawn, port } = setup();
    const old=graph(), next=graph(2);
    const runtime=new EvaluationRuntime(old,backend,vi.fn(),vi.fn());
    const first=runtime.build();
    port.onmessage!(new MessageEvent("message",{data:{result:output}}));
    await expect(first).resolves.toMatchObject({state:"ready"});
    runtime.resetProject();
    runtime.change(next);
    const second=runtime.build();
    expect(port.postMessage).toHaveBeenNthCalledWith(1,old);
    expect(port.postMessage).toHaveBeenNthCalledWith(2,null);
    expect(port.postMessage).toHaveBeenNthCalledWith(3,next);
    port.onmessage!(new MessageEvent("message",{data:{result:output}}));
    await expect(second).resolves.toMatchObject({state:"ready"});
    expect(spawn).toHaveBeenCalledOnce();
    expect(port.terminate).not.toHaveBeenCalled();
    expect(fallback).not.toHaveBeenCalled();
    runtime.dispose();
  });

  it("keeps omitted meshes by exact generation and asks for a full replay after a missing base", async () => {
    const {backend, fallback, port} = setup();
    const sender=new PreviewPublicationSender();
    const mesh=(id:string,z:number):TriMeshData=>({id,name:id,layer:"Default",color:[214,92,92],
      positions:[[0,0,z],[1,0,z],[0,1,z]],normals:[[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2],edges:[]});
    const exact=(meshes:TriMeshData[]):EvaluationResult=>({...output,meshes,exactBlueprint:{complete:true,pins:[],
      visuals:meshes.map(m=>({entityId:m.id,node:m.id,port:"geometry"}))}});
    const a=mesh("a",1),b=mesh("b",2);
    const first=backend.evaluate(graph());
    port.onmessage!(new MessageEvent("message",{data:structuredClone(sender.encode(exact([a,b])))}));
    const old=await first;
    const second=backend.evaluate(graph(2)),next=exact([a,mesh("b",3)]);
    port.onmessage!(new MessageEvent("message",{data:structuredClone(sender.encode(next))}));
    const updated=await second;
    expect(updated).toEqual(next);expect(updated.meshes[0]).toBe(old.meshes[0]);
    const last=backend.evaluate(graph(3)),value=exact([a,mesh("b",4)]),packet=sender.encode(value);
    if(!("delta" in packet))throw Error("expected preview delta");
    port.onmessage!(new MessageEvent("message",{data:structuredClone({delta:{...packet.delta,baseGeneration:99999}})}));
    expect(port.postMessage).toHaveBeenNthCalledWith(4,null);
    expect(port.postMessage).toHaveBeenNthCalledWith(5,graph(3));
    sender.reset();port.onmessage!(new MessageEvent("message",{data:structuredClone(sender.encode(value))}));
    expect(await last).toEqual(value);expect(fallback).not.toHaveBeenCalled();
    backend.dispose();
  });

  it("decodes the next delta even when the preceding Worker result was superseded before GUI publication", async () => {
    const {backend,port}=setup(),sender=new PreviewPublicationSender();
    const mesh=(id:string,z:number):TriMeshData=>({id,name:id,layer:"Default",color:[214,92,92],
      positions:[[0,0,z]],normals:[[0,0,1]],indices:[],edges:[]});
    const exact=(meshes:TriMeshData[]):EvaluationResult=>({...output,meshes,exactBlueprint:{complete:true,pins:[],
      visuals:meshes.map(m=>({entityId:m.id,node:m.id,port:"geometry"}))}});
    const publish=vi.fn(),runtime=new EvaluationRuntime(graph(),backend,publish,vi.fn());
    const unchanged=mesh("keep",4),old=mesh("changing",1);
    const first=runtime.build();
    runtime.change(graph(2));
    const second=runtime.build();
    expect(await first).toEqual({state:"superseded"});
    port.onmessage!(new MessageEvent("message",{data:structuredClone(sender.encode(exact([unchanged,old])))}));
    await vi.waitFor(()=>expect(port.postMessage).toHaveBeenCalledTimes(2));
    const newer=exact([unchanged,mesh("changing",2)]),wire=sender.encode(newer);
    expect(wire).toHaveProperty("delta");
    port.onmessage!(new MessageEvent("message",{data:structuredClone(wire)}));
    expect(await second).toMatchObject({state:"ready",result:newer});
    expect(publish).toHaveBeenCalledTimes(1);
    expect(runtime.currentEvaluation?.result).toEqual(newer);
    runtime.dispose();
  });

  it("falls back when workers are blocked or fail to load", async () => {
    const { backend, fallback, spawn, port } = setup();
    const first = backend.evaluate(graph());
    port.onmessageerror!(new MessageEvent("messageerror"));
    await expect(first).resolves.toEqual(output);
    await backend.evaluate(graph(2));
    expect(spawn).toHaveBeenCalledOnce();
    expect(fallback).toHaveBeenCalledTimes(2);
    expect(port.terminate).toHaveBeenCalledOnce();
    const blocked = workerBackend(fallback, () => { throw new Error("CSP"); });
    await expect(blocked.evaluate(graph())).resolves.toEqual(output);
  });

  it("terminates an outstanding request without replaying it", async () => {
    const { backend, fallback, port } = setup();
    const pending = backend.evaluate(graph());
    backend.dispose();
    await expect(pending).rejects.toThrow("disposed");
    expect(port.terminate).toHaveBeenCalledOnce();
    expect(fallback).not.toHaveBeenCalled();
  });
});
