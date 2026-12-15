import { afterEach, expect, it, vi } from "vitest";
import { readCadSource } from "./readCadSource";

const live = { pilot:true, versionCode:"AC1032", current:()=>true };
const block = new Blob([new Uint8Array(1 << 20)]);
const file = (name: string, header: string, blocks=0, tail=0) =>
  new File([header,...Array<Blob>(blocks).fill(block),new Uint8Array(tail)],name);
const spy = () => {
  const reads: number[] = [];
  const open = Blob.prototype.arrayBuffer;
  vi.spyOn(Blob.prototype,"arrayBuffer").mockImplementation(function(this:Blob) {
    reads.push(this.size);
    return open.call(this);
  });
  return reads;
};
afterEach(() => vi.restoreAllMocks());

it("reads only 8 KiB of a large DWG in either default or opted-in mode", async () => {
  const reads = spy();
  const drawing = file("survey.DWG","AC1032",64);
  const source = await readCadSource(drawing);
  expect(new TextDecoder().decode(source.initial.slice(0,6))).toBe("AC1032");
  expect(source.namedDwg).toBe(true);
  expect(await source.readDwgPayload({...live,pilot:false})).toBeNull();
  expect(await source.readDwgPayload(live)).toBeNull();
  expect(reads).toEqual([8192]);
});

it("does not fully read old, truncated, disabled or stale DWG", async () => {
  const reads = spy();
  const source = await readCadSource(file("wall.dwg","AC1032",0,10000));
  for (const request of [{...live,versionCode:"AC1027"},{...live,pilot:false},{...live,current:()=>false}]) {
    expect(await source.readDwgPayload(request)).toBeNull();
  }
  const truncated = await readCadSource(file("wrong.dwg","AC1032"));
  expect(await truncated.readDwgPayload(live)).toBeNull();
  expect(reads).toEqual([8192,6]);
});

it("reads full eligible payload only once, and reuses an already complete small probe", async () => {
  const reads = spy();
  const drawing=file("wall.dwg","AC1032",0,30000);
  const source = await readCadSource(drawing);
  expect(reads).toEqual([8192]);
  const payload=await source.readDwgPayload(live);
  expect(payload?.byteLength).toBe(drawing.size);
  expect(await source.readDwgPayload(live)).toBeNull();
  expect(reads).toEqual([8192,drawing.size]);
  const tiny=await readCadSource(file("small.dwg","AC1032",0,256));
  expect(await tiny.readDwgPayload(live)).toBe(tiny.initial);
  expect(reads).toEqual([8192,drawing.size,262]);
});

it("revokes a result if the document lease changes during full read", async () => {
  const drawing=file("stale.dwg","AC1032",0,10000);
  const source=await readCadSource(drawing);
  let stillCurrent=true;
  let ready!: (a: ArrayBuffer) => void;
  const full = vi.spyOn(drawing,"arrayBuffer")
    .mockReturnValue(new Promise(resolve => { ready=resolve; }));
  const pending=source.readDwgPayload({...live,current:()=>stillCurrent});
  expect(full).toHaveBeenCalledTimes(1);
  stillCurrent=false;
  ready(new ArrayBuffer(drawing.size));
  expect(await pending).toBeNull();
});

it("retains the original DXF bytes after probing and does not read twice for small DXF", async () => {
  const reads = spy();
  const drawing=file("detail.dxf","0\nSECTION\n",0,30000);
  const source=await readCadSource(drawing);
  expect(source.namedDwg).toBe(false);
  expect(source.initial.byteLength).toBe(drawing.size);
  expect(new TextDecoder().decode(source.initial.slice(0,10))).toBe("0\nSECTION\n");
  expect(reads).toEqual([8192,drawing.size]);
  const small = file("small.dxf","0\nSECTION\n",0,120);
  expect((await readCadSource(small)).initial.byteLength).toBe(small.size);
  expect(reads).toEqual([8192,drawing.size,small.size]);
});

it("recognizes a DWG header under another suffix without eagerly reading its geometry", async () => {
  const reads = spy();
  const disguised = file("wall.dxf","ac1032",0,30000);
  const source = await readCadSource(disguised);
  expect(source.namedDwg).toBe(false);
  expect(source.initial.byteLength).toBe(8192);
  expect(await source.readDwgPayload({...live,pilot:false})).toBeNull();
  expect(reads).toEqual([8192]);
  const payload = await source.readDwgPayload(live);
  expect(payload?.byteLength).toBe(disguised.size);
  expect(await source.readDwgPayload(live)).toBeNull();
  expect(reads).toEqual([8192,disguised.size]);
});
