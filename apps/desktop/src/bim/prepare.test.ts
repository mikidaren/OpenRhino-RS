import { it, expect, vi } from "vitest";
import { createKernelSessionV2Client } from "../api/kernelSessionV2";

it("allows a slow large IFC preparation without extending other exports or quarantining a read-only timeout", async () => {
  vi.useFakeTimers();
  const documentId = "bim";
  const request = (op: string, extra = {}) =>
    JSON.stringify({ protocolVersion: 2, documentId, op, ...extra });
  const client = createKernelSessionV2Client({
    native: true,
    invokeNative: vi
      .fn()
      .mockResolvedValueOnce(
        JSON.stringify({
          protocolVersion: 2,
          ok: true,
          documentId,
          revision: 0,
          result: { op: "open" },
        }),
      )
      .mockImplementation(() => new Promise(() => {})),
  });
  try {
    await client.send(request("open"));
    const prepare = (sourceFormat: string) =>
      client.send(
        request("export_exact", {
          expectedRevision: 0,
          export: {
            format: "prepare_import",
            sourceFormat,
            bytesBase64: "A".repeat(1024 * 1024),
          },
        }),
      );
    const done = vi.fn();
    const loading = prepare("ifc").then(done);
    const other = prepare("step");
    await vi.advanceTimersByTimeAsync(30_000);
    expect(await other).toMatchObject({ code: "timedOut", uncertain: false });
    expect(done).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(150_000);
    await loading;
    expect(done).toHaveBeenCalledWith({
      kind: "transportError",
      code: "timedOut",
      uncertain: false,
    });
  } finally {
    client.dispose();
    vi.useRealTimers();
  }
});
