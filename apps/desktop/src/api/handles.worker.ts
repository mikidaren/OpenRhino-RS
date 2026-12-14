import init, { KernelSession } from "tomo-handles-wasm";
import type { HandleDisplay } from "./canonicalHandles";

const ready = init();
let session: KernelSession | undefined;
let candidate: (HandleDisplay & { handle: string; lease: string }) | undefined;

// Only at hydrate: reject positional structs or ignored nested fields
// normalized away by typed deserialization. Numeric spelling is immaterial.
function same(a: any, b: any): boolean {
  if (a === b) return true;
  return !!a && !!b && typeof a === "object" && typeof b === "object" &&
    Array.isArray(a) === Array.isArray(b) && Object.keys(a).length === Object.keys(b).length &&
    Object.keys(a).every(k => Object.prototype.hasOwnProperty.call(b,k) && same(a[k], b[k]));
}

self.onmessage = async ({ data: q }) => {
  function send(fields: object, mesh?: HandleDisplay["mesh"]) {
    const transfer = mesh ? Object.values(mesh).map(v => v.buffer as ArrayBuffer) : [];
    self.postMessage({ protocolVersion:1, unit:"m", id:q.id, op:q.op, ...fields }, { transfer });
  }
  try {
    await ready;
    if (q.protocolVersion !== 1 || q.unit !== "m") throw "invalidRequest";
    if (q.op === "open" && !session) {
      session = new KernelSession(q.snapshot);
      if (!same(JSON.parse(q.snapshot), JSON.parse(session.snapshot()))) throw "invalidBody";
      return send({ handles: JSON.parse(session.handles()) });
    }
    if (!session) throw "notOpen";
    if (q.op === "preview") {
      if (typeof q.faceId !== "string" || !Number.isFinite(q.distance)) throw "invalidRequest";
      const p = session.preview(q.handle, q.faceId, q.distance);
      try {
        const mesh = { positions:p.positions(), normals:p.normals(), edges:p.edges(), indices:p.indices() };
        const display = { ...JSON.parse(p.metadata()), mesh };
        // Retain privately: a detached or mutated preview cannot alter the final display.
        candidate = structuredClone(display);
        return send(display, mesh);
      } finally { p.free(); }
    }
    if (!candidate || q.lease !== candidate.lease || q.handle !== candidate.handle) throw "staleLease";
    const display = candidate;
    candidate = undefined;
    if (q.op === "cancel") {
      session.cancel(q.lease);
      return send({ cancelled:true });
    }
    if (q.op === "commit") {
      const [next, body] = JSON.parse(session.commit(q.lease));
      return send({ ...display, next, body }, display.mesh);
    }
    throw "invalidRequest";
  } catch (error) {
    send({ error: typeof error === "string" ? error : "kernelUnavailable" });
  }
};
