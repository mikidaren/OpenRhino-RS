import {expect,it} from "vitest";
import {readFileSync,writeFileSync} from "node:fs";
import {cadDocumentToScene,lookupDimension,parseDxfText} from "../cad/tomoCad";
import {allocateCadIds} from "../cad/allocateCadIds";
import {captureCadDrawingBatch} from "../app/aiDrawingEvidence";
import {firstSheetQuestion} from "./drawingSheetReadout";
import {projectPairedDrawingSheet} from "./projectPairedDrawingSheet";
import {readPairedDrawing} from "./paired-drawing-evidence/read-paired-drawing.mjs";

const dir=new URL("../../../../",import.meta.url);
const input=readFileSync(new URL("section-plus-unpaired-l.dxf",dir),"utf8");
const read=(text)=>readPairedDrawing(new TextEncoder().encode(text).buffer,new AbortController().signal);
const cad=(text)=>{
  const doc=parseDxfText(text), scene=allocateCadIds(cadDocumentToScene(doc,{}),[]);
  return {batch:captureCadDrawingBatch({},"synthetic.dxf",doc,{},scene),
    selected:scene.curves.find(c=>c.layer==="PICK-EDITABLE-L")};
};

it("reads a genuine 3.2 m section dimension but never attributes it to an unpaired editable L",async()=>{
  const report=await read(input);
  if(!report) throw Error("no real paired-sheet readout");
  const sheet=projectPairedDrawingSheet(report), section=report.section;
  expect(firstSheetQuestion(sheet)).toBeNull();
  if(!section || sheet.height.kind!=="supported" || sheet.units.kind!=="supported") throw Error("unverified section");
  expect(section.id).toBe("section:A-A");
  expect(section.levels.map(x=>x.id)).toEqual(["A:L01","A:L02"]);
  const witness=section.levels[1].witnesses.find(r=>r.handle==="E040");
  expect(witness?.ordinal).toBeGreaterThan(0);
  const dim=lookupDimension(input,"synthetic-v1","E040");
  const dy=Math.abs(Number(dim.wcs14[1])-Number(dim.wcs13[1]));
  expect(dy*sheet.units.value.metresPerSourceUnit).toBeCloseTo(3.2);
  expect(sheet.height.value).toEqual({verticalId:"section:A-A",baseMetres:0,topMetres:3.2,datumIds:["A:L01","A:L02"]});
  expect(sheet.height.witnesses.some(x=>x.ref.endsWith("E040"))).toBe(true);
  const {batch,selected}=cad(input);
  expect(selected?.closed).toBe(true);
  const proof=batch?.profiles.get(selected.id);
  expect(proof?.curve).toBe(selected);
  expect(proof?.evidence.metreScale).toBe(.001);
  expect(report.views.filter(v=>v.kind==="plan").flatMap(v=>v.outline).map(r=>r.handle)).not.toContain("F001");
  expect(input).toContain("WALL_HEIGHT");expect(input).toContain("TANGENT");
  expect(JSON.stringify(sheet.height)).not.toMatch(/9000|6000|F001/);
  expect(report.effects).toEqual({documentWrites:0,historyWrites:0,editableObjects:0,commands:[]});

  const unknown=input.replace(/(\$INSUNITS\r?\n\s*70\r?\n)4(?=\r?\n)/,(_,prefix)=>prefix+"0");
  expect(unknown).not.toBe(input);
  expect(cad(unknown).batch?.units).toBe("unverified");
  const missing=input.replace(/(\r?\n)L02 DATUM \+3\.200 m(?=\r?\n)/,"$1L02 DATUM ?");
  expect(missing).not.toBe(input);
  const changed=await read(missing);
  if(!changed) throw Error("other evidence should remain readable");
  const missingReadout=projectPairedDrawingSheet(changed);
  expect(changed.section?.question).toMatchObject({code:"missingDatum",datumId:"A:L02"});
  expect(missingReadout.height).toMatchObject({kind:"missing",reason:"missingDatum",datumId:"A:L02"});
  expect(firstSheetQuestion(missingReadout)).toBe("height");
  const contradicted=input.replace(/(\r?\n)L02 DATUM \+3\.200 m(?=\r?\n)/,"$1L02 DATUM +3.600 m");
  expect(contradicted).not.toBe(input);
  const conflict=await read(contradicted);
  if(!conflict) throw Error("conflicting section should still expose evidence");
  expect(conflict.section?.question?.code).toBe("section-datum-conflict");
  expect(firstSheetQuestion(projectPairedDrawingSheet(conflict))).toBe("height-conflict");

  writeFileSync(new URL("summary.json",dir),JSON.stringify({
    section:section.id,dimension:witness,sectionHeightMetres:3.2,selectedEditableHandle:"F001",
    selectedProfileId:selected.id,selectedSourceRecord:proof.evidence.sourceRecord,
    selectedHeight:"not-associated",unknownUnitsDecision:"unverified",missingTopDecision:firstSheetQuestion(missingReadout),
    missingTopCause:changed.section?.question?.code,missingDatumId:changed.section?.question?.datumId,
    anyWriteRights:false},null,2)+"\n");
});
