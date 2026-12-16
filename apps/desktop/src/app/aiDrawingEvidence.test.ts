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
  const publish=vi.fn((meshes:TriMeshData[])=>store.commit({sceneMeshes:meshes.map(mesh=>({...mesh,id:"new-extrusion"}))},()=>null,()=>{}));
  return {doc,store,state,result,read,publish,prepare:(height:string)=>prepareDrawingExtrusion(height,read,publish,"reference")};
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
  expect(store.getSnapshot().sceneMeshes[0]).toMatchObject({id:"new-extrusion",layer:"Plan",name:"CAD reference extrusion - unverified height"});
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

function lineDxf(second=true,extra:number[]|Array<string|number>=[],units=4){
  const edge=(x:number,y:number,u:number,v:number,layer="Lines",z=0)=>
    [0,"LINE",8,layer,10,x,20,y,30,z,11,u,21,v,31,z];
  const ring=(x:number)=>[...edge(x,0,x+6000,0),...edge(x+6000,0,x+6000,4000),
    ...edge(x+6000,4000,x,4000),...edge(x,4000,x,0)];
  return [0,"SECTION",2,"HEADER",9,"$INSUNITS",70,units,0,"ENDSEC",0,"SECTION",2,"ENTITIES",
    ...ring(0),...(second?ring(8000):[]),...extra,0,"ENDSEC",0,"EOF"].join("\n");
}

it("offers no default loop; one selected source edge or one complete edge set identifies exactly one candidate",()=>{
  const {prepare,state,result,store,publish}=fixture({},lineDxf());
  const ids=result.curves.map(c=>c.id!);
  for(const selection of [[],ids,[ids[0]!,ids[4]!],[ids[0]!,ids[1]!]]){
    state.curveIds=selection;
    expect(prepare("3m")).toEqual({kind:"blocked",reason:"selection",loopCount:2});
  }
  state.curveIds=[ids[1]!];
  const fromEdge=prepare("3m");
  expect(fromEdge).toMatchObject({kind:"ready",evidence:{lineRecords:expect.arrayContaining([
    {entityId:ids[0],sourceRecord:1},{entityId:ids[1],sourceRecord:2},
    {entityId:ids[2],sourceRecord:3},{entityId:ids[3],sourceRecord:4},
  ])}});
  state.curveIds=ids.slice(4).reverse();
  if(fromEdge.kind!=="ready") throw Error(fromEdge.kind);
  expect(fromEdge.confirm()).toBe(false);
  expect(publish).not.toHaveBeenCalled();
  const full=prepare("3000mm");
  if(full.kind!=="ready") throw Error(full.kind);
  expect(full.area).toBeCloseTo(24);
  expect(full.volume).toBeCloseTo(72);
  expect(full.confirm()).toBe(true);
  expect(full.confirm()).toBe(false);
  expect(store.getSnapshot().sceneMeshes[0]?.positions.every(p=>p[0]>=8)).toBe(true);
  expect(store.getSnapshot().sceneCurves).toBe(result.curves);
  expect(store.undo(()=>null,()=>{})).toBe(true);
  expect(store.getSnapshot().sceneMeshes).toEqual([]);
});

it("invalidates the proof when another edge of the certified loop is locked or replaced",()=>{
  const {prepare,state,result,publish}=fixture({},lineDxf(false));
  const plan=prepare("3 m");
  if(plan.kind!=="ready") throw Error(plan.kind);
  state.unavailable.add(result.curves[2]!.id!);
  expect(plan.confirm()).toBe(false);
  expect(prepare("3 m")).toEqual({kind:"blocked",reason:"source"});
  expect(publish).not.toHaveBeenCalled();
});

it("does not repair a branching loop, cross layers, or accept an unverified scale",()=>{
  const branch=[0,"LINE",8,"Lines",10,0,20,0,11,1000,21,-1000];
  expect(fixture({},lineDxf(false,branch)).prepare("3m")).toEqual({kind:"blocked",reason:"source"});
  expect(fixture({},lineDxf(false).replace("8\nLines\n10\n0\n20\n0","8\nDifferent\n10\n0\n20\n0")).prepare("3m"))
    .toEqual({kind:"blocked",reason:"source"});
  expect(fixture({},lineDxf(false,branch).replace("8\nLines\n10\n0\n20\n0","8\nlines\n10\n0\n20\n0")).prepare("3m"))
    .toEqual({kind:"blocked",reason:"source"});
  expect(fixture({unitScaleOverride:0.001},lineDxf(false,[],0)).prepare("3m")).toEqual({kind:"blocked",reason:"units"});
});

type Footprint={x:number;y?:number;z?:number;layer?:string;points?:number[][]};
function multiple(profiles:Footprint[],options:CadImportOptions={}) {
  const entities=profiles.flatMap(({x,y=0,z=3200,layer="Columns",points=rectangle},i)=>[
    0,"LWPOLYLINE",5,(i+1).toString(16),8,layer,90,points.length,70,1,38,z,
    ...points.flatMap(([u,v])=>[10,x+u,20,y+v])]);
  const text=[0,"SECTION",2,"HEADER",9,"$INSUNITS",70,4,0,"ENDSEC",0,"SECTION",2,"ENTITIES",
    ...entities,0,"ENDSEC",0,"EOF"].join("\n");
  const f=fixture(options,text);
  f.state.curveIds=f.result.curves.map(c=>c.id!);
  const write=vi.fn((meshes:TriMeshData[])=>f.store.commit({
    sceneMeshes:meshes.map((mesh,i)=>({...mesh,id:"new-"+i}))},()=>null,()=>{}));
  return {...f,write,plan:(s:string)=>prepareDrawingExtrusion(s,f.read,write,"reference")};
}

it("previews all same-level profiles, writes once and undoes everything without changing source curves",()=>{
  const {plan,write,store,result}=multiple([{x:0},{x:7000},{x:0,y:6000}]);
  expect(plan("")).toMatchObject({kind:"height",sources:[{sourceRecord:1},{sourceRecord:2},{sourceRecord:3}]});
  const p=plan("3m");
  expect(p).toMatchObject({kind:"ready",baseZ:3.2,area:expect.closeTo(72,7),volume:expect.closeTo(216,7)});
  if(p.kind!=="ready") throw Error(p.kind);
  expect(write).not.toHaveBeenCalled();
  expect(p.confirm()).toBe(true);
  expect(p.confirm()).toBe(false);
  expect(write).toHaveBeenCalledTimes(1);
  expect(store.getSnapshot().sceneMeshes).toHaveLength(3);
  expect(store.getSnapshot().sceneCurves).toBe(result.curves);
  expect(store.undo(()=>null,()=>{})).toBe(true);
  expect(store.getSnapshot().sceneMeshes).toHaveLength(0);
  expect(store.getSnapshot().sceneCurves).toEqual(result.curves);
});

it.each(["lock","change","repick","cancel"])("invalidates the whole multi-profile preview on %s",reason=>{
  const {plan,result,state,write}=multiple([{x:0},{x:7000}]);
  const p=plan("2m");
  if(p.kind!=="ready") throw Error(p.kind);
  if(reason==="lock") state.unavailable.add(result.curves[1]!.id!);
  if(reason==="change") result.curves[1]!.points[0]!.x++;
  if(reason==="repick") state.curveIds=[...state.curveIds];
  if(reason==="cancel") p.cancel();
  expect(p.confirm()).toBe(false);
  expect(write).not.toHaveBeenCalled();
});

it("never fills holes or silently publishes a subset of differently sourced outlines",()=>{
  for(const second of [{x:7000,layer:"Other"},{x:7000,z:4200},{x:6000},{x:3000},
    {x:500,y:500,points:[[0,0],[1000,0],[0,1000]]},
    {x:7000,points:[[0,0],[6000,4000],[0,4000],[6000,0]]}]){
    const {plan,write}=multiple([{x:0},second]);
    expect(plan("3m").kind).toBe("blocked");
    expect(write).not.toHaveBeenCalled();
  }
  expect(multiple([{x:0},{x:7000}],{unitScaleOverride:.001}).plan("3m"))
    .toEqual({kind:"blocked",reason:"units"});
});

it("makes the whole generated group selectable in the native SelGroup command",async()=>{
  const {drawingGroupName}=await import("./aiDrawingEvidence");
  expect(drawingGroupName("L01 Columns",["ref_cad_l01_columns","REF_CAD_L01_Columns_2"])).toBe("REF_CAD_L01_Columns_3");
  expect(drawingGroupName("2F·柱 网",[])).toBe("REF_CAD_2F_柱_网");
});

it("never promotes a height from CAD or manual entry to construction authority; prototype is explicit",()=>{
  const {read,publish}=fixture();
  expect(prepareDrawingExtrusion("3000 mm",read,publish)).toEqual({kind:"blocked",reason:"component-bounds"});
  expect(publish).not.toHaveBeenCalled();
  const p=prepareDrawingExtrusion("3000 mm",read,publish,"reference");
  expect(p).toMatchObject({kind:"ready",extentKind:"reference-only"});
  if(p.kind!=="ready") throw Error(p.kind);
  expect(p.confirm()).toBe(true);
  expect(publish.mock.calls[0]![0][0]?.name).toBe("CAD reference extrusion - unverified height");
});
