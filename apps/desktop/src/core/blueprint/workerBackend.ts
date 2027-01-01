import type { BlueprintGraph, EvaluationResult } from "../../types/blueprint";
import type { EvaluationBackend } from "./evaluationRuntime";

export type EvaluationReply = { result: EvaluationResult } | { error: string };

function createWorker() {
  return new Worker(new URL("./evaluation.worker.ts", import.meta.url), { type: "module" });
}

/** Single-flight transport owned by EvaluationRuntime. Keep the worker warm
 * across edits. Fall back only on transport failure, never on graph errors. */
export function workerBackend(
  fallback: EvaluationBackend["evaluate"],
  spawn = createWorker,
): EvaluationBackend {
  let worker: Worker | undefined;
  let unavailable = false;
  let cancel: (() => void) | undefined;

  function close() {
    worker?.terminate();
    worker = undefined;
  }

  return {
    async evaluate(graph) {
      if (unavailable) return fallback(graph);
      if (cancel) throw new Error("Blueprint worker is busy");
      try {
        worker ??= spawn();
      } catch {
        unavailable = true;
        return fallback(graph);
      }
      const port = worker;
      return new Promise<EvaluationResult>((resolve, reject) => {
        function clear() {
          port.onmessage = port.onerror = port.onmessageerror = null;
          cancel = undefined;
        }
        function retry() {
          clear();
          close();
          unavailable = true;
          resolve(fallback(graph));
        }
        cancel = () => {
          clear();
          reject(new Error("Blueprint worker disposed"));
        };
        port.onmessage = ({ data }: MessageEvent<EvaluationReply>) => {
          clear();
          if ("error" in data) reject(new Error(data.error));
          else resolve(data.result);
        };
        port.onerror = retry;
        port.onmessageerror = retry;
        try {
          port.postMessage(graph);
        } catch {
          retry();
        }
      });
    },
    resetPreview() {
      // Idle project changes keep the initialized WASM worker, not its receipt.
      if(!worker||cancel)return;
      try {worker.postMessage(null);} catch {close();}
    },
    dispose() {
      cancel?.();
      close();
    },
  };
}
