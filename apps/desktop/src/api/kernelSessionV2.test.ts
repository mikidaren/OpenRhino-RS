import { describe, expect, it, vi } from "vitest";
import { createKernelSessionV2Client } from "./kernelSessionV2";

const raw = (documentId: string, op: string, expectedRevision?: number) =>
  JSON.stringify({ protocolVersion: 2, documentId, op, expectedRevision });
const reply = (documentId: string, op: string, revision: number) =>
  JSON.stringify({ protocolVersion: 2, ok: true, documentId, result: { op }, revision });

function web() {
  const worker = {
    onmessage: null as ((event: { data: unknown }) => void) | null,
    onerror: null as ((event: Event) => void) | null,
    onmessageerror: null as ((event: MessageEvent) => void) | null,
    postMessage: vi.fn(), terminate: vi.fn(),
  };
  const invokeNative = vi.fn();
  const client = createKernelSessionV2Client({ native: false, invokeNative, makeWorker: () => worker as unknown as Worker });
  const respond = (id: number, output: string) => worker.onmessage?.({ data: { id, output } });
  return { worker, client, respond, invokeNative };
}

describe("v2 client", () => {
  it("uses the registered desktop endpoint and returns the original bytes", async () => {
    const input = raw("one", "open"), output = reply("one", "open", 0) + "  ";
    const invokeNative = vi.fn().mockResolvedValue(output), makeWorker = vi.fn();
    const client = createKernelSessionV2Client({ native: true, invokeNative, makeWorker });
    expect(await client.send(input)).toEqual({ kind: "reply", output });
    expect(invokeNative).toHaveBeenCalledWith("kernel_session_command_v2", { request: input });
    expect(makeWorker).not.toHaveBeenCalled();
  });
  it("correlates out-of-order worker messages and refuses a stale local revision before dispatch", async () => {
    const { worker, client, respond, invokeNative } = web();
    const a = client.send(raw("one", "open")), b = client.send(raw("two", "open"));
    respond(2, reply("two", "open", 0));
    respond(99, reply("one", "open", 0));
    respond(1, reply("one", "open", 0));
    expect((await a).kind).toBe("reply"); expect((await b).kind).toBe("reply");
    expect(await client.send(raw("one", "read", 1))).toMatchObject({ kind: "transportError", code: "staleRevision" });
    expect(worker.postMessage).toHaveBeenCalledTimes(2);
    expect(invokeNative).not.toHaveBeenCalled();
  });
  it("quarantines a cancelled in-flight document and ignores its late reply without blocking siblings", async () => {
    const { worker, client, respond } = web();
    const abort = new AbortController();
    const a = client.send(raw("one", "open"), abort.signal);
    const b = client.send(raw("two", "open"));
    abort.abort();
    respond(1, reply("one", "open", 0));
    respond(2, reply("two", "open", 0));
    expect(await a).toMatchObject({ kind: "transportError", code: "cancelled", uncertain: true });
    expect((await b).kind).toBe("reply");
    expect(await client.send(raw("one", "open"))).toMatchObject({ code: "documentQuarantined" });
    expect(worker.postMessage).toHaveBeenCalledTimes(2);
  });
  it("does not dispatch an already-cancelled command or fall back after a native failure", async () => {
    const abort = new AbortController();
    abort.abort();
    const invokeNative = vi.fn().mockRejectedValue(new Error("offline")), makeWorker = vi.fn();
    const client = createKernelSessionV2Client({ native: true, invokeNative, makeWorker });
    expect(await client.send(raw("one", "open"), abort.signal)).toMatchObject({ code: "cancelled", uncertain: false });
    expect(invokeNative).not.toHaveBeenCalled();
    expect(await client.send(raw("one", "open"))).toMatchObject({ code: "kernelUnavailable", uncertain: true });
    expect(makeWorker).not.toHaveBeenCalled();
  });
  it("reports malformed correlated replies as unknown state rather than accepting another document", async () => {
    const { client, respond } = web();
    const pending = client.send(raw("one", "open"));
    respond(1, reply("two", "open", 0));
    expect(await pending).toMatchObject({ code: "invalidReply", uncertain: true });
  });
  it("advances only to the acknowledged Rust revision and quarantines on deadline", async () => {
    vi.useFakeTimers();
    try {
      const { client, respond } = web();
      const opened = client.send(raw("one", "open"));
      respond(1, reply("one", "open", 0));
      await opened;
      const edited = client.send(raw("one", "execute", 0));
      expect(await client.send(raw("one", "read", 0))).toMatchObject({ code: "busy" });
      const changed = JSON.stringify({ protocolVersion: 2, ok: true, documentId: "one", revision: 1,
        result: { op: "execute", reply: { base_revision: 0, revision: 1 } } });
      respond(2, changed);
      expect(await edited).toEqual({ kind: "reply", output: changed });
      expect(await client.send(raw("one", "read", 0))).toMatchObject({ code: "staleRevision" });
      const read = client.send(raw("one", "read", 1));
      await vi.advanceTimersByTimeAsync(30_000);
      expect(await read).toMatchObject({ code: "timedOut", uncertain: true });
      respond(3, reply("one", "read", 1));
      expect(await client.send(raw("one", "read", 1))).toMatchObject({ code: "documentQuarantined" });
    } finally { vi.useRealTimers(); }
  });
});
