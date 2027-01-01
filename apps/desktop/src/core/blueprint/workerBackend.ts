import type { BlueprintGraph, EvaluationResult } from "../../types/blueprint";
import type { EvaluationBackend } from "./evaluationRuntime";
import {PreviewPublicationReceiver,type PreviewPublicationReply} from "./previewPublicationDelta";

export type EvaluationReply = PreviewPublicationReply | { error: string };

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
  const publication=new PreviewPublicationReceiver();

  function close() {
    worker?.terminate();
    worker = undefined;
    publication.reset();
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
        let replayed=false;
        port.onmessage = ({ data }: MessageEvent<EvaluationReply>) => {
          if(data&&"error" in data){
            publication.reset();clear();reject(new Error(data.error));return;
          }
          let result:EvaluationResult|undefined;
          try {result=publication.accept(data);} catch {publication.reset();}
          if(result){clear();resolve(result);return;}
          if(replayed){retry();return;}
          // A missing private basis cannot publish partial results. Keep the
          // Worker warm, but request a fresh full authoritative evaluation.
          replayed=true;publication.reset();
          try {port.postMessage(null);port.postMessage(graph);} catch {retry();}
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
      publication.reset();
      try {worker.postMessage(null);} catch {close();}
    },
    dispose() {
      cancel?.();
      close();
    },
  };
}
