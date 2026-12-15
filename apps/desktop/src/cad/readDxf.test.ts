import { afterEach, expect, it, vi } from "vitest";
import { readDxf } from "./readDxf";
import { parseDxfText } from "./tomoCad";

class Reader {
  static last: Reader;
  constructor() { Reader.last = this; }
  onmessage?: (event: { data: unknown }) => void;
  terminate = vi.fn();
  postMessage = vi.fn((buffer: ArrayBuffer, transfer: Transferable[]) => {
    const bytes = structuredClone(buffer, { transfer });
    const doc = parseDxfText(new TextDecoder().decode(bytes));
    queueMicrotask(() => this.onmessage?.({data: {ok:true, doc:structuredClone(doc)}}));
  });
}
afterEach(() => { vi.unstubAllGlobals(); vi.useRealTimers(); });

it("transfers DXF and restores the null-prototype block table after structured cloning", async () => {
  vi.stubGlobal("Worker", Reader);
  const text = "0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n楼层\n10\n1\n20\n2\n11\n3\n21\n4\n0\nENDSEC\n0\nEOF";
  const buffer = new TextEncoder().encode(text).buffer;
  const doc = await readDxf(buffer, new AbortController().signal);
  expect(buffer.byteLength).toBe(0);
  expect(doc).toStrictEqual(parseDxfText(text));
  expect(Object.getPrototypeOf(doc.blocks)).toBeNull();
  expect(Reader.last.terminate).toHaveBeenCalledOnce();
});

it("terminates superseded and timed out reads without resolving stale data", async () => {
  vi.useFakeTimers();
  vi.stubGlobal("Worker", class extends Reader { postMessage = vi.fn(() => {}); });
  const controller = new AbortController();
  const stale = readDxf(new ArrayBuffer(0), controller.signal);
  controller.abort();
  await expect(stale).rejects.toMatchObject({name: "AbortError"});
  expect(Reader.last.terminate).toHaveBeenCalledOnce();
  const slow = readDxf(new ArrayBuffer(0), new AbortController().signal);
  vi.advanceTimersByTime(30000);
  await expect(slow).rejects.toThrow(/timed out/);
  expect(Reader.last.terminate).toHaveBeenCalledOnce();
  expect(vi.getTimerCount()).toBe(0);
});

it("surfaces the encoding refusal and terminates the worker", async () => {
  vi.stubGlobal("Worker", class extends Reader {
    postMessage = vi.fn(() => queueMicrotask(() =>
      this.onmessage?.({data:{ok:false,error:"DXF_ENCODING_UNSUPPORTED"}})));
  });
  await expect(readDxf(new ArrayBuffer(1),new AbortController().signal)).rejects.toThrow("DXF_ENCODING_UNSUPPORTED");
  expect(Reader.last.terminate).toHaveBeenCalledOnce();
});
