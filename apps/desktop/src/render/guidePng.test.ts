import { expect, it } from "vitest";
import { unzlibSync } from "three/examples/jsm/libs/fflate.module.js";
import { guidePng } from "./guidePng";
import { Surfaces } from "./scene";
import type { TriMeshData } from "../types/blueprint";

it("packs depth as 16 bit grayscale, preserving low bits", () => {
  const rows = new Uint8Array([0, 127, 255, 128, 0, 0, 255, 254, 255, 255]);
  const png = guidePng(2, 2, 2, rows);
  const bytes = new DataView(png.buffer);
  expect([bytes.getUint32(16), bytes.getUint32(20), png[24], png[25]]).toEqual([2, 2, 16, 0]);
  expect(unzlibSync(png.slice(41, 41 + bytes.getUint32(33)))).toEqual(rows);
});
it("keeps shared finish IDs aligned when transparent triangles sort after opaque ones", () => {
  const scene = new Surfaces();
  const mesh: TriMeshData = {
    id: "a",
    layer: "L",
    name: "chair",
    color: [180, 50, 80],
    positions: [
      [0, 0, 0],
      [0, 0, 1],
      [0, 1, 0],
    ],
    indices: [0, 1, 2],
    normals: [],
    edges: [],
  };
  scene.build({ hidden: [], meshes: [{ ...mesh, opacity: 0.5, id: "glass" }, mesh, { ...mesh, id: "b" }] });
  expect(scene.labels).toHaveLength(3);
  expect(scene.labels[0]).toBe(scene.labels[1]);
  expect(scene.labels[0]).not.toBe(0);
  expect(scene.labels[0]).not.toBe(scene.labels[2]);
  scene.dispose();
});

it("uses the same antialiased coverage on white and transparent linework rows", async () => {
  const { lineworkPng } = await import("./linework");
  const files = lineworkPng(2, 2, new Uint8Array([0, 128, 255, 40]));
  const read = (png: Uint8Array) => [...unzlibSync(png.slice(41, 41 + new DataView(png.buffer).getUint32(33)))];
  expect(files["Linework-Alpha.png"][25]).toBe(4);
  expect(read(files["Linework.png"])).toEqual([0, 255, 127, 0, 0, 215]);
  expect(read(files["Linework-Alpha.png"])).toEqual([0, 0, 0, 0, 128, 0, 0, 255, 0, 40]);
});
