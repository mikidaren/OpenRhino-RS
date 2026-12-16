import {expect,it} from "vitest";
import {readFileSync} from "node:fs";
import {bindManualSectionEvidence} from "./manualSectionLinkEvidence";
import {createImportedDrawingSheetSession} from "./importedDrawingSheetSession";
import {projectPairedDrawingSheet} from "./projectPairedDrawingSheet";
import {readPairedDrawing} from "./paired-drawing-evidence/read-paired-drawing.mjs";
import {cadDocumentToScene,parseDxfText} from "../cad/tomoCad";
import {allocateCadIds} from "../cad/allocateCadIds";
import {DocumentHistory} from "../app/documentHistory";
import {captureCadDrawingBatch} from "../app/aiDrawingEvidence";

const text=readFileSync(new URL("../../../../section-plus-unpaired-l.dxf",import.meta.url),"utf8");
const bytes=new TextEncoder().encode(text).buffer;
it("explicitly pairs the editable L with the numbered same-file section, and expires without writes",async()=>{
  const graph={},history=new DocumentHistory(),session=history.session;
  const stamp=()=>({session:history.session,revision:history.revision,marker:history.marker,graph});
  let report;
  const adopted=createImportedDrawingSheetSession(stamp,async (data,signal)=>{
    report=await readPairedDrawing(data,signal);
    return report?projectPairedDrawingSheet(report):null;
  });
  const file={name:"synthetic.dxf",size:bytes.byteLength,arrayBuffer:async()=>bytes.slice(0)};
  const start=adopted.begin(file),accept=adopted.prepareAdoption(start);
  history.commit(()=>null,()=>{}); // Import adoption marker, no geometry writer.
  expect(accept()).toBe(true);
  const sourceScope=adopted.reader.currentScope();
  expect(sourceScope).toBeTruthy();const readout=await adopted.reader.read(sourceScope);expect(readout).toBeTruthy();
  const doc=parseDxfText(text),scene=allocateCadIds(cadDocumentToScene(doc,{}),[]);
  const batch=captureCadDrawingBatch(session,file.name,doc,{},scene);
  const profile=scene.curves.find(c=>c.layer==="PICK-EDITABLE-L"),ids=[profile.id];
  const adoptedStamp=stamp(),revision=adoptedStamp.revision;
  const selection={session,revision,ownerIds:ids,contour:{source:profile,writable:true,standalone:true}};
  const live={cadSourceScope:sourceScope,sheetSourceScope:sourceScope,sessionMarker:adoptedStamp.marker,
    drawing:{session,revision,batch,curveIds:ids,sceneCurves:scene.curves,unavailable:new Set()},selection,readout};
  const picked={reviewedScope:sourceScope,profileId:profile.id,sectionId:"section:A-A",lowerDatumId:"A:L01",upperDatumId:"A:L02"};
  expect(bindManualSectionEvidence(live)).toEqual({kind:"blocked",reason:"explicit-choice"});
  const preview=bindManualSectionEvidence(live,picked);
  expect(preview).toMatchObject({kind:"read-only",relation:"user-selected-not-inferred",profileId:profile.id,
    sectionSpanMetres:3.2,lowerDatumId:"A:L01",upperDatumId:"A:L02"});
  expect(preview.witnesses.some(x=>x.ref.endsWith("E040"))).toBe(true);
  for(const field of ["confirm","request","worldBase","placement","commit"]) expect(preview).not.toHaveProperty(field);
  expect(preview.isCurrent(live)).toBe(true);
  expect(bindManualSectionEvidence(live,{...picked,upperDatumId:"B:L02"})).toEqual({kind:"blocked",reason:"section"});
  expect(bindManualSectionEvidence({...live,sheetSourceScope:{sameFileName:file.name}},picked)).toEqual({kind:"blocked",reason:"different-source"});
  expect(bindManualSectionEvidence({...live,drawing:{...live.drawing,batch:{...batch,units:"unverified"}}},picked))
    .toEqual({kind:"blocked",reason:"units"});
  const repicked=[...ids];
  expect(preview.isCurrent({...live,drawing:{...live.drawing,curveIds:repicked},selection:{...selection,ownerIds:repicked}})).toBe(false);
  const replacement=structuredClone(profile);
  expect(preview.isCurrent({...live,selection:{...selection,contour:{...selection.contour,source:replacement}}})).toBe(false);
  // The manual binder added no history. A real Undo of the null import
  // marker expires the adopted source, even if the bytes would reopen identically.
  expect(stamp()).toEqual(adoptedStamp);
  expect(history.undo(()=>null,()=>{})).toBe(true);
  expect(adopted.reader.currentScope()).toBeNull();
  expect(preview.isCurrent({...live,sheetSourceScope:adopted.reader.currentScope(),sessionMarker:stamp().marker})).toBe(false);
  expect(report.effects).toEqual({documentWrites:0,historyWrites:0,editableObjects:0,commands:[]});
});
