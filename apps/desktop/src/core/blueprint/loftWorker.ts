/// <reference types="vite/client" />
import type { BlueprintGraph, EvaluationResult } from "../../types/blueprint";
import type { LoftKernel, LoftRequest } from "./loftKernel";
import { evaluateGraphLocal } from "./localEval";

interface KernelModule {
  default: () => Promise<unknown>;
  loft_json: (input: string) => string;
}

let loading: Promise<LoftKernel> | undefined;
function getKernel(): Promise<LoftKernel> {
  loading ??= (async () => {
    const url = new URL(`${import.meta.env.BASE_URL}nurbs/loft.js`, self.location.origin);
    const wasm = (await import(/* @vite-ignore */ url.href)) as KernelModule;
    await wasm.default();
    return (input: LoftRequest) => JSON.parse(wasm.loft_json(JSON.stringify(input)));
  })().catch((error: unknown) => {
    loading = undefined;
    throw error;
  });
  return loading;
}

export interface LoftWorkerRequest {
  id: number;
  graph: BlueprintGraph;
}

export type LoftWorkerResponse =
  | { id: number; result: EvaluationResult }
  | { id: number; error: string };

self.addEventListener("message", async ({ data }: MessageEvent<LoftWorkerRequest>) => {
  const { id, graph } = data;
  const kernel = await getKernel().catch(() => undefined);
  try {
    self.postMessage({ id, result: evaluateGraphLocal(graph, kernel) } satisfies LoftWorkerResponse);
  } catch (error) {
    self.postMessage({ id, error: String(error) } satisfies LoftWorkerResponse);
  }
});
