import { invoke } from "@tauri-apps/api/core";
import { isTauriRuntime } from "./bridge";
import type { TriMeshData } from "../types/blueprint";

type Point = [number, number, number];
type Envelope = { version: 1; unit: "m" };
export type PrismBody = { shellId: string; solid: unknown };
export type PrismFace = { faceId: string; loopId: string; edgeIds: string[]; corners: Point[] };
export type PrismTopology = { shellId: string; volume: number; faces: PrismFace[] };
export type PrismRequest = Envelope & (
  | { op: "createBox"; shellId: string; dims: Point }
  | { op: "read"; body: PrismBody }
  | { op: "resizeFace"; body: PrismBody; faceId: string; distance: number }
);
export type PrismReply = Envelope & (
  | { ok: true; body: PrismBody; topology: PrismTopology; mesh: TriMeshData; triangleFaceIds: string[] }
  | { ok: false; error: string }
);

export function isPrismKernelEnabled(): boolean {
  return isTauriRuntime() || __PRISM_WASM__;
}

let worker: Worker | undefined;
let sequence = 0;
const pending = new Map<number, (raw?: string) => void>();

function stop(port: Worker) {
  if (worker !== port) return;
  worker = undefined;
  port.terminate();
  pending.forEach(done => done());
}

function start() {
  const port = new Worker(new URL("./prism.worker.ts", import.meta.url), { type: "module" });
  port.onerror = port.onmessageerror = () => stop(port);
  port.onmessage = ({ data }) => {
    if (port !== worker) return;
    const done = pending.get(data?.id);
    if (!done || typeof data.output !== "string") return stop(port);
    done(data.output);
  };
  return port;
}

function callWorker(input: string) {
  const port = worker ??= start();
  const id = ++sequence;
  return new Promise<string | undefined>(resolve => {
    const timer = setTimeout(() => stop(port), 30_000);
    pending.set(id, raw => {
      clearTimeout(timer);
      pending.delete(id);
      resolve(raw);
    });
    try { port.postMessage({ id, input }); } catch { stop(port); }
  });
}

function failure(error: string): PrismReply {
  return { version: 1, unit: "m", ok: false, error };
}

/** Only transport and a response-envelope check. Never reconstruct geometry here. */
export async function runPrismCommand(request: PrismRequest): Promise<PrismReply> {
  try {
    const shell = request.op === "createBox" ? request.shellId : request.body.shellId;
    const input = JSON.stringify(request);
    const raw = isTauriRuntime() ? await invoke<string>("prism_command", { input })
      : __PRISM_WASM__ ? await callWorker(input) : undefined;
    if (typeof raw !== "string") return failure("kernelUnavailable");
    const reply: PrismReply = JSON.parse(raw);
    if (reply?.version === 1 && reply.unit === "m") {
      if (reply.ok === false && typeof reply.error === "string") return reply;
      if (reply.ok === true && reply.body?.shellId === shell && reply.body.solid &&
          reply.topology?.shellId === shell && Array.isArray(reply.topology.faces) &&
          reply.mesh?.id === shell && Array.isArray(reply.mesh.positions) &&
          Array.isArray(reply.mesh.indices) && Array.isArray(reply.triangleFaceIds) &&
          reply.triangleFaceIds.length * 3 === reply.mesh.indices.length) return reply;
    }
    return failure("invalidKernelReply");
  } catch {
    return failure("kernelUnavailable");
  }
}
