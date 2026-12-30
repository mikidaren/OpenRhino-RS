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
  | { op: "restore" | "validateRestore"; expectedRevision: number; checkpoint: KernelSessionCheckpoint };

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
export type KernelRestoreValidation=Readonly<{checkpointRevision:number;nextRevision:number}>;

export type KernelSessionReply =
  | { readonly protocolVersion: 1; readonly documentId: string; readonly ok: true;
      readonly revision: number; readonly bodies: readonly KernelSessionBody[];
      readonly checkpoint?: KernelSessionCheckpoint; readonly restoreValidation?: KernelRestoreValidation }
  | { readonly protocolVersion: 1; readonly documentId?: string; readonly ok: false;
      readonly error: { readonly code: string; readonly message: string } };

export type KernelSessionTransport = {
  request(command: KernelSessionCommand): Promise<KernelSessionReply>;
  /** Revoke this client now, then revision-close its Rust document before rebind. */
  retire(): Promise<void>;
  /** Revoke only this client, without asserting that the Rust document closed. */
  dispose(): void;
};

type Pending = { accept(output: string): void; reject(error: Error): void };
type Failure = "invalidRequest" | "documentAlreadyBound" | "documentNotOpen" | "documentDisposed" |
  "kernelUnavailable" | "kernelTimeout" | "invalidKernelReply" | "kernelCheckpointRequired";
const boundDocuments = new Set<string>();

function fail(code: Failure): Error { return new Error(code); }
function record(value: unknown): Record<string, unknown> | undefined {
  return value !== null && typeof value === "object" && !Array.isArray(value)
    ? value as Record<string, unknown> : undefined;
}

function readReply(raw: string, doc: string, op: KernelSessionCommand["op"], revision?: number, validation?:KernelRestoreValidation): KernelSessionReply {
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
    // A sidecar is only a proof of no-write preflight, never a body edit ACK.
    if(reply.preview!==undefined)throw fail("invalidKernelReply");
    if(op==="validateRestore"){
      const validated=record(reply.restoreValidation);
      if(reply.checkpoint!==undefined||!validation||!validated||Object.keys(validated).length!==2||
          validated.checkpointRevision!==validation.checkpointRevision||validated.nextRevision!==validation.nextRevision)
        throw fail("invalidKernelReply");
      return reply as KernelSessionReply;
    }
    if(reply.restoreValidation!==undefined)throw fail("invalidKernelReply");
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
  send(doc: string, input: string, accept: Pending["accept"]): () => void;
  closed(doc: string): void;
  subscribe(client: (error: Error) => void): () => void;
};

let browserKernel: WorkerService | undefined;
const lostDocuments = new Set<string>();

// Keep a single Web kernel service, just like the native host. Closing a
// document keeps its revision tombstone in Rust, not in a JS cache.
function workerService(): WorkerService {
  if (browserKernel) return browserKernel;
  const port = new Worker(new URL("./kernelSession.worker.ts", import.meta.url), { type: "module" });
  const clients = new Set<(error: Error) => void>();
  const waiters = new Map<number, Pending["accept"]>();
  // A lost reply does not establish whether Rust still owns the document.
  const possiblyOpen = new Set<string>();
  let sequence = 0;
  function crash(error: Error) {
    if (browserKernel !== service) return;
    browserKernel = undefined;
    for (const doc of possiblyOpen) lostDocuments.add(doc);
    possiblyOpen.clear();
    port.terminate();
    waiters.clear();
    const toNotify = [...clients];
    clients.clear();
    for (const client of toNotify) client(error);
  }
  const service: WorkerService = {
    send(doc, input, accept) {
      const id = ++sequence;
      waiters.set(id, accept);
      try {
        port.postMessage({ id, input });
        possiblyOpen.add(doc);
      } catch { crash(fail("kernelUnavailable")); }
      return () => { waiters.delete(id); };
    },
    closed(doc) { possiblyOpen.delete(doc); },
    subscribe(client) {
      clients.add(client);
      return () => { clients.delete(client); };
    },
  };
  port.onmessage = ({ data }) => {
    if (browserKernel !== service) return;
    const reply = record(data);
    const id = reply?.id;
    if (typeof id !== "number" || !Number.isSafeInteger(id) || id < 1 || id > sequence) {
      return crash(fail("invalidKernelReply"));
    }
    // Sequence numbers are never reused within this Worker. A reply for an
    // already delivered or abandoned ID cannot affect any live document.
    const accept = waiters.get(id);
    if (!accept) return;
    waiters.delete(id);
    if (typeof reply?.output === "string" && reply.transportError === undefined) {
      accept(reply.output);
    } else if (reply?.transportError === "kernelUnavailable" && reply.output === undefined) {
      crash(fail("kernelUnavailable"));
    } else {
      crash(fail("invalidKernelReply"));
    }
  };
  port.onerror = port.onmessageerror = () => crash(fail("kernelUnavailable"));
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
  let ownedRevision: number | undefined;
  let cleanlyClosed = false;
  let retiring: Promise<void> | undefined;
  const disposed = fail("documentDisposed");
  const publications = new Set<(error: Error) => void>();

  function stop(error: Error) {
    if (stopped) return;
    stopped = error;
    if (!retiring) boundDocuments.delete(documentId);
    unsubscribe?.();
    unsubscribe = undefined;
    inFlight?.reject(error);
  }

  function exchange(input: string): Promise<string> {
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => { abandon?.(); stop(fail("kernelTimeout")); }, 30_000);
      let abandon: (() => void) | undefined;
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
          abandon?.();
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
          abandon = web.send(documentId, input, pending.accept);
        }
      } catch { stop(fail("kernelUnavailable")); }
    });
  }

  function retire(): Promise<void> {
    if (retiring) return retiring;
    if (stopped) return cleanlyClosed ? Promise.resolve() : Promise.reject(stopped);
    // Revoke delivery now. Keep draining just the request that actually
    // went out: Rust may commit it, so use its received revision to close.
    retiring = queue.then(async () => {
      if (stopped) throw stopped;
      if (ownedRevision !== undefined) {
        const revision = ownedRevision;
        const raw = await exchange(JSON.stringify({
          protocolVersion: 1, documentId, op: "close", expectedRevision: revision,
        }));
        if (stopped) throw stopped;
        const reply = readReply(raw, documentId, "close", revision);
        if (!reply.ok) throw Error(reply.error.code);
        web?.closed(documentId);
        ownedRevision = undefined;
      }
      cleanlyClosed = true;
      stop(disposed);
    }).catch(error => {
      const failure = error instanceof Error ? error : fail("kernelUnavailable");
      stop(failure);
      throw failure;
    }).finally(() => { boundDocuments.delete(documentId); });
    for (const revoke of publications) revoke(disposed);
    publications.clear();
    return retiring;
  }

  function publish(result: Promise<KernelSessionReply>): Promise<KernelSessionReply> {
    return new Promise((resolve, reject) => {
      publications.add(reject);
      void result.then(
        reply => { publications.delete(reject); resolve(reply); },
        error => { publications.delete(reject); reject(error); },
      );
    });
  }

  boundDocuments.add(documentId);
  return {
    request(command) {
      if (stopped) return Promise.reject(stopped);
      if (retiring) return Promise.reject(disposed);
      let input: string;
      let expected: number | undefined;
      let validation:KernelRestoreValidation|undefined;
      let op: KernelSessionCommand["op"];
      try {
        op = command.op;
        if (Object.prototype.hasOwnProperty.call(command, "toJSON")) throw fail("invalidRequest");
        input = JSON.stringify({ ...command, protocolVersion: 1, documentId });
        if (command.op === "open") expected = command.checkpoint?.revision ?? 0;
        else if (command.op === "restore") {
          expected = Math.max(command.expectedRevision, command.checkpoint.revision) + 1;
        } else if(command.op==="validateRestore"){
          expected=command.expectedRevision;
          validation={checkpointRevision:command.checkpoint.revision,nextRevision:Math.max(expected,command.checkpoint.revision)+1};
          if(!Number.isSafeInteger(validation.nextRevision))throw fail("invalidRequest");
        } else if ("expectedRevision" in command) {
          expected = op === "close" ? command.expectedRevision : command.expectedRevision + 1;
        }
      } catch { return Promise.reject(fail("invalidRequest")); }
      const result = queue.then(async () => {
        if (stopped) throw stopped;
        if (retiring) throw disposed;
        if (op !== "open" && ownedRevision === undefined) throw fail("documentNotOpen");
        if (!native && op === "open" && lostDocuments.has(documentId)) {
          // Inspect the bytes we will actually send. Rust validates the
          // checkpoint and its whole history before publishing a document.
          const checkpoint = record(record(JSON.parse(input))?.checkpoint);
          if (checkpoint?.format !== "tomo.kernel.session/1" || checkpoint.documentId !== documentId) {
            throw fail("kernelCheckpointRequired");
          }
        }
        const raw = await exchange(input);
        if (stopped) throw stopped;
        let reply: KernelSessionReply;
        try { reply = readReply(raw, documentId, op, expected,validation); }
        catch (error) { stop(fail("invalidKernelReply")); throw error; }
        if (reply.ok) {
          if (op === "close") {
            web?.closed(documentId);
            ownedRevision = undefined;
            cleanlyClosed = true;
            if (!retiring) stop(disposed);
          } else {
            if (!native && op === "open") lostDocuments.delete(documentId);
            if(op!=="validateRestore")ownedRevision = reply.revision;
          }
        }
        if (retiring) throw disposed;
        return reply;
      });
      queue = result.then(() => {}, () => {});
      return publish(result);
    },
    retire,
    dispose() { if (!retiring) stop(disposed); },
  };
}
