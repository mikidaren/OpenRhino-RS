import {expect,it} from "vitest";
import {readFileSync} from "node:fs";
import {createImportedDrawingSheetSession} from "./importedDrawingSheetSession";
import {projectPairedDrawingSheet} from "./projectPairedDrawingSheet";
import {readPairedDrawing} from "./paired-drawing-evidence/read-paired-drawing.mjs";
import {parseDxfText,cadDocumentToScene} from "../cad/tomoCad";
import {allocateCadIds} from "../cad/allocateCadIds";
import {captureCadDrawingBatch,loadCadSectionLink,readCadDrawingScope} from "../app/aiDrawingEvidence";
import {DocumentStore} from "../app/documentStore";

const bytes=readFileSync(new URL("../../../../section-plus-unpaired-l.dxf",import.meta.url));
const choice={sectionId:"section:A-A",lowerDatumId:"A:L01",upperDatumId:"A:L02"};

function setup(){
  const store=new DocumentStore(),graph={},snapshot=()=>null;
  let pause=null,reads=0,batch=null,selection=null;
  const gate=createImportedDrawingSheetSession(()=>({session:store.session,revision:store.revision,marker:store.marker,graph}),async(data,signal)=>{
    reads++;
    const report=await readPairedDrawing(data,signal);
    expect(report?.effects).toEqual({documentWrites:0,historyWrites:0,editableObjects:0,commands:[]});
    if(pause) await pause();
    return report?projectPairedDrawingSheet(report):null;
  });
  store.subscribe(gate.expireOnDocumentChange);
  function pick(curve){const ids=curve?[curve.id]:[];selection={ids,curve};}
  async function adopt(file=new File([bytes],"same.dxf")){
    const ticket=gate.begin(file), doc=parseDxfText(await file.text());
    const initial=store.getSnapshot().sceneCurves;
    const scene=allocateCadIds(cadDocumentToScene(doc,{}),initial.map(c=>c.id));
    const activate=gate.prepareAdoption(ticket);
    expect(store.commit({sceneCurves:[...initial,...scene.curves]},snapshot,()=>{})).toBe(true);
    batch=gate.captureAdoptedCadBatch(activate,()=>captureCadDrawingBatch(store.session,file.name,doc,{},scene));
    pick(scene.curves.find(c=>c.layer==="PICK-EDITABLE-L"));
    return selection.curve;
  }
  return {store,adopt,pick,get reads(){return reads;},
    defer(promise){
      return new Promise(started=>{pause=()=>{started();return promise;};});
    },undo(){return store.undo(snapshot,()=>{});},
    load(){
      const current=(value)=>({current:value});
      return loadCadSectionLink(gate,store,()=>readCadDrawingScope(store,{
        aiCadBatch:current(batch),selectedCurveIdsRef:current(selection?.ids??[]),
        sceneCurvesRef:current(store.getSnapshot().sceneCurves),layersRef:current([]),
        groupsRef:current([]),blockInstancesRef:current([]),historyLinksRef:current(new Map()),
        hiddenCurveIdsRef:current([]),lockedCurveIdsRef:current([]),
      },[]),()=>{
        const {session,revision}=store,curve=selection?.curve;
        return {session,revision,ownerIds:[...(selection?.ids??[])],
          contour:curve?{source:curve,writable:true,standalone:true}:null};
      });
    },
  };
}

it("keeps the 3.2 m span advisory until the user explicitly links the live editable L and A-A datums",async()=>{
  const h=setup(),profile=await h.adopt(),revision=h.store.revision,before=h.store.getSnapshot();
  const vm=await h.load();
  expect(vm.view()).toMatchObject({kind:"requires-selection",options:[choice],message:expect.stringMatching(/未自动推断/)});
  expect(vm.view()).not.toHaveProperty("sectionSpanMetres");
  expect(vm.choose({...choice,profileId:profile.id,upperDatumId:"B:L02"})).toBe(false);
  expect(vm.choose({...choice,profileId:profile.id})).toBe(true);
  const view=vm.view();
  expect(view).toMatchObject({kind:"linked-read-only",sectionSpanMetres:3.2,profileId:profile.id,message:expect.stringMatching(/不是模型基准/)});
  expect(view.witnesses).toContainEqual(expect.objectContaining({ref:"#61 · E040"}));
  for(const field of ["run","confirm","acknowledge","commit","request","scope","placement"]) {
    expect(vm).not.toHaveProperty(field);expect(view).not.toHaveProperty(field);
  }
  expect(h.store.revision).toBe(revision);
  expect(h.store.getSnapshot()).toBe(before);
  expect(h.undo()).toBe(true);
  expect(vm.view()).toMatchObject({kind:"expired"});
  expect(vm.choose({...choice,profileId:profile.id})).toBe(false);
});

it("invalidates an old local result on re-pick, replaced curve, and byte-identical reimport",async()=>{
  const h=setup(),first=await h.adopt();
  let old=await h.load();
  h.pick(first);
  expect(old.view()).toMatchObject({kind:"expired"});
  old=await h.load();
  h.pick(structuredClone(first));
  expect(old.view()).toMatchObject({kind:"expired"});
  const denied=await h.load();
  expect(denied.view()).toMatchObject({kind:"unavailable"});
  expect(h.reads).toBe(2); // forged profile never loads the sheet
  h.pick(first);old=await h.load();
  await h.adopt();
  expect(old.view()).toMatchObject({kind:"expired"});
  expect((await h.load()).view()).toMatchObject({kind:"requires-selection"});
});

it("cannot surface a late readout after the selected source changes during a local read",async()=>{
  const h=setup(),original=await h.adopt();
  let release;
  const started=h.defer(new Promise(done=>{release=done;}));
  const reading=h.load();
  await started;
  h.pick(original);
  release();
  expect((await reading).view()).toMatchObject({kind:"expired"});
});
