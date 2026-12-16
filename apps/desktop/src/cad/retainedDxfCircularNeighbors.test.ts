import { expect, it } from "vitest";
import { stageRetainedDxfImport } from "./stageRetainedDxfImport";
import { exportSceneToDxf, parseDxfText } from "./tomoCad";

type Dxf=(number|string)[];
const line:Dxf=[0,"LINE",8,"0",10,0,20,0,11,2,21,0];
const insert:Dxf=[0,"INSERT",2,"Room",8,"Blocks",10,40000,20,50000,30,3.4];
const circular=(kind:"ARC"|"CIRCLE",extra:Dxf=[],layer="Editable"):Dxf =>
  [0,kind,8,layer,10,40010,20,50000,30,3.4,40,4,...extra];
function drawing(neighbors:Dxf=[], members:Dxf=line, units=6) {
  return [0,"SECTION",2,"HEADER",9,"$ACADVER",1,"AC1032",9,"$INSUNITS",70,units,0,"ENDSEC",
    0,"SECTION",2,"TABLES",0,"TABLE",2,"LAYER",70,4,0,"LAYER",2,"0",62,7,0,"LAYER",2,"Blocks",62,7,
    0,"LAYER",2,"Editable",62,3,0,"LAYER",2,"Hidden",62,-7,0,"ENDTAB",0,"ENDSEC",
    0,"SECTION",2,"BLOCKS",0,"BLOCK",2,"Room",10,0,20,0,30,0,...members,0,"ENDBLK",0,"ENDSEC",
    0,"SECTION",2,"ENTITIES",...insert,...neighbors,0,"ENDSEC",0,"EOF",""].join("\n");
}

it("retains the independent line block; editable ARC wraps 350°→10° and CIRCLE stays closed at world coordinates",()=>{
  const rows=[...circular("ARC",[50,350,51,10]),...circular("CIRCLE")];
  const result=stageRetainedDxfImport(drawing(rows),{includeLayers:["Blocks","Editable"]});
  expect(result.kind).toBe("ready");
  if (result.kind!=="ready") throw Error(result.detail);
  expect(result.reference.placements).toHaveLength(1);
  expect(result.reference.definitions[0].strokes).toHaveLength(1);
  expect(JSON.stringify(result.reference)).not.toContain("Editable");
  const [arc,circle]=result.editable.curves;
  expect([arc.kind,arc.closed,circle.kind,circle.closed]).toEqual(["Arc",false,"Circle",true]);
  expect([arc.points.length,circle.points.length]).toEqual([33,64]);
  expect(arc.points[0].y).toBeCloseTo(50000-4*Math.sin(Math.PI/18),9);
  expect(arc.points[16].x).toBeCloseTo(40014,9);
  expect(arc.points[32].y).toBeCloseTo(50000+4*Math.sin(Math.PI/18),9);
  expect(arc.points.every(p=>p.z===3.4)).toBe(true);
  expect(circle.points[0]).not.toEqual(circle.points[63]);
  expect(circle.points[32]).toEqual({x:40006,y:50000,z:3.4});
  expect(result.editable.originOffset).toEqual([0,0,0]);
  const round=exportSceneToDxf({curves:result.editable.curves,meshes:[]});
  const reparsed=parseDxfText(round).entities;
  expect(reparsed.map(e=>e.kind)).toEqual(["ARC","CIRCLE"]);
  expect(reparsed[0].startAngle).toBeCloseTo(350*Math.PI/180,9);
  expect(reparsed[0].endAngle).toBeCloseTo(10*Math.PI/180,9);
  expect(reparsed[0].radius).toBeCloseTo(4,8);
});

it("rejects undeclared/malformed circular values and ambiguous angular spans atomically",()=>{
  const bad:Dxf[]=[
    [0,"CIRCLE",8,"Editable",10,0,20,0],
    [0,"CIRCLE",8,"Editable",10,0,40,1],
    [0,"CIRCLE",8,"Editable",10,0,20,0,40,-4],
    [0,"CIRCLE",8,"Editable",10,0,20,0,40,"0x02"],
    circular("ARC",[50,0]), circular("ARC",[50,0,51,""]),
    circular("ARC",[50,25,50,25,51,40]),
    circular("ARC",[50,0,51,360]), circular("ARC",[50,360,51,0]),
    circular("ARC",[50,90,51,90]), circular("ARC",[50,0,51,359.99999]),
    circular("ARC",[50,20,51,400]),
    circular("ARC",[50,0,51,90,210,0,220,1,230,0]),
    circular("CIRCLE",[62,1]),
  ];
  for (const row of bad) expect(stageRetainedDxfImport(drawing(row))).toMatchObject({kind:"unsupported",reason:"mixed-model"});
});

it("never certifies ARC or CIRCLE inside a retained definition, even when the same raw shape works standalone",()=>{
  for (const entity of [circular("ARC",[50,350,51,10]),circular("CIRCLE")]) {
    expect(stageRetainedDxfImport(drawing([], [...line,...entity])))
      .toMatchObject({kind:"unsupported",reason:"mixed-model",detail:"INSERT"});
  }
});

it("does not persist valid hidden or unchecked circular neighbors; render-collapse and unsafe resampling fail closed",()=>{
  const valid=circular("ARC",[50,350,51,10],"Hidden");
  const filtered=stageRetainedDxfImport(drawing([...valid,...circular("CIRCLE")]),{includeLayers:["Blocks","Hidden"]});
  expect(filtered.kind).toBe("ready");
  if (filtered.kind!=="ready") throw Error(filtered.detail);
  expect(filtered.editable.curves).toHaveLength(0);
  expect(filtered.editable.layers).toHaveLength(0);
  expect(JSON.stringify(filtered.reference)).not.toMatch(/Hidden|Editable/);
  const collapsed:Dxf=[0,"CIRCLE",8,"Editable",10,1e20,20,1e20,40,4];
  expect(stageRetainedDxfImport(drawing(collapsed))).toMatchObject({kind:"unsupported",reason:"coordinates"});
  expect(stageRetainedDxfImport(drawing(circular("CIRCLE")),{curveSegments:Infinity}))
    .toMatchObject({kind:"unsupported",reason:"limit"});
});

it("normalizes a millimetre circle and refuses over-budget editable samples before tessellation",()=>{
  const circle=circular("CIRCLE",[210,0,220,0,230,1]);
  const result=stageRetainedDxfImport(drawing(circle,undefined,4));
  expect(result.kind).toBe("ready");
  if (result.kind!=="ready") throw Error(result.detail);
  expect(result.editable.curves[0].points[0].x).toBeCloseTo(40.014,9);
  expect(result.editable.curves[0].points[0].z).toBeCloseTo(0.0034,9);
  const dense:Dxf=[];
  for (let i=0;i<5_000;i++) dense.push(...circle);
  expect(stageRetainedDxfImport(drawing(dense))).toMatchObject({kind:"unsupported",reason:"limit",detail:"editable circular sample limit"});
});
