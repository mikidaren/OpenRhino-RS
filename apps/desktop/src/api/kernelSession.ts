import { invoke } from "@tauri-apps/api/core";
import type { CanonicalBody, CanonicalRequest } from "./canonicalKernel";

type Point = [number, number, number];
type DisplayPoint = readonly [number, number, number];
type Internal<T> = T extends { protocolVersion: 1; unit: "m" } ? Omit<T, "protocolVersion" | "unit"> : never;
type Creation = Internal<Extract<CanonicalRequest, { op: "createBox" | "createProfile" | "createWorldProfile" }>>;

export type KernelSessionMutation =
  | Creation
  | { op: "resizeFace"; shellId: string; faceId: string; distance: number }
  | { op: "translate"; shellId: string; delta: Point }
  | { op: "openRectThrough"; shellId: string; faceId: string; localMin: [number, number]; localMax: [number, number] }
  | { op: "delete"; shellId: string };

export type KernelSessionCheckpoint = {
  format: "tomo.kernel.session/1";
  documentId: string;
  revision: number;
  bodies: readonly CanonicalBody[];
  undo: readonly (readonly CanonicalBody[])[];
  redo: readonly (readonly CanonicalBody[])[];
};

export type KernelSessionCommand =
  | ({ op: "open" } & (
      { checkpoint?: KernelSessionCheckpoint; bodies?: never } |
      { checkpoint?: never; bodies: readonly CanonicalBody[] }
    ))
  | { op: "read" | "checkpoint" }
  | { op: "apply"; expectedRevision: number; command: KernelSessionMutation }
  | { op: "undo" | "redo" | "close"; expectedRevision: number }
  | { op: "restore"; expectedRevision: number; checkpoint: KernelSessionCheckpoint };

/** Display points and normals are local; the canonical body owns placement. */
export type KernelSessionBodyDisplay = {
  readonly positions: readonly DisplayPoint[];
  readonly normals: readonly DisplayPoint[];
  readonly indices: readonly number[];
  readonly edges: readonly DisplayPoint[];
  readonly triangleFaceIds: readonly string[];
  readonly edgeSegmentIds: readonly string[];
  readonly volume: number;
};
export type KernelSessionBody = { readonly body: CanonicalBody; readonly display: KernelSessionBodyDisplay };
export type KernelSessionReply =
  | { readonly protocolVersion: 1; readonly documentId: string; readonly ok: true;
      readonly revision: number; readonly bodies: readonly KernelSessionBody[];
      readonly checkpoint?: KernelSessionCheckpoint }
  | { readonly protocolVersion: 1; readonly documentId?: string; readonly ok: false;
      readonly error: { readonly code: string; readonly message: string } };

export type KernelSessionTransport = {
  request(command: KernelSessionCommand): Promise<KernelSessionReply>;
  dispose(): void;
};

type Pending = { accept(output: string): void; reject(error: Error): void };
type Failure = "invalidRequest" | "documentAlreadyBound" | "documentDisposed" |
  "kernelUnavailable" | "kernelTimeout" | "invalidKernelReply";
const boundDocuments = new Set<string>();

function fail(code: Failure): Error { return new Error(code); }
function record(value: unknown): Record<string, unknown> | undefined {
  return value !== null && typeof value === "object" && !Array.isArray(value)
    ? value as Record<string, unknown> : undefined;
}

function readReply(raw: string, doc: string, op: KernelSessionCommand["op"], revision?: number): KernelSessionReply {
  let reply: Record<string, unknown> | undefined;
  try { reply = record(JSON.parse(raw)); } catch { /* invalid kernel receipt */ }
  if (reply?.protocolVersion !== 1) throw fail("invalidKernelReply");
  if (reply.ok === false) {
    const error = record(reply.error);
    // Strict decoding can reject before it has a document id. Transport id
    // (Worker) or the direct invocation correlates this refusal, not geometry.
    if ((reply.documentId === undefined || reply.documentId === doc) &&
        typeof error?.code === "string" && error.code && typeof error.message === "string") {
      return reply as KernelSessionReply;
    }
  } else if (reply.ok === true && reply.documentId === doc &&
      typeof reply.revision === "number" && Number.isSafeInteger(reply.revision) && reply.revision >= 0 &&
      (revision === undefined || (op === "open" ? reply.revision >= revision : reply.revision === revision)) && Array.isArray(reply.bodies) &&
      (op !== "close" || reply.bodies.length === 0)) {
    if (op !== "checkpoint") {
      if (reply.checkpoint !== undefined) throw fail("invalidKernelReply");
      return reply as KernelSessionReply;
    }
    const checkpoint = record(reply.checkpoint);
    if (checkpoint?.format === "tomo.kernel.session/1" && checkpoint.documentId === doc &&
        checkpoint.revision === reply.revision && Array.isArray(checkpoint.bodies) &&
        Array.isArray(checkpoint.undo) && Array.isArray(checkpoint.redo)) return reply as KernelSessionReply;
  }
  throw fail("invalidKernelReply");
}


type WorkerService = {
  send(input: string, accept: Pending["accept"]): void;
  subscribe(client: (error: Error) => void): () => void;
  stop(error: Error): void;
};

let browserKernel: WorkerService | undefined;

// Keep a single Web kernel service, just like the native host. Closing a
// document keeps its revision tombstone in Rust, not in a JS cache.
function workerService(): WorkerService {
  if (browserKernel) return browserKernel;
  const port = new Worker(new URL("./kernelSession.worker.ts", import.meta.url), { type: "module" });
  const clients = new Set<(error: Error) => void>();
  const waiters = new Map<number, Pending["accept"]>();
  let sequence = 0;
  const service: WorkerService = {
    send(input, accept) {
      const id = ++sequence;
      waiters.set(id, accept);
      try { port.postMessage({ id, input }); }
      catch { service.stop(fail("kernelUnavailable")); }
    },
    subscribe(client) {
      clients.add(client);
      return () => { clients.delete(client); };
    },
    stop(error) {
      if (browserKernel !== service) return;
      browserKernel = undefined;
      port.terminate();
      waiters.clear();
      const toNotify = [...clients];
      clients.clear();
      for (const client of toNotify) client(error);
    },
  };
  port.onmessage = ({ data }) => {
    if (browserKernel !== service) return;
    const reply = record(data);
    const id = reply?.id;
    const accept = typeof id === "number" ? waiters.get(id) : undefined;
    if (!accept) return service.stop(fail("invalidKernelReply"));
    if (typeof reply?.output === "string" && reply.transportError === undefined) {
      waiters.delete(id as number);
      accept(reply.output);
    } else if (reply?.transportError === "kernelUnavailable" && reply.output === undefined) {
      service.stop(fail("kernelUnavailable"));
    } else {
      service.stop(fail("invalidKernelReply"));
    }
  };
  port.onerror = port.onmessageerror = () => service.stop(fail("kernelUnavailable"));
  return browserKernel = service;
}

/** One carrier per live document. No restart, replay, or mesh fallback on ambiguity. */
export function createKernelSessionTransport(documentId: string): KernelSessionTransport {
  if (typeof documentId !== "string" || !documentId) throw fail("invalidRequest");
  if (boundDocuments.has(documentId)) throw fail("documentAlreadyBound");

  const native = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
  let web: WorkerService | undefined;
  let unsubscribe: (() => void) | undefined;
  let stopped: Error | undefined;
  let inFlight: Pending | undefined;
  let queue = Promise.resolve();

  function stop(error: Error) {
    if (stopped) return;
    stopped = error;
    boundDocuments.delete(documentId);
    unsubscribe?.();
    unsubscribe = undefined;
    inFlight?.reject(error);
  }

  function exchange(input: string): Promise<string> {
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        if (web) web.stop(fail("kernelTimeout"));
        else stop(fail("kernelTimeout"));
      }, 30_000);
      const pending: Pending = {
        accept(output) {
          if (inFlight !== pending) return;
          clearTimeout(timer);
          inFlight = undefined;
          resolve(output);
        },
        reject(error) {
          if (inFlight !== pending) return;
          clearTimeout(timer);
          inFlight = undefined;
          reject(error);
        },
      };
      inFlight = pending;
      try {
        if (native) {
          void invoke<string>("kernel_session_command", { request: input }).then(
            output => {
              if (typeof output === "string") pending.accept(output);
              else if (inFlight === pending) stop(fail("invalidKernelReply"));
            },
            () => { if (inFlight === pending) stop(fail("kernelUnavailable")); },
          );
        } else {
          if (!web) {
            web = workerService();
            unsubscribe = web.subscribe(stop);
          }
          web.send(input, pending.accept);
        }
      } catch { stop(fail("kernelUnavailable")); }
    });
  }

  boundDocuments.add(documentId);
  return {
    request(command) {
      if (stopped) return Promise.reject(stopped);
      let input: string;
      let expected: number | undefined;
      let op: KernelSessionCommand["op"];
      try {
        op = command.op;
        if (Object.prototype.hasOwnProperty.call(command, "toJSON")) throw fail("invalidRequest");
        input = JSON.stringify({ ...command, protocolVersion: 1, documentId });
        if (command.op === "open") expected = command.checkpoint?.revision ?? 0;
        else if (command.op === "restore") {
          expected = Math.max(command.expectedRevision, command.checkpoint.revision) + 1;
        } else if ("expectedRevision" in command) {
          expected = op === "close" ? command.expectedRevision : command.expectedRevision + 1;
        }
      } catch { return Promise.reject(fail("invalidRequest")); }
      const result = queue.then(async () => {
        if (stopped) throw stopped;
        const raw = await exchange(input);
        if (stopped) throw stopped;
        let reply: KernelSessionReply;
        try { reply = readReply(raw, documentId, op, expected); }
        catch (error) { stop(fail("invalidKernelReply")); throw error; }
        if (op === "close" && reply.ok) stop(fail("documentDisposed"));
        return reply;
      });
      queue = result.then(() => {}, () => {});
      return result;
    },
    // Use the revision-checked close command for a clean native close. Dispose
    // immediately invalidates this client's pending publications, not sibling documents.
    dispose() { stop(fail("documentDisposed")); },
  };
}
