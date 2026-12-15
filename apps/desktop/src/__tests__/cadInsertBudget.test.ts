import { expect,it } from "vitest";
import { CAD_INSERT_BUDGET_ERROR,cadDocumentToScene,parseDxfText } from "../cad/tomoCad";

const line = [0,"LINE",8,"GEOM",10,0,20,0,11,1,21,0];
const insert = (name:string,x:number)=>[0,"INSERT",8,"LAYOUT",2,name,10,x,20,0];
function doc(...entities:(string|number)[]) {
  return parseDxfText([0,"SECTION",2,"BLOCKS",
    0,"BLOCK",2,"PARENT",...insert("LEAF",2),...insert("LEAF",4),0,"ENDBLK",
    0,"BLOCK",2,"LEAF",...line,0,"ENDBLK",0,"ENDSEC",
    0,"SECTION",2,"ENTITIES",...entities,0,"ENDSEC",0,"EOF",""].join("\n"));
}
it("bounds nested expansion, never returns a partial result and leaves the source reusable",()=>{
  const d=doc(...insert("PARENT",10));
  expect(()=>cadDocumentToScene(d,undefined,4)).toThrow(CAD_INSERT_BUDGET_ERROR);
  expect(()=>cadDocumentToScene(d,{includeLayers:[]},4)).toThrow(CAD_INSERT_BUDGET_ERROR);
  const result=cadDocumentToScene(d,undefined,5);
  expect(result.curves.map(c=>c.points[0].x)).toEqual([12,14]);
  expect(cadDocumentToScene(d)).toEqual(result);
});
it("does not apply the INSERT budget to ordinary geometry",()=>{
  expect(cadDocumentToScene(doc(...line),undefined,0).curves).toHaveLength(1);
});
