import { expect, it } from "vitest";
import { parseDxfText, cadDocumentToScene } from "../cad/tomoCad";
import { deserializeOpenRhinoProject, serializeOpenRhinoProjectStrict } from "../core/projectIO";

const legacyLayer = String.raw`\U+6587\U+5b57`;
function drawing(version: string, value: string) {
  return [
    0,"SECTION",2,"HEADER",9,"$ACADVER",1,version,0,"ENDSEC",
    0,"SECTION",2,"TABLES",0,"TABLE",2,"LAYER",
    0,"LAYER",2,legacyLayer,62,3,70,0,0,"ENDTAB",0,"ENDSEC",
    0,"SECTION",2,"BLOCKS",0,"BLOCK",2,"UNIT",
    0,"TEXT",8,"文字",10,0,20,0,40,250,1,"原文",0,"ENDBLK",0,"ENDSEC",
    0,"SECTION",2,"ENTITIES",
    0,"TEXT",8,legacyLayer,10,1500,20,2000,30,450,40,250,1,value,
    0,"INSERT",8,"文字",2,"UNIT",10,3500,20,1000,30,3000,
    0,"ENDSEC",0,"EOF","",
  ].join("\n");
}

it("shares one legacy table layer across literal and escaped entity names, including block members", () => {
  const doc = parseDxfText(drawing("AC1009", String.raw`\U+6c34\U+5E73 A`));
  expect(doc.layers).toMatchObject([{name:"文字",aciColor:3}]);
  const {annotations} = cadDocumentToScene(doc,{includeLayers:["文字"],unitScaleOverride:.001});
  const opened = deserializeOpenRhinoProject(serializeOpenRhinoProjectStrict({annotations}));
  if (!opened.ok) throw Error(opened.error);
  expect(opened.project.annotations).toMatchObject([
    {layer:"文字",value:"水平 A",insertion:{x:1.5,y:2,z:.45}},
    {layer:"文字",value:"原文",insertion:{x:3.5,y:1,z:3}},
  ]);
});

it("leaves literal slashes, malformed escapes, controls and unpaired surrogates alone", () => {
  const input = String.raw`中文 \\U+6587 \U+12 \U+X003 \U+000a \U+D812 \U+005cU+6587`;
  const doc = parseDxfText(drawing("AC1009",input));
  expect(doc.entities[0].text).toBe(String.raw`中文 \\U+6587 \U+12 \U+X003 \U+000a \U+D812 \U+6587`);
});

it("never guesses legacy encoding for UTF-8 or unversioned input", () => {
  for (const version of ["AC1021","AC1032",""]) {
    const value = String.raw`中文 \U+6587`;
    expect(parseDxfText(drawing(version,value)).entities[0].text).toBe(value);
  }
});
