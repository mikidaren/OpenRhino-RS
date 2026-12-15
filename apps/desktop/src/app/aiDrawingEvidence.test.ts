import {expect,it,vi} from "vitest";
import {allocateCadIds} from "../cad/allocateCadIds";
import {cadDocumentToScene,parseDxfText,type CadImportOptions} from "../cad/tomoCad";
import {DocumentStore} from "./documentStore";
import {captureCadDrawingBatch,prepareDrawingExtrusion} from "./aiDrawingEvidence";
import type {TriMeshData} from "../types/blueprint";

const rectangle=[[0,0],[6000,0],[6000,4000],[0,4000]];
function dxf(points=rectangle,units=4,duplicate=false){
  const entity=[0,"LWPOLYLINE",5,"1A",8,"Plan",90,points.length,70,1,...points.flatMap(([x,y])=>[10,x,20,y])];
  return [0,"SECTION",2,"HEADER",9,"$INSUNITS",70,units,0,"ENDSEC",0,"SECTION",2,"ENTITIES",
    ...entity,...(duplicate?entity:[]),0,"ENDSEC",0,"EOF"].join("\n");
}
function fixture(options:CadImportOptions={},text=dxf()){
  const doc=parseDxfText(text);
  const result=allocateCadIds(cadDocumentToScene(doc,options),["cad-crv-00001"]);
  const store=new DocumentStore<null>();
  store.commit({sceneCurves:result.curves},()=>null,()=>{},"update");
  const batch=captureCadDrawingBatch(store.session,"floor.dxf",doc,options,result);
  const state={batch,curveIds:[result.curves[0]!.id!],unavailable:new Set<string>()};
  const read=()=>({...state,session:store.session,revision:store.revision,sceneCurves:store.getSnapshot().sceneCurves});
  const publish=vi.fn((mesh:TriMeshData)=>store.commit({sceneMeshes:[{...mesh,id:"new-extrusion"}]},()=>null,()=>{}));
  return {doc,store,state,result,read,publish,prepare:(height:string)=>prepareDrawingExtrusion(height,read,publish)};
}

it("links an allocated scene ID to verified source record and clarifies missing height without writing",()=>{
  const {prepare,publish,store}=fixture();
  const result=prepare("");
  expect(result).toEqual({kind:"height",evidence:{file:"floor.dxf",sourceRecord:1,entityId:"cad-crv-00001-2",
    layer:"Plan",declaredUnit:"Millimeters",metreScale:0.001,originOffsetMetres:[0,0,0]}});
  expect(prepare("3").kind).toBe("height");
  expect(prepare("-3 m").kind).toBe("height");
  expect(publish).not.toHaveBeenCalled();
  expect(store.hasHistory).toBe(false);
});

it("uses an explicit operator height, produces a closed neutral candidate, publishes once and undoes it as a whole",()=>{
  const {prepare,store,publish,result}=fixture();
  const revision=store.revision;
  const plan=prepare("3000 mm");
  if(plan.kind!=="ready") throw Error(plan.kind);
  expect(plan).toMatchObject({heightMetres:3,heightInput:"3000 mm"});
  expect(plan.area).toBeCloseTo(24);
  expect(plan.volume).toBeCloseTo(72);
  expect(store.getSnapshot().sceneMeshes).toEqual([]);
  expect(store.revision).toBe(revision);
  expect(plan.confirm()).toBe(true);
  expect(plan.confirm()).toBe(false);
  expect(publish).toHaveBeenCalledTimes(1);
  expect(store.getSnapshot().sceneMeshes[0]).toMatchObject({id:"new-extrusion",layer:"Plan",name:"CAD profile extrusion"});
  expect(store.getSnapshot().sceneCurves).toBe(result.curves);
  expect(store.undo(()=>null,()=>{})).toBe(true);
  expect(store.getSnapshot().sceneMeshes).toEqual([]);
  expect(store.getSnapshot().sceneCurves).toEqual(result.curves);
  expect(store.undo(()=>null,()=>{})).toBe(false);
  expect(prepare("3m")).toEqual({kind:"blocked",reason:"source"}); // Undo cloned the source.
});

it("records the real recentering offset but refuses an uncalibrated manual import scale",()=>{
  const {prepare}=fixture({centerToOrigin:true});
  const preview=prepare("3m");
  expect(preview).toMatchObject({kind:"ready",evidence:{declaredUnit:"Millimeters",metreScale:0.001,originOffsetMetres:[3,2,0]}});
  const {prepare:unverified}=fixture({unitScaleOverride:0.001},dxf(rectangle,0));
  expect(unverified("3m")).toEqual({kind:"blocked",reason:"units"});
});

it("refuses duplicate or ambiguous records and disallows unknown units without an explicit import scale",()=>{
  const {prepare}=fixture({},dxf(rectangle,4,true));
  expect(prepare("3m")).toEqual({kind:"blocked",reason:"source"});
  const {doc,result,store}=fixture();
  expect(captureCadDrawingBatch(store.session,"floor.dxf",{...doc,insunits:0,unitLabel:"Unitless"},{},result)?.units).toBe("unverified");
  expect(captureCadDrawingBatch(store.session,"floor.dwg",doc,{},result)).toBeNull();
  expect(captureCadDrawingBatch(store.session,"floor.dxf",{...doc,entityBreakdown:{...doc.entityBreakdown,INSERT:1}},{},result)).toBeNull();
});

it("refuses a self-crossing profile before issuing a confirmation",()=>{
  const {prepare,publish}=fixture({},dxf([[0,0],[6000,4000],[0,4000],[6000,0]]));
  expect(prepare("3m")).toEqual({kind:"blocked",reason:"geometry"});
  expect(publish).not.toHaveBeenCalled();
});

it.each(["missing","multiple","changed-source","lock","replacement","re-import","same-ID repick","cancel"])(
  "never confirms an invalid or stale imported contour (%s)",reason=>{
    const {state,store,prepare,publish,result}=fixture();
    if(reason==="missing" || reason==="multiple"){
      state.curveIds=reason==="missing" ? [] : [state.curveIds[0]!,"extra"];
      expect(prepare("3m")).toEqual({kind:"blocked",reason:"selection"});
    } else {
      const plan=prepare("3m");
      if(plan.kind!=="ready") throw Error(plan.kind);
      if(reason==="changed-source") result.curves[0]!.points[0]!.x+=1;
      if(reason==="lock") state.unavailable.add(state.curveIds[0]!);
      if(reason==="replacement") store.commit({exactRegistry:null,sceneCurves:result.curves,sceneMeshes:[]},()=>null,()=>{},"replace");
      if(reason==="re-import") state.batch=null;
      if(reason==="same-ID repick") state.curveIds=[...state.curveIds];
      if(reason==="cancel") plan.cancel();
      expect(plan.confirm()).toBe(false);
      expect(plan.confirm()).toBe(false);
    }
    expect(publish).not.toHaveBeenCalled();
    expect(store.getSnapshot().sceneMeshes).toEqual([]);
  },
);
