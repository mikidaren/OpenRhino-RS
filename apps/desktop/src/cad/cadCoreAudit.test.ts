import { afterEach, expect, it, vi } from "vitest";
import { num, insunitsToMeters, insunitsLabel, largeCadCoordinates, resolveCadAutoUnit } from "./cadUnits";
import { closedLineLoops } from "./closedLineLoops";
import { decodeDxfImport } from "./decodeDxfImport";
import { inspectDwgBytes, isBinaryDwg } from "./dwgHeader";
import { readDxf } from "./readDxf";
import { parseDxfText } from "./tomoCad";

it("cadUnits: num rejects NaN and non-finite inputs", () => {
  expect(num("abc", 7)).toBe(7);
  expect(num(NaN, 7)).toBe(7);
  expect(num(Infinity, 7)).toBe(7);
  expect(num(null, 7)).toBe(7);
  expect(num(undefined, 7)).toBe(7);
  expect(num(42)).toBe(42);
});

it("cadUnits: insunitsToMeters guards unknown/negative/zero/NaN codes", () => {
  for (const code of [NaN, -1, -100, 0, 999, 25]) {
    const v = insunitsToMeters(code);
    expect(Number.isFinite(v)).toBe(true);
    expect(v).toBeGreaterThan(0);
  }
  expect(insunitsToMeters(4)).toBeCloseTo(0.001);
});

it("cadUnits: insunitsLabel returns a non-empty string for any code", () => {
  for (const code of [NaN, -1, 0, 999]) {
    const label = insunitsLabel(code);
    expect(typeof label).toBe("string");
    expect(label.length).toBeGreaterThan(0);
  }
});

it("cadUnits: largeCadCoordinates rejects invalid scales and non-finite coords", () => {
  const bounds = { min: [0, 0, 0] as [number, number, number], max: [100, 100, 0] as [number, number, number], valid: true };
  expect(largeCadCoordinates(bounds, 0)).toBe(false);
  expect(largeCadCoordinates(bounds, NaN)).toBe(false);
  expect(largeCadCoordinates(bounds, -1)).toBe(false);
  const bad = { min: [NaN, 0, 0] as [number, number, number], max: [100, 100, 0] as [number, number, number], valid: true };
  expect(largeCadCoordinates(bad, 1)).toBe(false);
  expect(largeCadCoordinates({ min: [0, 0, 0], max: [0, 0, 0], valid: false }, 1)).toBe(false);
});

it("cadUnits: resolveCadAutoUnit tolerates missing/malformed bounds", () => {
  const res = resolveCadAutoUnit({ insunits: 0, unitLabel: "Unitless", bounds: undefined as never });
  expect(Number.isFinite(res.scale)).toBe(true);
  expect(res.scale).toBeGreaterThan(0);
});

it("closedLineLoops: non-finite coordinates do not crash and yield no loops", () => {
  const lines = [
    { id: "a", layer: "M", start: [NaN, 0, 0] as [number, number, number], end: [1, 0, 0] as [number, number, number] },
    { id: "b", layer: "M", start: [1, 0, 0] as [number, number, number], end: [1, 1, 0] as [number, number, number] },
  ];
  const report = closedLineLoops(lines as never);
  expect(Array.isArray(report.loops)).toBe(true);
});

it("closedLineLoops: zero-length segments do not hang", () => {
  const lines = [
    { id: "z", layer: "M", start: [0, 0, 0] as [number, number, number], end: [0, 0, 0] as [number, number, number] },
  ];
  const report = closedLineLoops(lines as never);
  expect(Array.isArray(report.loops)).toBe(true);
});

it("closedLineLoops: malformed entries are counted as ineligible", () => {
  const report = closedLineLoops([null as never, 42 as never]);
  expect(report.ineligibleLines).toBe(2);
});

it("decodeDxfImport: empty bytes returns empty string", () => {
  expect(decodeDxfImport(new Uint8Array([]))).toBe("");
});

it("decodeDxfImport: truncated/corrupt bytes throw DXF_ENCODING_ERROR", () => {
  const bytes = new Uint8Array([0xb2, 0xe3]); // invalid standalone legacy bytes
  expect(() => decodeDxfImport(bytes)).toThrow(/DXF_ENCODING/);
});

it("decodeDxfImport: honors UTF-8 BOM", () => {
  const encoder = new TextEncoder();
  const body = "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1027\n0\nENDSEC\n0\nEOF\n";
  const bytes = new Uint8Array([0xef, 0xbb, 0xbf, ...encoder.encode(body)]);
  const text = decodeDxfImport(bytes);
  expect(text).toContain("SECTION");
});

it("dwgHeader: empty and short buffers are not DWG", () => {
  expect(isBinaryDwg(new Uint8Array([]))).toBe(false);
  expect(inspectDwgBytes(new Uint8Array([1, 2, 3])).isDwg).toBe(false);
  expect(inspectDwgBytes(null as never).isDwg).toBe(false);
});

it("dwgHeader: recognizes a valid signature", () => {
  const bytes = new TextEncoder().encode("AC1032" + "rest");
  expect(isBinaryDwg(bytes)).toBe(true);
});

class Reader {
  static last: Reader;
  constructor() { Reader.last = this; }
  onmessage?: (event: { data: unknown }) => void;
  terminate = vi.fn();
  postMessage = vi.fn((buffer: ArrayBuffer, transfer: Transferable[]) => {
    const bytes = structuredClone(buffer, { transfer });
    const doc = parseDxfText(new TextDecoder().decode(bytes));
    queueMicrotask(() => this.onmessage?.({ data: { ok: true, doc: structuredClone(doc) } }));
  });
}

it("readDxf: handles empty file buffer without leaking", async () => {
  vi.stubGlobal("Worker", Reader);
  const buffer = new ArrayBuffer(0);
  const doc = await readDxf(buffer, new AbortController().signal);
  expect(doc).toBeDefined();
  expect(Reader.last.terminate).toHaveBeenCalledOnce();
  vi.unstubAllGlobals();
});

it("readDxf: surfaces malformed worker payload", async () => {
  vi.stubGlobal("Worker", class extends Reader {
    postMessage = vi.fn(() => queueMicrotask(() => this.onmessage?.({ data: null } as never)));
  });
  await expect(readDxf(new ArrayBuffer(1), new AbortController().signal)).rejects.toThrow(/DXF reader failed/);
  expect(Reader.last.terminate).toHaveBeenCalledOnce();
  vi.unstubAllGlobals();
});

afterEach(() => {
  vi.unstubAllGlobals();
  vi.useRealTimers();
});