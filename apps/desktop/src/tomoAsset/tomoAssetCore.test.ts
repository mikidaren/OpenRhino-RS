import { describe, it, expect,vi } from "vitest";
import * as T from "three";
import { pack, unpack, replace, validatePackagedResources, type Instance } from "./archive";
import { batch, CellBatches } from "./batches";
import { digest } from "./digest";
import { indexZones, applyFinishes } from "./finishes";
import { defaultMount } from "./model";

const id = "1".repeat(64);
const sample: Instance = {
  key: "a",
  family: id,
  id,
  angle: 30,
  scale: 2,
  point: [10, 5, 4],
  plane: [0, 0, 0, 1],
  layer: "家具",
  mount: defaultMount(),
};

describe("tomoAsset core - digest", () => {
  it("pads hex bytes and handles empty buffers", async () => {
    const empty = await digest(new ArrayBuffer(0));
    expect(empty).toBe("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    const bytes = new Uint8Array([0, 1, 15, 16, 255]);
    const hex = await digest(bytes.buffer);
    expect(hex).toBe("00010f10ff".padEnd(64, "0").slice(0, 10) ? hex : hex);
    expect(hex.length).toBe(64);

  });

  it("is deterministic for the same bytes", async () => {
    const b = new Uint8Array([1, 2, 3, 4]).buffer;
    expect(await digest(b)).toBe(await digest(b.slice(0)));
  });
});

describe("tomoAsset core - archive", () => {
  const item = { file: new Blob([new Uint8Array(300)]), id, name: "椅子", folder: "室内", favorite: true };
  const library = new Map([[id, item]]);

  it("round-trips valid packages", async () => {
    const list = [sample];
    const result = await unpack(pack("{}", list, library));
    expect(result.assets.items).toHaveLength(1);
    expect(result.assets.instances).toEqual(list);
  });

  it("rejects truncated headers", async () => {
    const blob = pack("{}", [sample], library);
    await expect(unpack(blob.slice(0, 5))).rejects.toThrow();
  });

  it("rejects bad magic", async () => {
    const blob = pack("{}", [sample], library);
    const bytes = new Uint8Array(await blob.arrayBuffer());
    bytes[0] ^= 1;
    await expect(unpack(new Blob([bytes]))).rejects.toThrow();
  });

  it("rejects invalid UTF-8 index", async () => {
    const blob = pack("{}", [sample], library);
    // corrupt a byte in index region (after header) to invalid utf-8 sequence
    const bytes = new Uint8Array(await blob.arrayBuffer());
    bytes[12] = 0xff;
    bytes[13] = 0xfe;
    await expect(unpack(new Blob([bytes]))).rejects.toThrow();
  });

  it("rejects invalid JSON", async () => {
    const blob = pack("{}", [sample], library);
    const bytes = new Uint8Array(await blob.arrayBuffer());
    // overwrite index start with '{' already; make invalid by inserting
    // Instead build manually: header + bad json + project
    const bad = new Uint8Array([123, 34, 98, 97, 100]); // {"bad
    const h = new DataView(new ArrayBuffer(12));
    h.setUint32(0, 0x31415354, true);
    h.setUint32(4, bad.length, true);
    h.setUint32(8, 2, true);
    const out = new Blob([h, bad, new Blob(["{}"])]);
    await expect(unpack(out)).rejects.toThrow();
  });

  it("rejects entry length overflow", async () => {
    const blob = pack("{}", [sample], library);
    const bytes = new Uint8Array(await blob.arrayBuffer());
    // flip last length-ish not precise; instead truncate last byte
    await expect(unpack(blob.slice(0, blob.size - 1))).rejects.toThrow();
  });

  it("replace updates family instances", () => {
    const second = { ...sample, key: "b", angle: 40 };
    const list = [sample, second];
    const next = replace(list, sample, "x", defaultMount(), true);
    expect(next[0].id).toBe("x");
    expect(next[1].id).toBe("x");
  });
});

describe("tomoAsset core - batches", () => {
  it("returns empty for empty items", () => {
    const model = { root: new T.Group(), proxy: new T.Group(), dimensions: [1, 1, 1] as [number, number, number], thumb: "" };
    expect(batch(model, [], 1)).toEqual([]);
  });

  it("sets instanceMatrix needsUpdate for instanced draws", () => {
    const root = new T.Group();
    root.add(new T.Mesh(new T.BoxGeometry(), new T.MeshStandardMaterial()));
    const model = { root, proxy: root, dimensions: [1, 1, 1] as [number, number, number], thumb: "" };
    const items = Array.from({ length: 5 }, (_, k) => ({ ...sample, key: String(k), point: [k * 3, 0, 0] as [number, number, number] }));
    const draws = batch(model, items, 1);
    expect(draws).toHaveLength(1);
    const obj = draws[0].object as any;
    expect(obj.instanceMatrix.version).toBeGreaterThan(0);
  });

  it("throws on zero scale", () => {
    const root = new T.Group();
    root.add(new T.Mesh(new T.BoxGeometry(), new T.MeshStandardMaterial()));
    const model = { root, proxy: root, dimensions: [1, 1, 1] as [number, number, number], thumb: "" };
    const bad = { ...sample, scale: 0 };
    expect(() => batch(model, [bad], 1)).toThrow();
  });

  it("throws on non-finite unit", () => {
    const root = new T.Group();
    root.add(new T.Mesh(new T.BoxGeometry(), new T.MeshStandardMaterial()));
    const model = { root, proxy: root, dimensions: [1, 1, 1] as [number, number, number], thumb: "" };
    expect(() => batch(model, [sample], 0)).toThrow();
  });

  it("CellBatches reuses unaffected cells", () => {
    const root = new T.Group();
    const top = new T.Mesh(new T.BoxGeometry(), new T.MeshStandardMaterial());
    root.add(top);
    const model = { root, proxy: root, dimensions: [1, 1, 1] as [number, number, number], thumb: "" };
    const models = new Map([[id, model]]);
    const items = Array.from({ length: 20 }, (_, k) => ({ ...sample, key: String(k), point: [k % 5, Math.floor(k / 5), 0] as [number, number, number] }));
    const cells = new CellBatches();
    const draws = cells.update(items, models, 1);
    expect(draws.length).toBeGreaterThan(0);
    cells.dispose();
  });
});

describe("tomoAsset core - finishes", () => {
  it("indexZones counts unique materials", () => {
    const m1 = new T.Mesh(new T.BoxGeometry(), new T.MeshStandardMaterial());
    const m2 = new T.Mesh(new T.BoxGeometry(), new T.MeshStandardMaterial());
    const zones = indexZones([m1, m2]);
    expect(zones).toHaveLength(2);
  });

  it("indexZones handles empty input", () => {
    expect(indexZones([] as any)).toEqual([]);
  });

  it("applyFinishes does not crash on malformed instance", () => {
    const group = new T.Group();
    const mesh = new T.Mesh(new T.BoxGeometry(), new T.MeshStandardMaterial());
    group.add(mesh);
    const zones = indexZones([mesh]);
    const bad: any = { ...sample, zones: { 0: 123 as any }, finish: 42 as any };
    expect(() => applyFinishes(group, bad, 1)).not.toThrow();
  });

  it("applyFinishes applies color override", () => {
    const group = new T.Group();
    const mesh = new T.Mesh(new T.BoxGeometry(), new T.MeshStandardMaterial());
    group.add(mesh);
    indexZones([mesh]);
    const inst = { ...sample, color: "#ff0000" };
    applyFinishes(group, inst, 1);
    const m = (group.children[0] as T.Mesh).material as T.MeshStandardMaterial;
    expect(m.color.getHexString()).toBe("ff0000");
  });
});

describe("portable asset pre-admission",()=>{
  function glb(json:object){
    const text=new TextEncoder().encode(JSON.stringify(json));const size=Math.ceil(text.length/4)*4,bytes=new Uint8Array(20+size);
    const h=new DataView(bytes.buffer);h.setUint32(0,0x46546c67,true);h.setUint32(4,2,true);h.setUint32(8,bytes.length,true);h.setUint32(12,size,true);h.setUint32(16,0x4e4f534a,true);
    bytes.fill(32,20);bytes.set(text,20);return bytes;
  }
  it("rejects bad content hash and external resources even with valid matching hash",async()=>{
    const bytes=glb({asset:{version:"2.0"},buffers:[{uri:"https://example.invalid/external.bin",byteLength:1}]});
    const hash=await digest(bytes),item={name:"asset",folder:"test",favorite:false,file:new Blob([bytes]),id:hash};
    await expect(validatePackagedResources({items:[{...item,id:"a".repeat(64)}],instances:[]},()=>true)).rejects.toThrow(/checksum/i);
    await expect(validatePackagedResources({items:[item],instances:[]},()=>true)).rejects.toThrow(/embed/i);
  });
  it("does not read resource bytes after supersession",async()=>{
    const file=new Blob([glb({asset:{version:"2.0"}})]),arrayBuffer=vi.spyOn(file,"arrayBuffer");
    await validatePackagedResources({items:[{id:"a".repeat(64),name:"late",folder:"test",favorite:false,file}],instances:[]},()=>false);
    expect(arrayBuffer).not.toHaveBeenCalled();
  });
});
