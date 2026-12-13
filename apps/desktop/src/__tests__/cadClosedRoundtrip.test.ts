import { expect, it } from "vitest";
import { cadDocumentToScene, exportSceneToDxf, parseDxfText } from "../cad/tomoCad";
import type { CurveData } from "../types/blueprint";

const a = { x:0, y:0, z:.45 };
const loop = [a, { ...a,x:4 }, { ...a,x:4,y:2 }, { ...a,y:2 }];
const write = (points: CurveData["points"], closed = true) =>
  parseDxfText(exportSceneToDxf({ curves: [{ kind:"Polyline", layer:"标高线", points, closed }], meshes:[] }));

it("retains one closing point in the scene and none in closed DXF vertex lists", () => {
  const points = [...loop,a,a];
  let file = write(points);
  for (let i=0; i<3; i++) {
    expect(file.entities[0].vertices).toHaveLength(4);
    const [curve] = cadDocumentToScene(file).curves;
    expect(curve).toMatchObject({ layer:"标高线", points:[...loop,a], closed:true });
    file = write(curve.points);
  }
  expect(points).toHaveLength(6);
});

it("preserves open return paths and near-coincident or different-height vertices", () => {
  expect(write([...loop,a],false).entities[0].vertices).toHaveLength(5);
  expect(write([...loop,{...a,x:1e-8}]).entities[0].vertices).toHaveLength(5);
  const roof = write([...loop,{...a,z:.75},a]).entities[0];
  expect(roof.kind).toBe("POLYLINE");
  expect(roof.vertices).toHaveLength(5);
  expect(roof.vertices?.[4].p).toEqual([0,0,.75]);
});
