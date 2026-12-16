import { describe,expect,it,vi } from "vitest";
import { createImportedDrawingSheetSession } from "./importedDrawingSheetSession";
import type { DrawingDocumentStamp, DrawingSheetFile } from "./importedDrawingSheetSession";
import { loadSheetPreview } from "./drawingSheetReadout";
import type {DrawingSheetReadout} from "./drawingSheetReadout";

const synthetic:DrawingSheetReadout={regions:[],units:{kind:"missing"},pairing:{kind:"missing"},height:{kind:"missing"}};
function setup(){
  let stamp:DrawingDocumentStamp={session:{},revision:2,marker:1,graph:{}};
  const analyzer=vi.fn(async()=>synthetic);
  const gate=createImportedDrawingSheetSession(()=>stamp,analyzer);
  return {
    gate, analyzer,
    commit:()=>{stamp={...stamp,marker:stamp.marker+1,revision:stamp.revision+1}; gate.expireOnDocumentChange();},
    replace:()=>{stamp={...stamp,session:{}}; gate.expireOnDocumentChange();},
  };
}
function source(name="drawing.dxf",getBytes=async()=>new ArrayBuffer(12)):DrawingSheetFile{
  return {name,size:12,arrayBuffer:vi.fn(getBytes)};
}
describe("read-only CAD file session",()=>{
  it("successful import only adopts the exact File; no read/analyze before the prompt",async()=>{
    const {gate,analyzer,commit}=setup();
    const file=source();
    const claim=gate.begin(file);
    const activate=gate.prepareAdoption(claim);
    expect(gate.reader.currentScope()).toBeNull();
    commit();
    expect(activate?.()).toBe(true);
    expect(activate?.()).toBe(false);
    expect(file.arrayBuffer).not.toHaveBeenCalled();
    expect(analyzer).not.toHaveBeenCalled();
    expect((await loadSheetPreview(gate.reader)).view()).toMatchObject({kind:"review",question:"regions"});
    expect(file.arrayBuffer).toHaveBeenCalledOnce();
    expect(analyzer).toHaveBeenCalledOnce();
  });
  it("revokes a live File synchronously on a replacement selection, while its read is pending",async()=>{
    const {gate,analyzer,commit}=setup();
    let release!:(value:ArrayBuffer)=>void;
    const file=source("same.dxf",()=>new Promise(resolve=>{release=resolve;}));
    const apply=gate.prepareAdoption(gate.begin(file));
    commit();
    expect(apply?.()).toBe(true);
    const work=loadSheetPreview(gate.reader);
    const replacement=source("same.dxf");
    gate.begin(replacement);
    expect(gate.reader.currentScope()).toBeNull();
    gate.cancelPending(); // read failure/cancel must not resurrect old evidence
    release(new ArrayBuffer(file.size));
    expect((await work).view()).toEqual({kind:"expired"});
    expect(analyzer).not.toHaveBeenCalled();
    expect(replacement.arrayBuffer).not.toHaveBeenCalled();
  });
  it("aborts an already running analyzer and refuses an undo/replace replay",async()=>{
    let doc:DrawingDocumentStamp={session:{},revision:0,marker:0,graph:{}};
    let finish!:(result:DrawingSheetReadout)=>void;
    const analyze=vi.fn((_bytes:ArrayBuffer,_signal:AbortSignal)=>new Promise<DrawingSheetReadout>(resolve=>{finish=resolve;}));
    const gate=createImportedDrawingSheetSession(()=>doc,analyze);
    const apply=gate.prepareAdoption(gate.begin(source()));
    doc={...doc,revision:1,marker:1};
    expect(apply?.()).toBe(true);
    const late=loadSheetPreview(gate.reader);
    await Promise.resolve();
    expect(analyze).toHaveBeenCalledOnce();
    doc={...doc,revision:2,marker:2}; // Undo has new authority even if pre-import output matches.
    gate.expireOnDocumentChange();
    expect(analyze.mock.calls[0]?.[1].aborted).toBe(true);
    finish(synthetic);
    expect((await late).view()).toEqual({kind:"expired"});
    doc={...doc,session:{}};
    expect((await loadSheetPreview(gate.reader)).view()).toEqual({kind:"unavailable"});
  });
  it("does not adopt failed, unrelated, unsupported or canceled imports",()=>{
    for(const kind of ["failed","unrelated","replace","canceled","unsupported"]){
      const {gate,commit,replace}=setup();
      const file=source(kind==="unsupported"?"bogus.dwg":undefined);
      const apply=gate.prepareAdoption(gate.begin(file));
      if(kind==="unrelated"){commit();commit();}
      if(kind==="replace") replace();
      if(kind==="canceled")gate.cancelPending();
      expect(apply?.()??false).toBe(false);
      expect(gate.reader.currentScope()).toBeNull();
      expect(file.arrayBuffer).not.toHaveBeenCalled();
    }
  });
});
