// Probe only: one worker, one document epoch, serialized FIFO messages.
import init, { KernelSession } from "./kernel.js";
await init();
let session;
self.onmessage = ({ data: q }) => {
  const send = (fields, transfer = []) => postMessage({ protocolVersion: 1, unit: "m", id: q.id, ok: !fields.error, ...fields }, transfer);
  try {
    if (q.protocolVersion !== 1) throw "unsupportedVersion";
    if (q.unit !== "m") throw "unsupportedUnit";
    if (q.op === "open" && !session) {
      session = new KernelSession(q.snapshot);
      return send({ handles: JSON.parse(session.handles()) });
    }
    if (!session) throw "notOpen";
    switch (q.op) {
      case "preview": {
        if (!Number.isFinite(q.distance)) throw "invalidDistance";
        const p = session.preview(q.handle, q.faceId, q.distance);
        try {
          const mesh = { positions: p.positions(), indices: p.indices(), normals: p.normals(), edges: p.edges() };
          const buffers = Object.values(mesh).map(view => view.buffer);
          send({ ...JSON.parse(p.metadata()), mesh }, buffers);
          send({ detached: buffers.map(b => b.byteLength) });
        } finally { p.free(); }
        return;
      }
      case "commit": {
        const [handle, body] = JSON.parse(session.commit(q.lease));
        return send({ handle, body });
      }
      case "cancel": session.cancel(q.lease); return send({ cancelled: true });
      case "snapshot": return send({ snapshot: session.snapshot() });
      default: throw "invalidRequest";
    }
  } catch (e) { send({ error: typeof e === "string" ? e : "transportFailure" }); }
};
postMessage("ready");
