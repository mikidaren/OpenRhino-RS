import { expect,it } from "vitest";
import { cadDocumentToScene,parseDxfText } from "../cad/tomoCad";

const insert = (name:string,x:number) => [0,"INSERT",8,"PLAN",2,name,10,x,20,10,30,30];
function parse(...extra:(string|number)[]) {
  return parseDxfText([0,"SECTION",2,"HEADER",9,"$INSUNITS",70,6,0,"ENDSEC",
    0,"SECTION",2,"BLOCKS",0,"BLOCK",2,"REAL",10,5,20,0,30,0,
    0,"LINE",8,"0",10,5,20,0,11,7,21,0,0,"ENDBLK",0,"ENDSEC",
    0,"SECTION",2,"ENTITIES",0,"LINE",8,"PLAN",10,0,20,10,30,30,11,4,21,10,31,30,
    ...insert("real",8),...extra,0,"ENDSEC",0,"EOF",""].join("\n"));
}
it("does not let a missing block move the origin or alter extents of valid geometry",()=>{
  const control=parse(), doc=parse(...insert("MISSING",900_000));
  expect(doc.bounds).toEqual(control.bounds);
  const result=cadDocumentToScene(doc,{centerToOrigin:true});
  expect(result.originOffset).toEqual([5,10,30]);
  expect(result.curves.map(c=>c.points.map(p=>p.x))).toEqual([[-5,-1],[3,5]]);
  expect(result.warnings.join(" ")).toContain("INSERT references missing block MISSING");
  expect(cadDocumentToScene(doc).curves.map(c=>c.points.map(p=>p.x))).toEqual([[0,4],[8,10]]);
});
