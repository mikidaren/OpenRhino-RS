import { expect, it } from "vitest";
import { parseDxfText, cadDocumentToScene } from "../cad/tomoCad";
import { deserializeOpenRhinoProject, serializeOpenRhinoProjectStrict } from "../core/projectIO";

it("joins MTEXT 3/3/1 groups before stripping formatting, retaining internal spaces and paragraph boundaries", () => {
  // Two 250-character chunks: the first ends in a space, the second
  // splits a paragraph escape directly before the final group 1.
  const first = "首行 " + "A".repeat(246) + " ";
  const second = "B".repeat(249);
  const source = [
    0,"SECTION",2,"HEADER",9,"$ACADVER",1,"AC1021",9,"$INSUNITS",70,4,0,"ENDSEC",
    0,"SECTION",2,"ENTITIES",
    0,"MTEXT",8,"说明",10,3000,20,1500,30,450,40,200,
    3,first,3,second+"\\",1,"P次行\\P末行",
    0,"MTEXT",8,"标高",10,3000,20,1000,30,450,40,200,1,"标高 +0.45\\P下一行",
    0,"ENDSEC",0,"EOF","",
  ].join("\r\n");
  const {annotations} = cadDocumentToScene(parseDxfText(source));
  const opened = deserializeOpenRhinoProject(serializeOpenRhinoProjectStrict({annotations}));
  if (!opened.ok) throw Error(opened.error);
  expect(opened.project.annotations).toMatchObject([
    {layer:"说明",value:first+second+"\n次行\n末行",insertion:{x:3,y:1.5,z:.45}},
    {layer:"标高",value:"标高 +0.45\n下一行",insertion:{x:3,y:1,z:.45}},
  ]);
});
