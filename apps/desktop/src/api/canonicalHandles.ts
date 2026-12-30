import type { CanonicalBody, CanonicalPlane } from "./canonicalKernel";
import { checkExactBudget, MAX_EXACT_BODIES } from "../app/rhino/canonicalArchive";
import { graphId, readBytes } from "../app/rhino/canonicalArchive";

export type HandleDocument = {
  documentId: string; revision: number; schemaVersion: 5; canonicalBodies: readonly CanonicalBody[];
};
export type HandleDisplay = {
  volume: number; placement: CanonicalPlane; triangleFaceIds: string[];
  mesh: { positions: Float32Array; normals: Float32Array; edges: Float32Array; indices: Uint32Array };
};
export type HandleHost = {
  /** Immutable, identity-stable until publish, Undo, Redo or document replacement. */
  current(): HandleDocument;
  /** Synchronously publish only this shell if base is still current. */
  compareAndSwap(base: HandleDocument, shellId: string, patch: HandleDisplay & { body: CanonicalBody }): boolean;
};

export function handlesEnabled() { return __CANONICAL_HANDLES__; }
type Ticket = { shellId:string; ticket:string };
type Reply = HandleDisplay & {
  handle:string; lease:string; next:string; body:CanonicalBody;
  handles: { shellId:string; handle:string }[]; cancelled:boolean;
};
function display(r: Reply): HandleDisplay {
  if (!r || typeof r !== "object") throw Error("invalidKernelReply");
  const { mesh, volume, placement, triangleFaceIds } = r;
  if (!(mesh && mesh.positions instanceof Float32Array) || !(mesh.indices instanceof Uint32Array) ||
      !(mesh.normals instanceof Float32Array) || !(mesh.edges instanceof Float32Array) ||
      !mesh.positions.length || mesh.positions.length % 3 || mesh.normals.length !== mesh.positions.length ||
      !mesh.indices.length || !Array.isArray(triangleFaceIds) || mesh.indices.length !== 3 * triangleFaceIds.length ||
      !triangleFaceIds.every(id => typeof id === "string") ||
      !placement || typeof placement !== "object" || !Number.isFinite(volume) || volume <= 0)
    throw Error("invalidKernelReply");
  return { mesh, volume, placement, triangleFaceIds };
}

/** One Web session per tab/document. No implicit replay of edits after recovery. */
export class CanonicalHandles {
  private port?: Worker;
  private base?: HandleDocument;
  private handles = new Map<string,string>();
  private revision = -1;
  private documentId = "";
  private budget = 0;
  private active?: Ticket;
  private sequence = 0;
  private abort?: () => void;
  private busy = false;
  constructor(private host: HandleHost) {}

  close() {
    this.port?.terminate();
    this.port = undefined;
    this.abort?.();
    this.abort = undefined;
    this.handles.clear();
    this.active = this.base = undefined;
  }

  private current() {
    const doc = this.host.current();
    return !!doc && doc === this.base && doc.revision === this.revision && doc.documentId === this.documentId;
  }

  private async exclusive<T>(operation: () => Promise<T>): Promise<T> {
    if (!handlesEnabled()) throw Error("handlesDisabled");
    if (this.busy) throw Error("sessionBusy");
    this.busy = true;
    try { return await operation(); }
    catch (error) { this.close(); throw error; }
    finally { this.busy = false; }
  }

  private async call(op: string, args: object) {
    const port = this.port!;
    const id = ++this.sequence;
    const reply = await new Promise<Reply>((resolve, reject) => {
      const timer = setTimeout(() => reject(Error("kernelTimeout")), 30000);
      this.abort = () => { clearTimeout(timer); reject(Error("kernelUnavailable")); };
      port.onmessage = ({data}) => {
        clearTimeout(timer);
        if (port !== this.port) return;
        if (data?.protocolVersion !== 1 || data.unit !== "m" || data.id !== id || data.op !== op)
          return reject(Error("invalidKernelReply"));
        if (data.error) return reject(Error(data.error));
        resolve(data);
      };
      port.postMessage({ protocolVersion:1, unit:"m", id, op, ...args });
    });
    this.abort = undefined;
    if (port !== this.port || !this.current()) throw Error("staleDocument");
    return reply;
  }

  private async ensure() {
    const base = this.host.current();
    if (!base || typeof base !== "object") throw Error("invalidDocument");
    if (this.port && this.current()) return;
    this.close();
    const graphs = base.canonicalBodies;
    if (base.schemaVersion !== 5 || !base.documentId || !Number.isSafeInteger(base.revision) ||
        !Array.isArray(graphs) || !graphs.length || graphs.length > MAX_EXACT_BODIES) throw Error("invalidDocument");
    this.budget = graphs.reduce((sum, b) => sum + readBytes(b), 0);
    checkExactBudget(this.budget);
    this.documentId = base.documentId;
    this.revision = base.revision;
    this.base = base;
    const port = this.port = new Worker(new URL("./handles.worker.ts", import.meta.url), { type:"module" });
    port.onerror = port.onmessageerror = () => { if (this.port === port) this.close(); };
    const opened = await this.call("open", { snapshot: JSON.stringify(graphs) });
    const handles = (opened as any)?.handles;
    if (!Array.isArray(handles) || handles.length !== graphs.length) throw Error("invalidKernelReply");
    for (let i = 0; i < handles.length; i++) {
      const item = handles[i];
      if (!item || typeof item.shellId !== "string" || typeof item.handle !== "string" || !item.handle) throw Error("invalidKernelReply");
      if (item.shellId !== graphId(graphs[i]) || this.handles.has(item.shellId)) throw Error("invalidKernelReply");
      this.handles.set(item.shellId, item.handle);
    }
  }

  hydrate() { return this.exclusive(() => this.ensure()); }

  preview(shellId:string, faceId:string, distance:number) {
    return this.exclusive(async () => {
      await this.ensure();
      const handle = this.handles.get(shellId);
      if (!handle || !this.current()) throw Error("staleDocument");
      if (typeof faceId !== "string" || !faceId || !Number.isFinite(distance)) throw Error("invalidRequest");
      const r = await this.call("preview", { handle, faceId, distance });
      if (!r || typeof r !== "object" || !r.lease || r.handle !== handle) throw Error("invalidKernelReply");
      const shown = display(r as Reply);
      this.active = { shellId, ticket: r.lease };
      return { ...shown, ticket: r.lease };
    });
  }

  private finish(ticket:string, op:"cancel"|"commit") {
    return this.exclusive(async () => {
      const base = this.base;
      if (!this.active || this.active.ticket !== ticket || !base || !this.current())
        throw Error("staleTicket");
      const { shellId } = this.active;
      this.active = undefined;
      const handle = this.handles.get(shellId);
      if (!handle) throw Error("staleDocument");
      const r = await this.call(op, { handle, lease: ticket });
      if (!r || typeof r !== "object") throw Error("invalidKernelReply");
      if (op === "cancel") {
        if (!r.cancelled) throw Error("invalidKernelReply");
        return;
      }
      if (!r.next || r.handle !== handle || r.lease !== ticket) throw Error("invalidKernelReply");
      let bodyId: string;
      try { bodyId = graphId(r.body); } catch { throw Error("invalidKernelReply"); }
      if (bodyId !== shellId) throw Error("invalidKernelReply");
      const old = base.canonicalBodies.find(b => {
        try { return graphId(b) === shellId; } catch { return false; }
      });
      if (!old) throw Error("invalidKernelReply");
      this.budget += readBytes(r.body) - readBytes(old);
      checkExactBudget(this.budget);
      const patch = { ...display(r as Reply), body: r.body };
      if (!this.current() || this.host.compareAndSwap(base, shellId, patch) !== true)
        throw Error("staleDocument");
      const next = this.host.current();
      // Retain only if the host actually adopted this exact one-body replacement.
      if (!next || next.documentId !== base.documentId || next.revision !== base.revision + 1 ||
          next.canonicalBodies.length !== base.canonicalBodies.length ||
          !base.canonicalBodies.every((b, i) => next.canonicalBodies[i] === (graphId(b) === shellId ? r.body : b)))
        return this.close();
      this.revision = next.revision;
      this.base = next;
      this.handles.set(shellId, r.next);
    });
  }

  cancel(ticket:string) { return this.finish(ticket,"cancel"); }
  commit(ticket:string) { return this.finish(ticket,"commit"); }
}