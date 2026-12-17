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
    tauri.invoke.mockImplementation(() => new Promise<string>(resolve => { respond = resolve; }));
    const client = bind("native");
    const requesting = client.request({ op: "apply", expectedRevision: 0,
      command: { op: "createBox", shellId: "box", dims: [6, 0.2, 4] } });
    const rejecting = expect(requesting).rejects.toThrow("documentDisposed");
    const queued = client.request({ op: "read" });
    const queuedRejecting = expect(queued).rejects.toThrow("documentDisposed");
    await Promise.resolve();
    const [command, args] = tauri.invoke.mock.calls[0];
    expect(command).toBe("kernel_session_command");
    expect(JSON.parse(args.request)).toEqual({ protocolVersion: 1, documentId: "native", op: "apply",
      expectedRevision: 0, command: { op: "createBox", shellId: "box", dims: [6, 0.2, 4] } });
    client.dispose();
    respond(JSON.stringify(ok("native", 1)));
    await Promise.all([rejecting, queuedRejecting]);
    expect(tauri.invoke).toHaveBeenCalledOnce();
    expect(TestWorker.workers).toHaveLength(0);
  });

  it("treats a revision-mismatched mutation success as a transport fault", async () => {
    vi.stubGlobal("window", { __TAURI_INTERNALS__: {} });
    tauri.invoke.mockResolvedValueOnce(JSON.stringify(ok("doc", 7)));
    const client = bind("doc");
    await expect(client.request({ op: "redo", expectedRevision: 1 })).rejects.toThrow("invalidKernelReply");
    await expect(client.request({ op: "read" })).rejects.toThrow("invalidKernelReply");
    expect(tauri.invoke).toHaveBeenCalledOnce();
  });
});
