import {createElement} from "react";
import {renderToStaticMarkup} from "react-dom/server";
import {expect, it} from "vitest";
import {CadImportModal} from "../components/CadImportModal";
import {cadDocumentToScene, parseDxfText} from "../cad/tomoCad";
import {deserializeTomo3DProject, serializeTomo3DProjectStrict} from "../core/projectIO";

it.each([[6,1],[4,1000]])("auto-checks origin centering for surveyed sites while keeping explicit false option ($INSUNITS=%i)", (units,f) => {
  const parsedDoc = parseDxfText([
    0,"SECTION",2,"HEADER",9,"$INSUNITS",70,units,0,"ENDSEC",
    0,"SECTION",2,"ENTITIES",0,"LINE",8,"Site",
    10,39994*f,20,-40000*f,30,123.25*f,11,40006*f,21,-40000*f,31,124.75*f,
    0,"ENDSEC",0,"EOF","",
  ].join("\n"));
  const html = renderToStaticMarkup(createElement(CadImportModal, {
    open:true,fileName:"site.dxf",parsedDoc,onClose:()=>{},onConfirm:()=>{},
  }));
  const toggle = html.match(/<input[^>]+type="checkbox"[^>]*\/>\s*<span>Move geometry to origin/);
  expect(toggle).not.toBeNull();
  expect(toggle![0]).toContain("checked");
  expect(html).toContain("Moves the imported XY coordinates");
  for (const centerToOrigin of [false,true]) {
    const scene = cadDocumentToScene(parsedDoc,{centerToOrigin});
    expect(scene.originOffset).toEqual(centerToOrigin ? [40000*f,-40000*f,123.25*f] : [0,0,0]);
    const opened = deserializeTomo3DProject(serializeTomo3DProjectStrict({curves:scene.curves}));
    if (!opened.ok) throw Error(opened.error);
    expect(opened.project.curves[0].points).toEqual(centerToOrigin
      ? [{x:-6,y:0,z:0},{x:6,y:0,z:1.5}]
      : [{x:39994,y:-40000,z:123.25},{x:40006,y:-40000,z:124.75}]);
  }
});
