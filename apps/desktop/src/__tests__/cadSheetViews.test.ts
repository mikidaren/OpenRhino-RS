import { expect, it } from "vitest";
import { sceneToPdf2DBytes, sceneToSvg2D } from "../core/geometry/cadIoR6";
import { emptyMeshData } from "../core/geometry/math";
import type { CurveData } from "../types/blueprint";

// A 4 m inclined line with runs 3.2 and 2.4 m. Offset the origin to
// catch accidental use of an absolute Z coordinate in page fitting.
const curves: CurveData[] = [
  {kind:"Line",closed:false,points:[{x:1,y:2,z:10},{x:4.2,y:2,z:12.4}]},
  {kind:"Line",closed:false,points:[{x:1,y:2,z:10},{x:1,y:4.4,z:10}]},
];
const mesh = emptyMeshData();
mesh.positions = [[1,2,10],[4.2,2,12.4],[1,4.4,10]];
mesh.indices = [0,1,2];

it("keeps default SVG and PDF equivalent to explicit Top", () => {
  expect(sceneToSvg2D([mesh],curves)).toBe(sceneToSvg2D([mesh],curves,"top"));
  expect(sceneToPdf2DBytes([mesh],curves)).toEqual(sceneToPdf2DBytes([mesh],curves,"top"));
});

it.each([
  ["top","32,576 768,576 32,24","36 193.5 m\n576 193.5 l\n36 598.5 l"],
  ["front","32,576 768,24 32,576","36 193.5 m\n576 598.5 l\n36 193.5 l"],
  ["right","124,576 124,24 676,576","36 126 m\n36 666 l\n576 126 l"],
] as const)("projects mesh and line into %s using a shared uniform fit", (view,svg,pdf) => {
  const s = sceneToSvg2D([mesh],curves,view);
  expect(s).toContain(`<polygon points="${svg}"`);
  expect(s).toContain(`points="${svg.split(" ").slice(0,2).join(" ")}"`);
  const p = new TextDecoder().decode(sceneToPdf2DBytes([mesh],curves,view));
  expect(p).toContain(pdf);
  expect(p).toContain(pdf.split("\n").slice(0,2).join("\n")+"\nS");
});

it("keeps SVG object IDs unique across meshes, repeated lines and colliding suffixes", () => {
  const inputs = ["Line-2", "Line", "Line"].map(name => ({...curves[0]!, name}));
  const svg = sceneToSvg2D([{...mesh, name:"Line"}], inputs);
  expect([...svg.matchAll(/ id="([^"]+)"/g)].map(m => m[1])).toEqual(["Line","Line-2","Line-3","Line-4"]);
  expect(sceneToSvg2D([], curves)).toContain('id="Line-2"');
});
