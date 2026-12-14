import {expect,it} from "vitest";
import {parseDxfText,cadDocumentToScene} from "../cad/tomoCad";

function panel(fourthX:number) {
  const dxf=[0,"SECTION",2,"ENTITIES",0,"SOLID",8,"Panel",
    10,0,20,0,11,4,21,0,12,0,22,2,13,fourthX,23,2,0,"ENDSEC",0,"EOF"].join("\n");
  return cadDocumentToScene(parseDxfText(dxf),{unitScaleOverride:1,centerToOrigin:false}).meshes[0];
}
it("reads DXF SOLID corners as two rows, with consistent face winding",()=>{
  expect(panel(4).positions.map(p=>[p[0],p[1]])).toEqual([[0,0],[4,0],[4,2],[0,0],[4,2],[0,2]]);
});
it("keeps a repeated final SOLID corner triangular",()=>{
  expect(panel(0).positions).toHaveLength(3);
});
it("places a vertical SOLID at its OCS elevation along +Y",()=>{
  const dxf=[0,"SECTION",2,"ENTITIES",0,"SOLID",8,"Panel",
    10,0,20,0,30,3,11,4,21,0,31,3,12,0,22,2,32,3,13,4,23,2,33,3,
    210,0,220,1,230,0,0,"ENDSEC",0,"EOF"].join("\n");
  const [mesh]=cadDocumentToScene(parseDxfText(dxf),{unitScaleOverride:1,centerToOrigin:false}).meshes;
  expect(mesh.positions).toEqual([[0,3,0],[-4,3,0],[-4,3,2],[0,3,0],[-4,3,2],[0,3,2]]);
});
