import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { KernelSessionTransport } from "./kernelSession";
let createKernelSessionTransport: typeof import("./kernelSession").createKernelSessionTransport;

const tauri = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => tauri);

class TestWorker {
  static workers: TestWorker[] = [];
  readonly sent: { id: number; input: string }[] = [];
  readonly terminate = vi.fn();
  onmessage?: (ev: { data: unknown }) => void;
  onerror?: () => void;
  onmessageerror?: () => void;
  constructor() { TestWorker.workers.push(this); }
  postMessage(request: { id: number; input: string }) { this.sent.push(request); }
  output(index: number, data: object) {
    this.onmessage?.({ data: { id: this.sent[index].id, output: JSON.stringify(data) } });
  }
}
const ok = (documentId: string, revision = 0) =>
  ({ protocolVersion: 1, documentId, ok: true, revision, bodies: [] });
let clients: KernelSessionTransport[];
function bind(id: string) {
  const client = createKernelSessionTransport(id);
  clients.push(client);
  return client;
}

beforeEach(async () => {
  vi.resetModules();
  ({ createKernelSessionTransport } = await import("./kernelSession"));
  clients = [];
  TestWorker.workers = [];
  vi.stubGlobal("Worker", TestWorker);
  tauri.invoke.mockReset();
});
afterEach(() => {
  clients.forEach(client => client.dispose());
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

describe("KernelSession transports", () => {
  it("serializes commands for a document through the default Web service and keeps kernel refusals explicit", async () => {
    const client = bind("doc");
    expect(() => bind("doc")).toThrow("documentAlreadyBound");
    const opened = client.request({ op: "open" });
    const bad = client.request({ op: "undo", expectedRevision: 0 });
    const read = client.request({ op: "read" });
    await Promise.resolve();
    expect(TestWorker.workers).toHaveLength(1);
    const port = TestWorker.workers[0];
    expect(port.sent).toHaveLength(1);
    expect(JSON.parse(port.sent[0].input)).toEqual({ op: "open", documentId: "doc", protocolVersion: 1 });
    port.output(0, ok("doc"));
    await expect(opened).resolves.toEqual(ok("doc"));
    expect(port.sent).toHaveLength(2);
    const refusal = { protocolVersion: 1, documentId: "doc", ok: false,
      error: { code: "nothingToUndo", message: "No previous edit." } };
    port.output(1, refusal);
    await expect(bad).resolves.toEqual(refusal);
    await Promise.resolve();
    expect(port.sent[2].id).toBeGreaterThan(port.sent[1].id);
    port.output(2, ok("doc"));
    await expect(read).resolves.toEqual(ok("doc"));
    expect(port.terminate).not.toHaveBeenCalled();
    expect(tauri.invoke).not.toHaveBeenCalled();
  });

  it("retires a wrong-document reply and cannot issue queued edits in a new worker", async () => {
    const client = bind("doc");
    const opening = client.request({ op: "open" });
    const queued = client.request({ op: "read" });
    const failed = Promise.allSettled([opening, queued]);
    await Promise.resolve();
    const port = TestWorker.workers[0];
    port.output(0, ok("different-doc"));
    expect(await failed).toEqual([
      { status: "rejected", reason: Error("invalidKernelReply") },
      { status: "rejected", reason: Error("invalidKernelReply") },
    ]);
    expect(port.sent).toHaveLength(1);
    expect(TestWorker.workers).toHaveLength(1);
    expect(port.terminate).not.toHaveBeenCalled();
  });

  it("rejects unmatched Worker ids even when the kernel receipt scope matches", async () => {
    const pending = bind("doc").request({ op: "open" });
    const rejected = expect(pending).rejects.toThrow("invalidKernelReply");
    await Promise.resolve();
    const port = TestWorker.workers[0];
    port.onmessage?.({ data: { id: port.sent[0].id + 1, output: JSON.stringify(ok("doc")) } });
    await rejected;
    expect(port.terminate).toHaveBeenCalledOnce();
  });

  it("reports initialization failure without retry, IPC, or a mesh fallback", async () => {
    const client = bind("doc");
    const pending = client.request({ op: "open" });
    const rejected = expect(pending).rejects.toThrow("kernelUnavailable");
    await Promise.resolve();
    const port = TestWorker.workers[0];
    port.onmessage?.({ data: { id: port.sent[0].id, transportError: "kernelUnavailable" } });
    await rejected;
    await expect(client.request({ op: "read" })).rejects.toThrow("kernelUnavailable");
    expect(TestWorker.workers).toHaveLength(1);
    expect(tauri.invoke).not.toHaveBeenCalled();
  });


  it("keeps the same Rust Worker service across a revision-checked close and reopen", async () => {
    const a = bind("a");
    const b = bind("b");
    const aOpen = a.request({ op: "open" });
    const bOpen = b.request({ op: "open" });
    await Promise.resolve();
    expect(TestWorker.workers).toHaveLength(1);
    const port = TestWorker.workers[0];
    port.output(0, ok("a"));
    port.output(1, ok("b"));
    await Promise.all([aOpen, bOpen]);

    const closed = a.request({ op: "close", expectedRevision: 0 });
    await Promise.resolve();
    port.output(2, ok("a"));
    await expect(closed).resolves.toEqual(ok("a"));
    await expect(a.request({ op: "read" })).rejects.toThrow("documentDisposed");

    const rebind = bind("a").request({ op: "open" });
    const bRead = b.request({ op: "read" });
    await Promise.resolve();
    // Native Rust remembers the last closed revision and won't reuse it.
    port.output(3, ok("a", 1));
    port.output(4, ok("b"));
    await expect(rebind).resolves.toEqual(ok("a", 1));
    await expect(bRead).resolves.toEqual(ok("b"));
    expect(TestWorker.workers).toHaveLength(1);
    expect(port.terminate).not.toHaveBeenCalled();
  });

  it("uses the native IPC contract and drops late replies when the client is disposed", async () => {
    vi.stubGlobal("window", { __TAURI_INTERNALS__: {} });
    let respond!: (raw: string) => void;
    tauri.invoke.mockResolvedValueOnce(JSON.stringify(ok("native")));
    tauri.invoke.mockImplementation(() => new Promise<string>(resolve => { respond = resolve; }));
    const client = bind("native");
    await client.request({ op: "open" });
    const requesting = client.request({ op: "apply", expectedRevision: 0,
      command: { op: "createBox", shellId: "box", dims: [6, 0.2, 4] } });
    const rejecting = expect(requesting).rejects.toThrow("documentDisposed");
    const queued = client.request({ op: "read" });
    const queuedRejecting = expect(queued).rejects.toThrow("documentDisposed");
    await Promise.resolve();
    const [command, args] = tauri.invoke.mock.calls[1];
    expect(command).toBe("kernel_session_command");
    expect(JSON.parse(args.request)).toEqual({ protocolVersion: 1, documentId: "native", op: "apply",
      expectedRevision: 0, command: { op: "createBox", shellId: "box", dims: [6, 0.2, 4] } });
    client.dispose();
    respond(JSON.stringify(ok("native", 1)));
    await Promise.all([rejecting, queuedRejecting]);
    expect(tauri.invoke).toHaveBeenCalledTimes(2);
    expect(TestWorker.workers).toHaveLength(0);
  });

  it("treats a revision-mismatched mutation success as a transport fault", async () => {
    vi.stubGlobal("window", { __TAURI_INTERNALS__: {} });
    tauri.invoke.mockResolvedValueOnce(JSON.stringify(ok("doc"))).mockResolvedValueOnce(JSON.stringify(ok("doc", 7)));
    const client = bind("doc");
    await client.request({ op: "open" });
    await expect(client.request({ op: "redo", expectedRevision: 1 })).rejects.toThrow("invalidKernelReply");
    await expect(client.request({ op: "read" })).rejects.toThrow("invalidKernelReply");
    expect(tauri.invoke).toHaveBeenCalledTimes(2);
  });

  it("revokes old publications, drains only the sent mutation, then closes the revision before rebinding", async () => {
    const client = bind("reset-doc");
    const opening = client.request({ op: "open" });
    await Promise.resolve();
    const port = TestWorker.workers[0];
    port.output(0, ok("reset-doc"));
    await opening;

    const sent = client.request({ op: "apply", expectedRevision: 0,
      command: { op: "createBox", shellId: "one", dims: [1,1,1] } });
    const queued = client.request({ op: "apply", expectedRevision: 1,
      command: { op: "delete", shellId: "one" } });
    const receipts = Promise.allSettled([sent, queued]);
    await Promise.resolve();
    expect(port.sent).toHaveLength(2);

    const retired = client.retire();
    client.dispose();
    expect(() => bind("reset-doc")).toThrow("documentAlreadyBound");
    expect(await receipts).toEqual([
      { status: "rejected", reason: Error("documentDisposed") },
      { status: "rejected", reason: Error("documentDisposed") },
    ]);
    // The stale caller is gone and no queued edit was dispatched.
    expect(port.sent).toHaveLength(2);
    port.output(1, ok("reset-doc", 1));
    await vi.waitFor(() => expect(port.sent).toHaveLength(3));
    expect(JSON.parse(port.sent[2].input)).toEqual({ protocolVersion:1,
      documentId:"reset-doc", op:"close", expectedRevision:1 });
    expect(() => bind("reset-doc")).toThrow("documentAlreadyBound");
    port.output(2, ok("reset-doc", 1));
    await retired;

    const reOpened = bind("reset-doc").request({ op: "open" });
    await Promise.resolve();
    port.output(3, ok("reset-doc", 2));
    await expect(reOpened).resolves.toEqual(ok("reset-doc", 2));
  });

  it("never closes someone else's document when a retired in-flight open is refused", async () => {
    vi.stubGlobal("window", { __TAURI_INTERNALS__: {} });
    let complete!: (raw: string) => void;
    tauri.invoke.mockImplementation(() => new Promise<string>(resolve => { complete = resolve; }));
    const client = bind("already-owned");
    const started = client.request({ op: "open" });
    const rejected = expect(started).rejects.toThrow("documentDisposed");
    await Promise.resolve();
    const retired = client.retire();
    complete(JSON.stringify({ protocolVersion: 1, documentId: "already-owned", ok: false,
      error: { code: "documentAlreadyOpen", message: "Already open" } }));
    await Promise.all([retired, rejected]);
    expect(tauri.invoke).toHaveBeenCalledOnce();
  });


  it("fails close explicitly and does not let a replacement use the previous carrier's authority", async () => {
    vi.stubGlobal("window", { __TAURI_INTERNALS__: {} });
    tauri.invoke
      .mockResolvedValueOnce(JSON.stringify(ok("uncertain")))
      .mockResolvedValueOnce(JSON.stringify({ protocolVersion: 1, documentId: "uncertain", ok: false,
        error: { code: "staleRevision", message: "Document revision does not match." } }));
    const old = bind("uncertain");
    await old.request({ op: "open" });
    await expect(old.retire()).rejects.toThrow("staleRevision");
    await expect(old.request({ op: "read" })).rejects.toThrow("staleRevision");

    const next = bind("uncertain");
    await expect(next.request({ op: "apply", expectedRevision: 0,
      command: { op: "delete", shellId: "untouched" } })).rejects.toThrow("documentNotOpen");
    expect(tauri.invoke).toHaveBeenCalledTimes(2);
  });


  it("isolates one document timeout, ignores late replies, and retains a live peer unchanged", async () => {
    vi.useFakeTimers();
    const slow = bind("slow");
    const peer = bind("peer");
    const opening = [slow.request({ op: "open" }), peer.request({ op: "open" })];
    await Promise.resolve();
    const port = TestWorker.workers[0];
    port.output(0, ok("slow"));
    port.output(1, ok("peer"));
    await Promise.all(opening);

    const stored = { ...ok("peer", 1), bodies: [{ body: { shell: { id: "peer-box" } },
      display: { volume: 4.8, triangleFaceIds: ["peer-face"] } }] };
    const filling = peer.request({ op: "apply", expectedRevision: 0,
      command: { op: "createBox", shellId: "peer-box", dims: [6, .2, 4] } });
    await Promise.resolve();
    port.output(2, stored);
    await filling;

    const applying = slow.request({ op: "apply", expectedRevision: 0,
      command: { op: "createBox", shellId: "slow-box", dims: [1, 1, 1] } });
    const timedOut = expect(applying).rejects.toThrow("kernelTimeout");
    await Promise.resolve();
    const slowId = port.sent[3].id;
    await vi.advanceTimersByTimeAsync(29_999);

    const read = peer.request({ op: "read" });
    const outcome = Promise.allSettled([read]);
    await Promise.resolve();
    await vi.advanceTimersByTimeAsync(1);
    await timedOut;
    expect(port.terminate).not.toHaveBeenCalled();
    expect(TestWorker.workers).toHaveLength(1);

    port.output(3, ok("slow", 1)); // Real call may have completed but no old receipt can publish.
    port.onmessage?.({ data: { id: slowId, transportError: "kernelUnavailable" } }); // duplicate is stale too
    port.output(4, stored);
    expect(await outcome).toEqual([{ status: "fulfilled", value: stored }]);
    await expect(slow.request({ op: "read" })).rejects.toThrow("kernelTimeout");
    expect(port.sent).toHaveLength(5); // no replay or implicit teardown
  });

  it("requires explicit checkpoint recovery after a genuine Worker failure", async () => {
    const original = bind("lost");
    const opened = original.request({ op: "open" });
    await Promise.resolve();
    const failedWorker = TestWorker.workers[0];
    failedWorker.output(0, ok("lost"));
    await opened;

    const close = bind("closed");
    const openingClose = close.request({ op: "open" });
    await Promise.resolve();
    failedWorker.output(1, ok("closed"));
    await openingClose;
    const closing = close.request({ op: "close", expectedRevision: 0 });
    await Promise.resolve();
    failedWorker.output(2, ok("closed"));
    await closing;

    failedWorker.onerror?.();
    await expect(original.request({ op: "read" })).rejects.toThrow("kernelUnavailable");
    expect(failedWorker.terminate).toHaveBeenCalledOnce();

    const recovery = bind("lost");
    const blank = recovery.request({ op: "open", bodies: [] });
    const denied = expect(blank).rejects.toThrow("kernelCheckpointRequired");
    await Promise.resolve();
    // If the guard is absent, demonstrate that a replacement Worker would
    // receive an empty open and return an empty document.
    if (TestWorker.workers.length === 2) TestWorker.workers[1].output(0, ok("lost"));
    await denied;
    expect(TestWorker.workers).toHaveLength(1);

    const cp = { format: "tomo.kernel.session/1" as const, documentId: "lost",
      revision: 5, bodies: [], undo: [], redo: [] };
    await expect(recovery.request({ op: "open", checkpoint: { ...cp, documentId: "different" } }))
      .rejects.toThrow("kernelCheckpointRequired");
    expect(TestWorker.workers).toHaveLength(1);

    const recovered = recovery.request({ op: "open", checkpoint: cp });
    const other = bind("closed").request({ op: "open" });
    await Promise.resolve();
    const recoveredPort = TestWorker.workers[1];
    expect(JSON.parse(recoveredPort.sent[0].input)).toEqual({
      protocolVersion: 1, documentId: "lost", op: "open", checkpoint: cp,
    });
    recoveredPort.output(0, ok("lost", 5));
    recoveredPort.output(1, ok("closed"));
    await expect(recovered).resolves.toEqual(ok("lost", 5));
    await expect(other).resolves.toEqual(ok("closed"));
    expect(TestWorker.workers).toHaveLength(2);
  });

});
it("requires its own validateRestore sidecar and refuses that sidecar on a final mutation",async()=>{
  vi.stubGlobal("window",{__TAURI_INTERNALS__:{}});
  const client=bind("verify-live");
  const checkpoint={format:"tomo.kernel.session/1" as const,documentId:"verify-live",revision:7,bodies:[],undo:[],redo:[]};
  const validated={...ok("verify-live",2),restoreValidation:{checkpointRevision:7,nextRevision:8}};
  tauri.invoke.mockResolvedValueOnce(JSON.stringify(ok("verify-live",2)))
    .mockResolvedValueOnce(JSON.stringify(validated))
    .mockResolvedValueOnce(JSON.stringify({...ok("verify-live",8),restoreValidation:validated.restoreValidation}));
  await client.request({op:"open"});
  await expect(client.request({op:"validateRestore",expectedRevision:2,checkpoint})).resolves.toEqual(validated);
  await expect(client.request({op:"restore",expectedRevision:2,checkpoint})).rejects.toThrow("invalidKernelReply");
});
it("rejects preflight with a wrong outer current revision before returning a candidate",async()=>{
  vi.stubGlobal("window",{__TAURI_INTERNALS__:{}});
  const client=bind("stale-outer");
  const checkpoint={format:"tomo.kernel.session/1" as const,documentId:"stale-outer",revision:2,bodies:[],undo:[],redo:[]};
  tauri.invoke.mockResolvedValueOnce(JSON.stringify(ok("stale-outer",6)))
    .mockResolvedValueOnce(JSON.stringify({...ok("stale-outer",7),restoreValidation:{checkpointRevision:2,nextRevision:7}}));
  await client.request({op:"open"});
  await expect(client.request({op:"validateRestore",expectedRevision:6,checkpoint})).rejects.toThrow("invalidKernelReply");
});
