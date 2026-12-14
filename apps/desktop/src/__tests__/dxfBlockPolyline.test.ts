import {expect,it} from "vitest";
import {parseDxfText,cadDocumentToScene} from "../cad/tomoCad";

function load(flags:number) {
  const text=[0,"SECTION",2,"BLOCKS",0,"BLOCK",2,"Bay",10,1,20,0,
    0,"POLYLINE",70,flags,66,1,30,2,
    0,"VERTEX",10,1,20,0,30,0,0,"VERTEX",10,4,20,0,30,0,0,"SEQEND",
    0,"LINE",10,1,20,1,11,4,21,1,0,"ENDBLK",0,"ENDSEC",
    0,"SECTION",2,"ENTITIES",0,"INSERT",2,"Bay",8,"Roof",10,5,20,6,30,7,
    0,"ENDSEC",0,"EOF"].join("\n");
  return cadDocumentToScene(parseDxfText(text),{unitScaleOverride:1,centerToOrigin:false});
}

it("preserves block POLYLINE vertices, header elevation and subsequent LINE",()=>{
  const {curves}=load(0);
  expect(curves).toHaveLength(2);
  expect(curves[0].points).toEqual([{x:5,y:6,z:9},{x:8,y:6,z:9}]);
  expect(curves[0].layer).toBe("Roof");
});

it("does not connect polyface mesh records into a bogus block outline",()=>{
  const {curves,warnings}=load(64);
  expect(curves).toHaveLength(1);
  expect(warnings.join(" ")).toMatch(/POLYLINE.*mesh.*Bay/);
});
