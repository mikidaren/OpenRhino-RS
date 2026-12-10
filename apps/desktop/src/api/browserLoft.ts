import type { BlueprintGraph, EvaluationResult } from "../types/blueprint";
import type { LoftWorkerRequest, LoftWorkerResponse } from "../core/blueprint/loftWorker";

const pending = new Map<number, {
  resolve: (result: EvaluationResult) => void;
  reject: (error: Error) => void;
}>();
let worker: Worker | undefined;
let requestId = 0;

function getWorker(): Worker {
  if (worker) return worker;
  const next = new Worker(new URL("../core/blueprint/loftWorker.ts", import.meta.url), { type: "module" });
  next.addEventListener("message", ({ data }: MessageEvent<LoftWorkerResponse>) => {
    const request = pending.get(data.id);
    if (!request) return;
    pending.delete(data.id);
    if ("result" in data) request.resolve(data.result);
    else request.reject(new Error(data.error));
  });
  const reset = () => {
    next.terminate();
    if (worker !== next) return;
    worker = undefined;
    for (const request of pending.values()) {
      request.reject(new Error("Browser NURBS worker stopped during evaluation."));
    }
    pending.clear();
  };
  next.addEventListener("error", reset);
  next.addEventListener("messageerror", reset);
  worker = next;
  return next;
}

export function evaluateWithBrowserLoft(graph: BlueprintGraph): Promise<EvaluationResult> {
  const engine = getWorker();
  const id = ++requestId;
  return new Promise((resolve, reject) => {
    pending.set(id, { resolve, reject });
    try {
      engine.postMessage({ id, graph } satisfies LoftWorkerRequest);
    } catch (error) {
      pending.delete(id);
      reject(error);
    }
  });
}
