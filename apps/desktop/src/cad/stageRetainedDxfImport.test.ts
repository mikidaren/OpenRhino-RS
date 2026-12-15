import { expect, it } from "vitest";
import { stageRetainedDxfImport } from "./stageRetainedDxfImport";

type DXF=(number|string)[];
const put=(options:DXF=[]):DXF=>[0,"INSERT",2,"Room",8,"Walls",10,40000,20,50000,30,3.4,...options];
const line=(layer:string,x=0):DXF=>[0,"LINE",8,layer,10,x,20,0,11,x+2,21,0];
const layer=(name:string,style="CONTINUOUS",aci=7):DXF=>[0,"LAYER",2,name,62,aci,6,style,70,0];
function drawing(root:DXF, child:DXF=line("0"), style="CONTINUOUS", units=6) {
  return [0,"SECTION",2,"HEADER",9,"$ACADVER",1,"AC1032",9,"$INSUNITS",70,units,0,"ENDSEC",
    0,"SECTION",2,"TABLES",0,"TABLE",2,"LAYER",70,4,...layer("0"),...layer("Walls",style),
    ...layer("OFF","CONTINUOUS",-7),...layer("Unused","DASHED"),0,"ENDTAB",0,"ENDSEC",
    0,"SECTION",2,"BLOCKS",0,"BLOCK",2,"Room",10,0,20,0,30,0,...child,0,"ENDBLK",0,"ENDSEC",
    0,"SECTION",2,"ENTITIES",...root,0,"ENDSEC",0,"EOF",""].join("\n");
}
it("stages visible lines in shared original coordinates and keeps standalone geometry editable",()=>{
  const r=stageRetainedDxfImport(drawing([...put(),...line("Walls",39998),...line("OFF",39997),...line("Walls"),67,1]),
    {includeLayers:["Walls","OFF"],centerToOrigin:true});
  expect(r.kind).toBe("ready");
  if (r.kind!=="ready") throw Error(r.detail);
  expect(r.bounds).toEqual({min:[40000,50000,3.4],max:[40002,50000,3.4]});
  expect(r.editable.curves).toHaveLength(1);
  expect(r.editable.curves[0].points[0]).toEqual({x:39998,y:0,z:0});
  expect(r.editable.originOffset).toEqual([0,0,0]);
  expect(r.report.paperRecords).toBe(1);
});
it("refuses a mixed hidden/unchecked root, nested unsupported definitions, and unrepresented style overrides",()=>{
  const arc=[0,"ARC",8,"OFF",10,0,20,0,40,1,50,0,51,90,210,0,220,1,230,0];
  expect(stageRetainedDxfImport(drawing([...put(),...arc]),{includeLayers:["Walls"]})).toMatchObject({kind:"unsupported",reason:"mixed-model",detail:"ARC"});
  expect(stageRetainedDxfImport(drawing(put(),[...line("0"),...arc]))).toMatchObject({kind:"unsupported",reason:"mixed-model",detail:"INSERT"});
  for (const tags of [[62,1],[420,1],[6,"DASHED"],[370,100],[440,0],[70,2,44,4]]) {
    expect(stageRetainedDxfImport(drawing(put(tags)))).toMatchObject({kind:"unsupported",reason:"mixed-model",detail:"INSERT"});
  }
  expect(stageRetainedDxfImport(drawing(put(),undefined,"DASHED"))).toMatchObject({kind:"unsupported",reason:"mixed-model",detail:"noncontinuous CAD layer"});
});
it("declines absent calibrated units, malformed paired vertices, or selected layers with no visible blocks",()=>{
  expect(stageRetainedDxfImport(drawing(put(),undefined,undefined,0))).toMatchObject({kind:"unsupported",reason:"units-unconfirmed"});
  expect(stageRetainedDxfImport(drawing([...put(),0,"LWPOLYLINE",8,"Walls",90,2,10,0,10,1,20,0,20,1])))
    .toMatchObject({kind:"unsupported",reason:"mixed-model",detail:"LWPOLYLINE"});
  expect(stageRetainedDxfImport(drawing(put()),{includeLayers:["OFF"]})).toMatchObject({kind:"unsupported",reason:"no-visible-blocks"});
});
