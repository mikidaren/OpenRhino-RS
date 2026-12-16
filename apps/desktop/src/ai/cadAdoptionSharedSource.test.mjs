import {expect,it,vi} from "vitest";
import {readFileSync} from "node:fs";
import {createImportedDrawingSheetSession} from "./importedDrawingSheetSession";
import {projectPairedDrawingSheet} from "./projectPairedDrawingSheet";
import {readPairedDrawing} from "./paired-drawing-evidence/read-paired-drawing.mjs";
import {parseDxfText,cadDocumentToScene} from "../cad/tomoCad";
import {allocateCadIds} from "../cad/allocateCadIds";
import {captureCadDrawingBatch} from "../app/aiDrawingEvidence";
import {DocumentStore} from "../app/documentStore";

const bytes=readFileSync(new URL("../../../../section-plus-unpaired-l.dxf",import.meta.url));
const source=()=>new File([bytes],"identical-name.dxf");

it("only the successfully adopted DXF source links its sheet with the certified post-commit batch",async()=>{
  const store=new DocumentStore(),graph={},capture=()=>null;
  const analyze=vi.fn(async (data,signal)=>{
    const report=await readPairedDrawing(data,signal);
    return report?projectPairedDrawingSheet(report):null;
  });
  const gate=createImportedDrawingSheetSession(()=>({session:store.session,revision:store.revision,marker:store.marker,graph}),analyze);
  const stop=store.subscribe(gate.expireOnDocumentChange);
  try{
    async function arm(file){
      // Same ingest ordering as openCadFile / publishCadImport: parse the
      // real File, claim it, convert and arm just before the single commit.
      const doc=parseDxfText(await file.text());
      const ticket=gate.begin(file);
      const res=allocateCadIds(cadDocumentToScene(doc,{}),store.getSnapshot().sceneCurves.map(c=>c.id));
      const activate=gate.prepareAdoption(ticket);
      const captureBatch=()=>captureCadDrawingBatch(store.session,file.name,doc,{},res);
      return {activate,captureBatch,res};
    }
    function complete(f){
      const before=store.revision;
      expect(store.commit({sceneCurves:[...store.getSnapshot().sceneCurves,...f.res.curves]},capture,()=>{})).toBe(true);
      const batch=gate.captureAdoptedCadBatch(f.activate,f.captureBatch);
      expect(store.revision).toBe(before+1);
      return batch;
    }

    const file=source(),first=await arm(file),firstBatch=complete(first);
    expect(firstBatch.units).toBe("declared");
    expect(firstBatch.profiles.size).toBeGreaterThan(0);
    const firstScope=gate.reader.currentScope();
    expect(firstScope).toBeTruthy();
    expect(gate.scopeForCadBatch(firstBatch)).toBe(firstScope);
    expect(gate.scopeForCadBatch({...firstBatch})).toBeNull(); // structure is not identity
    expect(analyze).not.toHaveBeenCalled();
    expect((await gate.reader.read(firstScope)).height.kind).toBe("supported");

    const second=await arm(source()); // byte-identical different File, same displayed name
    expect(gate.scopeForCadBatch(firstBatch)).toBeNull();
    expect(await gate.reader.read(firstScope)).toBeNull();
    const secondBatch=complete(second),secondScope=gate.reader.currentScope();
    expect(secondScope).toBeTruthy();expect(secondScope).not.toBe(firstScope);
    expect(gate.scopeForCadBatch(secondBatch)).toBe(secondScope);
    expect(gate.scopeForCadBatch(firstBatch)).toBeNull();
    const replayed=gate.captureAdoptedCadBatch(first.activate,first.captureBatch);
    expect(replayed).not.toBeNull();
    expect(gate.scopeForCadBatch(replayed)).toBeNull();
    expect(gate.scopeForCadBatch(firstBatch)).toBeNull();

    expect(store.undo(capture,()=>{})).toBe(true);
    expect(gate.reader.currentScope()).toBeNull();
    expect(gate.scopeForCadBatch(secondBatch)).toBeNull();
    expect(await gate.reader.read(secondScope)).toBeNull();
    expect(JSON.stringify(secondBatch)).not.toMatch(/sourceScope|sheetScope|token/);
    const raw=new TextDecoder().decode(bytes);
    const unstamped=raw.replace(/(\$INSUNITS\r?\n\s*70\r?\n)4(?=\r?\n)/,(_,prefix)=>prefix+"0");
    expect(unstamped).not.toBe(raw);
    const unknown=complete(await arm(new File([unstamped],file.name)));
    expect(gate.reader.currentScope()).toBeTruthy();
    expect(unknown.units).toBe("unverified");
    expect(gate.scopeForCadBatch(unknown)).toBeNull();
  }finally{stop();}
});
