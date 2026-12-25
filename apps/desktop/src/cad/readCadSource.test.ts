import { afterEach, expect, it, vi } from "vitest";
import { readCadSource } from "./readCadSource";

const block = new Blob([new Uint8Array(1 << 20)]);
const file = (name: string, header: string, blocks = 0, tail = 0) =>
  new File([header, ...Array<Blob>(blocks).fill(block), new Uint8Array(tail)], name);

const spy = () => {
  const reads: number[] = [];
  const open = Blob.prototype.arrayBuffer;
  vi.spyOn(Blob.prototype, "arrayBuffer").mockImplementation(function (this: Blob) {
    reads.push(this.size);
    return open.call(this);
  });
  return reads;
};

afterEach(() => vi.restoreAllMocks());

it("probes 8 KiB lazily before reading the full DWG payload once", async () => {
  const reads = spy();
  const drawing = file("wall.dwg", "AC1032", 0, 30000);
  const source = await readCadSource(drawing);
  expect(reads).toEqual([8192]);
  const payload = await source.readDwgBytes(() => true);
  expect(payload?.byteLength).toBe(drawing.size);
  expect(await source.readDwgBytes(() => true)).toBeNull();
  expect(reads).toEqual([8192, drawing.size]);
});

it("accepts all DWG release headers including AC1015, AC1024, AC1027, AC1032", async () => {
  for (const sig of ["AC1015", "AC1018", "AC1021", "AC1024", "AC1027", "AC1032"]) {
    const drawing = file(`plan-${sig}.dwg`, sig, 0, 256);
    const source = await readCadSource(drawing);
    const payload = await source.readDwgBytes(() => true);
    expect(payload?.byteLength).toBe(drawing.size);
  }
});

it("revokes a DWG read if the document lease changes mid-read", async () => {
  const drawing = file("stale.dwg", "AC1032", 0, 10000);
  const source = await readCadSource(drawing);
  let stillCurrent = true;
  let ready!: (a: ArrayBuffer) => void;
  vi.spyOn(drawing, "arrayBuffer").mockReturnValue(new Promise((resolve) => { ready = resolve; }));
  const pending = source.readDwgBytes(() => stillCurrent);
  stillCurrent = false;
  ready(new ArrayBuffer(drawing.size));
  expect(await pending).toBeNull();
});

it("retains the original DXF bytes after probing", async () => {
  const reads = spy();
  const drawing = file("detail.dxf", "0\nSECTION\n", 0, 30000);
  const source = await readCadSource(drawing);
  expect(source.namedDwg).toBe(false);
  expect(source.initial.byteLength).toBe(drawing.size);
  expect(reads).toEqual([8192, drawing.size]);
});
