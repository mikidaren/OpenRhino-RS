import { resizeReceipt } from "./canonicalResize";
import { translateReceipt } from "./canonicalTranslate";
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
  | { op: "openRectThrough"; body: CanonicalBody; shellId: string; faceId: string;
      localMin: [number,number]; localMax: [number,number] }
  | { op: "resizeFace"; body: CanonicalBody; faceId: string; distance: number }
  | { op: "translate"; body: CanonicalBody; delta: Point }
);
export type OpenRectThroughRequest = Extract<CanonicalRequest, { op: "openRectThrough" }>;
export type CanonicalReply = Envelope & (
  | { ok: true; body: CanonicalBody; localTopology: CanonicalTopology; localMesh: TriMeshData; triangleFaceIds: string[] }
  | { ok: false; error: string }
);

export function isCanonicalKernelEnabled() { return __CANONICAL_KERNEL__; }
// Read is admitted independently of legacy authoring. A missing Rust
// artifact or IPC command is still an explicit transport failure.
export function isCanonicalArchiveReadEnabled() { return true; }
const call = kernelWorker(() => new Worker(new URL("./canonical.worker.ts", import.meta.url),
  { type: "module", name: "tomo-canonical-authoring" }));
const callArchiveRead = kernelWorker(() => new Worker(new URL("./canonical.worker.ts", import.meta.url),
  { type: "module", name: "tomo-canonical-archive" }));

// Check the echoed named archive, not merely its ID/frame. Accept JSON
// property-order variation without conflating records or ordered arrays.
function sameNamedRecord(a: unknown, b: unknown): boolean {
  if (a === b) return true;
  if (Array.isArray(a) || Array.isArray(b)) {
    return Array.isArray(a) && Array.isArray(b) && a.length === b.length &&
      a.every((v, i) => sameNamedRecord(v, b[i]));
  }
  if (!a || !b || typeof a !== "object" || typeof b !== "object") return false;
  const x = a as Record<string, unknown>, y = b as Record<string, unknown>;
  const keys = Object.keys(x);
  return keys.length === Object.keys(y).length && keys.every(k =>
    Object.prototype.hasOwnProperty.call(y, k) && sameNamedRecord(x[k], y[k]));
}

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
function matches([id,frame]: [string,CanonicalPlane], reply: Extract<CanonicalReply, { ok: true }>) {
  const { body, localTopology: topo, localMesh: mesh, triangleFaceIds: ids } = reply;
  const axes = ["origin", "x_axis", "y_axis", "normal"] as const;
  const xyz = ["x","y","z"] as const;
  if (!axes.every(k => xyz.every(v => {
    const n = frame[k][v];
    return Number.isFinite(n) && body.placement[k][v]===n;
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

// An old read or a different same-area window can have exactly the same
// shell, frame and top handle. Correlate the new loop by ID and local bounds,
// independent of the kernel's face order, seam and winding.
function matchesOpening(req: OpenRectThroughRequest, reply: Extract<CanonicalReply, { ok: true }>) {
  const { body, localTopology: topo, triangleFaceIds } = reply;
  const { shellId, faceId, localMin, localMax } = req;
  if (shellId !== req.body.shell.id || !faceId || faceId !== req.body.shell.topFace ||
      faceId !== body.shell.topFace || ![localMin,localMax].every(p =>
        Array.isArray(p) && p.length === 2 && p.every(Number.isFinite)) ||
      localMin[0] >= localMax[0] || localMin[1] >= localMax[1]) return false;

  const faces = new Set(body.shell.faces), displayed = new Set(triangleFaceIds);
  if (faces.size !== req.body.shell.faces.length + 4 ||
      !req.body.shell.faces.every(id => faces.has(id)) ||
      !body.shell.faces.every(id => displayed.has(id))) return false;
  const rings = topo.faces.find(f => f.faceId === faceId)?.loops.filter(l => l.inner);
  if (rings?.length !== 1) return false;
  const { loopId, corners } = rings[0];
  if (!body.faces.find(f => f.id === faceId)?.loops.includes(loopId) ||
      !body.loops.some(l => l.id === loopId && l.inner) || corners.length !== 4) return false;
  const seen = new Set<number>();
  for (const [x,y] of corners) {
    if ((x !== localMin[0] && x !== localMax[0]) || (y !== localMin[1] && y !== localMax[1])) return false;
    seen.add(Number(x === localMax[0]) + 2 * Number(y === localMax[1]));
  }
  return seen.size === 4;
}

export type PlanarStepRequest = Envelope & { op: "exportPlanarStep"; body: CanonicalBody };
export type PlanarStepReply = (Envelope & { ok: true; shellId: string; step: string }) |
  Extract<CanonicalReply, { ok: false }>;

function singleStepInput(req: PlanarStepRequest) {
  const body = req.body;
  return Object.keys(req).length === 4 && req.protocolVersion === 1 && req.unit === "m" &&
    body?.format === "tomo.brep/1" && typeof body.shell?.id === "string" && !!body.shell.id &&
    Array.isArray(body.faces) && body.faces.length > 0;
}

// Correlate the deterministic writer's single-shell envelope, not a general
// STEP reader. Only Rust can validate the graph and derive the exact faces.
function matchesStep(req: PlanarStepRequest, reply: Extract<PlanarStepReply, { ok: true }>) {
  const { step } = reply;
  if (Object.keys(reply).length !== 5 || req.body.shell.id !== reply.shellId ||
      typeof step !== "string" || step.length > 1024 * 1024 || /[^\n -~]/.test(step) ||
      !step.startsWith("ISO-10303-21;\nHEADER;\n") || !step.endsWith("ENDSEC;\nEND-ISO-10303-21;\n") ||
      !step.includes("FILE_SCHEMA(('AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }'));\nENDSEC;\nDATA;\n") ||
      !step.includes("SI_UNIT(.MILLI.,.METRE.)") || step.includes("POLYLINE(")) return false;
  const shell = /^#(\d+)=CLOSED_SHELL\('',\(#[\d,#]+\)\);$/m.exec(step);
  const solid = /^#(\d+)=MANIFOLD_SOLID_BREP\('',#(\d+)\);$/m.exec(step);
  const rep = /^#\d+=ADVANCED_BREP_SHAPE_REPRESENTATION\('',\(#\d+,#(\d+)\),#\d+\);$/m.exec(step);
  return !!shell && !!solid && !!rep && solid[2] === shell[1] && rep[1] === solid[1] &&
    ["CLOSED_SHELL(", "MANIFOLD_SOLID_BREP(", "ADVANCED_BREP_SHAPE_REPRESENTATION("]
      .every(token => step.indexOf(token) === step.lastIndexOf(token)) &&
    step.match(/=ADVANCED_FACE\(/g)?.length === req.body.faces.length;
}

export function runCanonical(request: PlanarStepRequest, signal?: AbortSignal): Promise<PlanarStepReply>;
export function runCanonical(request: SplitRequest): Promise<SplitReply>;
export function runCanonical(request: CanonicalRequest): Promise<CanonicalReply>;
export async function runCanonical(request: CanonicalRequest | SplitRequest | PlanarStepRequest,
  signal?: AbortSignal): Promise<CanonicalReply | SplitReply | PlanarStepReply> {
  const fail = (error: string): Extract<CanonicalReply, { ok: false }> => ({ protocolVersion: 1, unit: "m", ok: false, error });
  if (signal?.aborted) return fail("cancelled");
  const archiveRead = request.op === "read";
  if (!archiveRead && !isCanonicalKernelEnabled()) return fail("kernelUnavailable");
  let input: string;
  let sentArchiveRead: Extract<CanonicalRequest,{op:"read"}> | undefined;
  let sentStep: PlanarStepRequest | undefined;
  try {
    input = JSON.stringify(request);
    if (!input || new TextEncoder().encode(input).length > 4 * 1024 * 1024) return fail("invalidRequest");
    if (archiveRead) {
      // Gate the actual wire operation, not only the source object's property.
      const sent = JSON.parse(input);
      if (sent?.op !== "read") return fail("invalidRequest");
      sentArchiveRead = sent;
    }
    if (request.op === "exportPlanarStep") {
      const sent: PlanarStepRequest = JSON.parse(input);
      if (sent.op !== request.op || !singleStepInput(sent)) return fail("invalidRequest");
      sentStep = sent;
    }
  } catch { return fail("invalidRequest"); }
  let raw;
  // Cancel this read only. The shared worker still owns its outstanding IDs;
  // an already sent native call or worker job may finish without publication.
  let abort: (() => void) | undefined;
  try {
    if (signal?.aborted) return fail("cancelled");
    const pending = isTauriRuntime()
      ? invoke<string>(archiveRead ? "body_archive_read" : "body_command", { input })
      : archiveRead ? callArchiveRead(input) : call(input);
    raw = signal ? await Promise.race([pending, new Promise<undefined>(resolve => {
      abort = () => resolve(undefined);
      signal.addEventListener("abort", abort, { once: true });
    })]) : await pending;
    if (signal?.aborted) return fail("cancelled");
  } catch { return fail(signal?.aborted ? "cancelled" : "kernelUnavailable"); }
  finally { if (abort) signal?.removeEventListener("abort", abort); }
  if (typeof raw !== "string") return fail("kernelUnavailable");
  try {
    const reply = JSON.parse(raw);
    if (reply.protocolVersion === 1 && reply.unit === "m") {
      if (reply.ok === false && typeof reply.error === "string") return fail(reply.error);
      if (reply.ok === true) {
        if (sentStep) return matchesStep(sentStep, reply) ? reply : fail("invalidKernelReply");
        if (sentArchiveRead) {
          return matches(expected(sentArchiveRead), reply) && sameNamedRecord(sentArchiveRead.body, reply.body)
            ? reply : fail("invalidKernelReply");
        }
        const sent: CanonicalRequest | SplitRequest = JSON.parse(input);
        if (sent.op === "splitThickness") {
          if (matchesSplit(sent,reply,matches)) return reply;
        } else if (sent.op === "resizeFace") {
          const edit = resizeReceipt(sent.body,sent.faceId,sent.distance);
          if (edit && matches([sent.body.shell.id,edit.placement],reply) && edit.matches(reply.body)) return reply;
        } else if (sent.op === "translate") {
          const edit=translateReceipt(sent.body,sent.delta);
          if (edit && matches([sent.body.shell.id,edit.placement],reply) && edit.matches(reply.body)) return reply;
        } else if (matches(expected(sent),reply) &&
                   (sent.op !== "openRectThrough" || matchesOpening(sent, reply))) return reply;
      }
    }
  } catch { /* malformed or stale endpoint */ }
  return fail("invalidKernelReply");
}
