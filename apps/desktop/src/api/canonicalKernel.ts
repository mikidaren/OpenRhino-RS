import { matchesSplit, type SplitRequest, type SplitReply } from "./canonicalSplit";
export type { SplitIdentity, SplitReply, SplitRequest } from "./canonicalSplit";
import { invoke } from "@tauri-apps/api/core";
import type { TriMeshData } from "../types/blueprint";
import { isTauriRuntime } from "./bridge";
import { kernelWorker } from "./kernelWorker";
import type { PlacedPrismBody, PrismBody } from "./prismKernel";

type Point = [number, number, number];
type Vector = { x: number; y: number; z: number };
export type CanonicalPlane = Record<"origin" | "x_axis" | "y_axis" | "normal", Vector>;
export type CanonicalBody = {
  format: "tomo.brep/1";
  placement: CanonicalPlane;
  shell: { id: string; faces: string[]; topFace: string };
  vertices: { id: string; point: Point }[];
  edges: { id: string; start: string; end: string }[];
  coedges: { id: string; edge: string; reversed: boolean; next: string; twin: string }[];
  loops: { id: string; inner: boolean; first: string }[];
  faces: { id: string; loops: string[] }[];
};
export type CanonicalTopology = {
  shellId: string; topFaceId: string; volume: number;
  faces: { faceId: string; loops: { loopId: string; inner: boolean; edgeIds: string[]; corners: Point[] }[] }[];
};
type Envelope = { protocolVersion: 1; unit: "m" };
export type CanonicalRequest = Envelope & (
  | { op: "createBox"; shellId: string; dims: Point; placement?: CanonicalPlane }
  | { op: "createWorldProfile"; shellId: string; outer: Point[]; innerRings?: Point[][]; height: number; placement: CanonicalPlane }
  | { op: "createProfile"; shellId: string; outer: [number,number][]; height: number; placement?: CanonicalPlane } & (
      { inner?: [number,number][]; innerRings?: never } | { inner?: never; innerRings: [number,number][][] })
  | { op: "migrate"; sourceVersion: 1 | 3 | 4; archive: PrismBody }
  | { op: "migrate"; sourceVersion: 2; archive: PlacedPrismBody }
  | { op: "read"; body: CanonicalBody }
  | { op: "resizeFace"; body: CanonicalBody; faceId: string; distance: number }
  | { op: "translate"; body: CanonicalBody; delta: Point }
);
export type CanonicalReply = Envelope & (
  | { ok: true; body: CanonicalBody; localTopology: CanonicalTopology; localMesh: TriMeshData; triangleFaceIds: string[] }
  | { ok: false; error: string }
);

export function isCanonicalKernelEnabled() { return __CANONICAL_KERNEL__; }
const call = kernelWorker(() => new Worker(new URL("./canonical.worker.ts", import.meta.url), { type: "module" }));

function expected(req: CanonicalRequest): [string, CanonicalPlane] {
  const identity: CanonicalPlane = { origin:{x:0,y:0,z:0}, x_axis:{x:1,y:0,z:0},
    y_axis:{x:0,y:1,z:0}, normal:{x:0,y:0,z:1} };
  if (req.op === "createWorldProfile") return [req.shellId,req.placement];
  if (req.op === "createBox" || req.op === "createProfile") return [req.shellId,req.placement ?? identity];
  if (req.op !== "migrate") return [req.body.shell.id, req.body.placement];
  const vector = ([x, y, z]: Point) => ({ x, y, z });
  if (req.sourceVersion === 2) {
    const { origin, xAxis, yAxis, zAxis } = req.archive.placement;
    return [req.archive.local.shellId, { origin: vector(origin), x_axis: vector(xAxis),
      y_axis: vector(yAxis), normal: vector(zAxis) }];
  }
  return [req.archive.shellId, identity];
}

// Transport correlation only. Rust validates topology and generates the derived mesh.
function matches([id,frame]: [string,CanonicalPlane], reply: Extract<CanonicalReply, { ok: true }>, delta?: Point) {
  const { body, localTopology: topo, localMesh: mesh, triangleFaceIds: ids } = reply;
  const axes = ["origin", "x_axis", "y_axis", "normal"] as const;
  const xyz = ["x","y","z"] as const;
  if (!axes.every(k => xyz.every((v, i) => {
    const n = frame[k][v];
    return Number.isFinite(n) && body.placement[k][v] ===
      (delta && k === "origin" ? n + delta[i] : n);
  }))) return false;
  if (!id || body.format !== "tomo.brep/1" || body.shell.id !== id || topo.shellId !== id ||
      mesh.id !== id || topo.topFaceId !== body.shell.topFace || !Number.isFinite(topo.volume) ||
      topo.volume <= 0 || !Array.isArray(topo.faces) || !Array.isArray(mesh.positions) ||
      !Array.isArray(mesh.indices) || !Array.isArray(ids) || !ids.length || ids.length * 3 !== mesh.indices.length) return false;
  const faces = new Set(topo.faces.map(f => f.faceId));
  return faces.has(topo.topFaceId) && ids.every(id => faces.has(id)) &&
    topo.faces.every(f => Array.isArray(f.loops) && f.loops.length &&
      f.loops.every(l => typeof l.loopId === "string" && typeof l.inner === "boolean" &&
        Array.isArray(l.edgeIds) && Array.isArray(l.corners) && l.edgeIds.length === l.corners.length));
}

export function runCanonical(request: SplitRequest): Promise<SplitReply>;
export function runCanonical(request: CanonicalRequest): Promise<CanonicalReply>;
export async function runCanonical(request: CanonicalRequest | SplitRequest): Promise<CanonicalReply | SplitReply> {
  const fail = (error: string): Extract<CanonicalReply, { ok: false }> => ({ protocolVersion: 1, unit: "m", ok: false, error });
  if (!isCanonicalKernelEnabled()) return fail("kernelUnavailable");
  let input: string;
  try {
    input = JSON.stringify(request);
    if (!input || new TextEncoder().encode(input).length > 4 * 1024 * 1024) return fail("invalidRequest");
  } catch { return fail("invalidRequest"); }
  let raw;
  try {
    raw = isTauriRuntime() ? await invoke<string>("body_command", { input }) : await call(input);
  } catch { return fail("kernelUnavailable"); }
  if (typeof raw !== "string") return fail("kernelUnavailable");
  try {
    const reply = JSON.parse(raw);
    if (reply.protocolVersion === 1 && reply.unit === "m") {
      if (reply.ok === false && typeof reply.error === "string") return fail(reply.error);
      if (reply.ok === true) {
        const sent: CanonicalRequest | SplitRequest = JSON.parse(input);
        if (sent.op === "splitThickness") {
          if (matchesSplit(sent,reply,matches)) return reply;
        } else if (matches(expected(sent), reply, sent.op === "translate" ? sent.delta : undefined)) return reply;
      }
    }
  } catch { /* malformed or stale endpoint */ }
  return fail("invalidKernelReply");
}
