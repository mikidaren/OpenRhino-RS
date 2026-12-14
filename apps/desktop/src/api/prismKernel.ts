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

type ProfileEnvelope = { version: 3; unit: "m" };
export type ProfilePrismRequest = ProfileEnvelope & (
  | { op: "createProfile"; shellId: string; ring: [number, number][]; height: number }
  | { op: "read"; body: PrismBody }
  | { op: "resizeFace"; body: PrismBody; faceId: string; distance: number }
);
export type ProfilePrismReply = ProfileEnvelope & (
  | { ok: true; body: PrismBody; topology: PrismTopology; mesh: TriMeshData; triangleFaceIds: string[] }
  | { ok: false; error: string }
);

export type PrismLoop = Omit<PrismFace, "faceId">;
export type PiercedFace = { faceId: string; loops: PrismLoop[] };
export type PiercedTopology = { shellId: string; volume: number; faces: PiercedFace[] };
type PiercedEnvelope = { version: 4; unit: "m" };
export type PiercedPrismRequest = PiercedEnvelope & (
  | { op: "createPiercedProfile"; shellId: string; outer: [number, number][]; inner: [number, number][]; height: number }
  | { op: "read"; body: PrismBody }
  | { op: "resizeFace"; body: PrismBody; faceId: string; distance: number }
);
export type PiercedPrismReply = PiercedEnvelope & (
  | { ok: true; body: PrismBody; topology: PiercedTopology; mesh: TriMeshData; triangleFaceIds: string[] }
  | { ok: false; error: string }
);

export type PrismPlacement = { origin: Point; xAxis: Point; yAxis: Point; zAxis: Point };
export type PlacedPrismBody = { local: PrismBody; placement: PrismPlacement };
type PlacedEnvelope = { version: 2; unit: "m" };
export type PlacedPrismRequest = PlacedEnvelope & (
  | { op: "createBox"; shellId: string; dims: Point; placement: PrismPlacement }
  | { op: "read"; body: PlacedPrismBody }
  | { op: "translate"; body: PlacedPrismBody; delta: Point }
  | { op: "resizeFace"; body: PlacedPrismBody; faceId: string; distance: number }
);
export type PlacedPrismReply = PlacedEnvelope & (
  | { ok: true; body: PlacedPrismBody; localTopology: PrismTopology; localMesh: TriMeshData; triangleFaceIds: string[] }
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

function matches(shell: string, body: PrismBody, topology: PrismTopology | PiercedTopology, mesh: TriMeshData, ids: string[]) {
  return shell && body?.shellId === shell && body.solid &&
    topology?.shellId === shell && Array.isArray(topology.faces) &&
    mesh?.id === shell && Array.isArray(mesh.positions) &&
    Array.isArray(mesh.indices) && Array.isArray(ids) && ids.length * 3 === mesh.indices.length;
}

// Only a world translation may change the origin. Orthogonality and
// displacement precision are authoritative in Rust, never approximated here.
function samePlacement(a: PrismPlacement, b: PrismPlacement, delta?: Point) {
  return (["origin", "xAxis", "yAxis", "zAxis"] as const).every(k =>
    Array.isArray(a?.[k]) && a[k].length === 3 && Array.isArray(b?.[k]) && b[k].length === 3 &&
    a[k].every((v, i) => Number.isFinite(v) && Number.isFinite(b[k][i]) &&
      (k === "origin" && delta ? v + delta[i] : v) === b[k][i]));
}

type Request = PrismRequest | PlacedPrismRequest | ProfilePrismRequest | PiercedPrismRequest;
type Reply = PrismReply | PlacedPrismReply | ProfilePrismReply | PiercedPrismReply;

/** Never interpret a local mesh as world geometry or downgrade a placed body. */
export function runPrismCommand(request: PrismRequest): Promise<PrismReply>;
export function runPrismCommand(request: PlacedPrismRequest): Promise<PlacedPrismReply>;
export function runPrismCommand(request: ProfilePrismRequest): Promise<ProfilePrismReply>;
export function runPrismCommand(request: PiercedPrismRequest): Promise<PiercedPrismReply>;
export function runPrismCommand(request: Request): Promise<Reply>;
export async function runPrismCommand(request: Request): Promise<Reply> {
  const version = request.version;
  const failure = (error: string): Reply => ({ version, unit: "m", ok: false, error });
  try {
    const input = JSON.stringify(request);
    const raw = isTauriRuntime() ? await invoke<string>("prism_command", { input })
      : __PRISM_WASM__ ? await callWorker(input) : undefined;
    if (typeof raw !== "string") return failure("kernelUnavailable");
    const reply: Reply = JSON.parse(raw);
    if (reply?.version !== version || reply.unit !== "m") return failure("invalidKernelReply");
    if (reply.ok === false && typeof reply.error === "string") return reply;
    if (reply.ok === true && (reply.version === 1 || reply.version === 3) && (request.version === 1 || request.version === 3)) {
      const shell = request.op === "createBox" || request.op === "createProfile" ? request.shellId : request.body.shellId;
      if (matches(shell, reply.body, reply.topology, reply.mesh, reply.triangleFaceIds)) return reply;
    }
    if (reply.ok === true && reply.version === 4 && request.version === 4) {
      const shell = request.op === "createPiercedProfile" ? request.shellId : request.body.shellId;
      if (matches(shell, reply.body, reply.topology, reply.mesh, reply.triangleFaceIds) &&
          reply.topology.faces.every(face => Array.isArray(face.loops) && face.loops.length &&
            face.loops.every(loop => typeof loop.loopId === "string" &&
              Array.isArray(loop.edgeIds) && Array.isArray(loop.corners)))) return reply;
    }
    if (reply.ok === true && reply.version === 2 && request.version === 2) {
      // Match the serialized request, even if a caller mutated its arrays while awaiting IPC.
      const sent: PlacedPrismRequest = JSON.parse(input);
      const shell = sent.op === "createBox" ? sent.shellId : sent.body.local.shellId;
      const frame = sent.op === "createBox" ? sent.placement : sent.body.placement;
      const delta = sent.op === "translate" ? sent.delta : undefined;
      if (samePlacement(frame, reply.body?.placement, delta) &&
          matches(shell, reply.body.local, reply.localTopology, reply.localMesh, reply.triangleFaceIds)) return reply;
    }
    return failure("invalidKernelReply");
  } catch {
    return failure("kernelUnavailable");
  }
}
