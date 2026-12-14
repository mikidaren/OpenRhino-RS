import { expect, it } from "vitest";
import { parseDxfText, cadDocumentToScene } from "../cad/tomoCad";
import { deserializeOpenRhinoProject, serializeOpenRhinoProjectStrict } from "../core/projectIO";

const dxf = [
  0,"SECTION",2,"HEADER",9,"$INSUNITS",70,4,0,"ENDSEC",0,"SECTION",2,"ENTITIES",
  0,"TEXT",8,"文字",10,1500,20,2000,30,450,40,400,1,"水平 A",
  0,"TEXT",8,"文字",10,4500,20,3000,30,-1200,40,400,1,"立面 B",210,0,220,-1,230,0,
  0,"POINT",8,"DATUM",10,4500,20,1200,30,3000,210,0,220,-1,230,0,
  0,"MTEXT",8,"文字",10,4500,20,1200,30,3000,40,400,1,"立面 C",210,0,220,-1,230,0,
  0,"ENDSEC",0,"EOF","",
].join("\n");

it("persists the TEXT object-plane anchor alongside world-space POINT and MTEXT", () => {
  const {annotations} = cadDocumentToScene(parseDxfText(dxf));
  const saved = deserializeOpenRhinoProject(serializeOpenRhinoProjectStrict({annotations}));
  if (!saved.ok) throw Error(saved.error);
  const front = {x:4.5,y:1.2,z:3};
  expect(saved.project.annotations).toMatchObject([
    {kind:"text",value:"水平 A",insertion:{x:1.5,y:2,z:.45}},
    {kind:"text",value:"立面 B",insertion:front},
    {kind:"dot",position:front},
    {kind:"text",value:"立面 C",insertion:front},
  ]);
});

it("uses both DXF arbitrary-axis branches for a tilted and reversed normal", () => {
  // Independent reference: ezdxf 1.4.5 OCS(normal).to_wcs((1,2,3)).
  for (const [nx,ny,nz,x,y,z] of [
    [0,0,-1,-1,2,-3],
    [1,2,3,-.809780630863279,.6165067157732318,3.600579786546213],
    [.001,0,1,1.002999498500376,2,2.9989985005011244],
  ]) {
    const doc = parseDxfText([0,"SECTION",2,"ENTITIES",0,"TEXT",10,1,20,2,30,3,1,"A",
      210,nx,220,ny,230,nz,0,"ENDSEC",0,"EOF",""].join("\n"));
    const p = doc.entities[0].position!;
    [x,y,z].forEach((v,i)=>expect(p[i]).toBeCloseTo(v,10));
  }
});

it("uses the justified TEXT anchor in OCS, ignoring a spare second point on baseline-left TEXT", () => {
  const data = [
    0,"SECTION",2,"HEADER",9,"$INSUNITS",70,4,0,"ENDSEC",0,"SECTION",2,"ENTITIES",
    0,"TEXT",10,0,20,0,40,250,1,"A",72,1,11,4500,21,3000,31,-1200,210,0,220,-1,230,0,
    0,"TEXT",10,0,20,0,40,250,1,"B",11,6000,21,2000,73,3,
    0,"TEXT",10,500,20,250,40,250,1,"C",11,0,21,0,
    0,"ENDSEC",0,"EOF","",
  ].join("\n");
  expect(cadDocumentToScene(parseDxfText(data)).annotations).toMatchObject([
    {value:"A",insertion:{x:4.5,y:1.2,z:3}},
    {value:"B",insertion:{x:6,y:2,z:0}},
    {value:"C",insertion:{x:.5,y:.25,z:0}},
  ]);
});
