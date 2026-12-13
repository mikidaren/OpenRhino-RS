import { expect, it } from "vitest";
import { cadDocumentToScene, parseDxfText } from "../cad/tomoCad";
import { whatCurveLabel } from "../rhino/circularSamples";

it("What distinguishes nonuniformly scaled block arcs without rewriting their source", () => {
  const dxf = [
    0,"SECTION",2,"BLOCKS",0,"BLOCK",2,"GRID",10,1000,20,2000,30,0,
    0,"ARC",8,"0",10,2500,20,2500,30,0,40,500,50,0,51,90,
    0,"ENDBLK",0,"ENDSEC",0,"SECTION",2,"ENTITIES",
    ...[1,2].flatMap(y => [0,"INSERT",2,"GRID",10,6000,20,3000,30,450,41,2,42,y,50,90]),
    0,"ENDSEC",0,"EOF","",
  ].join("\n");
  const [stretched,uniform] = cadDocumentToScene(parseDxfText(dxf)).curves;
  expect(whatCurveLabel(stretched,true).type).toBe("开放采样曲线（非圆弧）");
  expect(whatCurveLabel(stretched,false).type).toBe("non-circular open sampled curve");
  expect(whatCurveLabel(uniform,false).type).toBe("Arc curve");
  expect(stretched.kind).toBe("Arc");
});
