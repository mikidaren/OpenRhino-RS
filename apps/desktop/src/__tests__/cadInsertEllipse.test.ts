import { expect, it } from "vitest";
import { cadDocumentToScene, parseDxfText } from "../cad/tomoCad";

it("transforms an ELLIPSE center as a point and its major axis as a vector", () => {
  const dxf = [
    0,"SECTION",2,"HEADER",9,"$INSUNITS",70,4,0,"ENDSEC",
    0,"SECTION",2,"BLOCKS",0,"BLOCK",2,"E",10,1000,20,2000,30,100,
    0,"ELLIPSE",8,"0",10,2500,20,2500,30,250,11,1000,21,0,31,0,40,.5,41,0,42,Math.PI*2,
    0,"ENDBLK",0,"ENDSEC",0,"SECTION",2,"ENTITIES",
    0,"INSERT",8,"SITE",2,"E",10,6000,20,3000,30,450,41,2,42,2,43,2,50,90,
    0,"ENDSEC",0,"EOF","",
  ].join("\n");
  const [curve] = cadDocumentToScene(parseDxfText(dxf),{curveSegments:32}).curves;
  expect(curve).toMatchObject({layer:"SITE",kind:"Polyline",closed:true});
  expect(curve.points).toHaveLength(33);
  curve.points.forEach(({x,y,z},i) => {
    const t = i*Math.PI/16;
    expect(x).toBeCloseTo(5-Math.sin(t),10);
    expect(y).toBeCloseTo(6+2*Math.cos(t),10);
    expect(z).toBeCloseTo(.75,10);
  });
});

it("maps both original axes of an oblique elliptical arc through a nonuniform INSERT", () => {
  const dxf = [
    0,"SECTION",2,"HEADER",9,"$INSUNITS",70,4,0,"ENDSEC",
    0,"SECTION",2,"BLOCKS",0,"BLOCK",2,"E",10,1000,20,2000,30,100,
    0,"ELLIPSE",8,"0",10,2500,20,2500,30,250,11,800,21,600,31,0,40,.5,41,0,42,Math.PI,
    0,"ENDBLK",0,"ENDSEC",0,"SECTION",2,"ENTITIES",
    0,"INSERT",8,"雨棚",2,"E",10,6000,20,3000,30,450,41,2,42,1,43,1,50,90,
    0,"ENDSEC",0,"EOF","",
  ].join("\n");
  const [curve] = cadDocumentToScene(parseDxfText(dxf),{curveSegments:32}).curves;
  expect(curve).toMatchObject({layer:"雨棚",kind:"Polyline",closed:false});
  expect(curve.points).toHaveLength(33);
  curve.points.forEach(({x,y,z},i) => {
    const t = i*Math.PI/32;
    expect(x).toBeCloseTo(5.5-.6*Math.cos(t)-.4*Math.sin(t),10);
    expect(y).toBeCloseTo(6+1.6*Math.cos(t)-.6*Math.sin(t),10);
    expect(z).toBeCloseTo(.6,10);
  });
});
