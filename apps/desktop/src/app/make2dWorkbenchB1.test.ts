import {describe,expect,it} from "vitest";
import {PerspectiveCamera,OrthographicCamera,Vector3} from "three";
import {parseDrawingCommand,collectDrawingScope,captureDrawingCamera,captureDrawingSection} from "./make2dWorkbenchB1";
import type {createExactInteractionSelectionV2} from "./exactInteractionSelectionV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
import type {PaneState} from "../viewport/cameraController";

describe("native architectural drawing requests",()=>{
  it("keeps a five-unit sheet independent from working metres",()=>{
    for(const unit of ["m","mm","cm","in","ft"] as const){
      const p=parseDrawingCommand("Make2D","4view Scale=1:100 Hidden=Yes",unit);
      expect(p).toMatchObject({view:"4view",unit,scaleDenominator:100,includeHidden:true,output:"drawing"});
    }
  });
  it("supports explicit exports, preset abbreviations and real section coordinates",()=>{
    expect(parseDrawingCommand("Make2DDXF","Iso Unit=ft Section=0,0,1200:0,0,1","mm")).toMatchObject({
      unit:"ft",view:"isometric",output:"dxf",section:{origin:[0,0,1.2],normal:[0,0,1]}});
    expect(parseDrawingCommand("ExportPDF","","mm")).toMatchObject({view:"top",output:"pdf",scaleDenominator:100,wholeDocument:true});
    expect(parseDrawingCommand("ExportPDF","View=Front Scale=1:50 SourceLayers=Yes","mm")).toMatchObject({view:"front",output:"pdf",scaleDenominator:50,keepSourceLayers:true});
    expect(parseDrawingCommand("Make2D","View=Top Format=PDF","m")).toMatchObject({view:"top",output:"pdf"});
    expect(parseDrawingCommand("Make2D","View=Front Format=SVG","m")).toMatchObject({view:"front",output:"svg"});
    expect(parseDrawingCommand("Make2D","","cm")).toMatchObject({view:"current",output:"drawing",unit:"cm"});
  });
  it("reads the current pane camera including optical roll and perspective zoom",()=>{
    const camera=new PerspectiveCamera(60,1.3,0.1,120);
    camera.position.set(5,3,8);const target=new Vector3(1,2,0);camera.lookAt(target);camera.rotateZ(0.3);camera.zoom=1.5;camera.updateMatrixWorld(true);
    const pane={preset:"perspective",camera,target} as PaneState;
    const live=captureDrawingCamera("current",()=>pane);
    expect(live?.eye).toEqual([5,3,8]);expect(live?.target).toEqual([1,2,0]);expect(live?.fovYDegrees).toBeCloseTo(camera.getEffectiveFOV());
    expect(live?.up).toEqual(new Vector3(0,1,0).applyQuaternion(camera.quaternion).toArray());
    const ortho={...pane,camera:new OrthographicCamera(-5,5,5,-5,0.5,120)};
    expect(captureDrawingCamera("current",()=>ortho)?.projection).toBe("parallel");
    expect(captureDrawingCamera("4view",p=>p==="perspective"?pane:undefined)?.projection).toBe("perspective");
  });
  it("passes mixed picks once, including valid bodies, curves, a point and block IDs",()=>{
    const lease={documentId:"A",revision:1},view:KernelReadProjectionV2={...lease,caches:[],unavailable:[],undoDepth:1,redoDepth:0};
    const wall={...lease,bodyId:"wall",kind:"face" as const,id:"south"};
    const snapshot:ReturnType<ReturnType<typeof createExactInteractionSelectionV2>["get"]>={view,group:{
      bodies:[wall,wall],curves:[{...lease,kind:"curve",entityId:"rail"}],points:[{...lease,kind:"point",entityId:"datum"}]}};
    expect(collectDrawingScope(snapshot,view,["window-block"])).toEqual({ids:["wall","rail","datum","window-block"]});
    expect(collectDrawingScope({...snapshot,drawingOccurrences:["window-block","door-block"]},view,[])).toEqual({ids:["wall","rail","datum","window-block","door-block"]});
    expect(collectDrawingScope({view,drawingOccurrences:["door-block"]},view,[])).toEqual({ids:["door-block"]});
    expect(collectDrawingScope({},view,[])).toBeUndefined();
    expect(collectDrawingScope(snapshot,{...view,documentId:"B"},[])).toEqual({ids:[]});
  });
  it("retains both bodies from a compressed pair of selected native faces",()=>{
    const lease={documentId:"A",revision:1},view:KernelReadProjectionV2={...lease,caches:[],unavailable:[],undoDepth:1,redoDepth:0};
    const north={...lease,bodyId:"wall",kind:"face" as const,id:"north"};
    const roof={...lease,bodyId:"roof",kind:"face" as const,id:"top"};
    expect(collectDrawingScope({view,body:{intent:"subObject",pick:roof,previous:north}},view,[])).toEqual({ids:["roof","wall"]});
    expect(collectDrawingScope({view,body:{intent:"subObject",pick:{...north,id:"south"},previous:north}},view,[])).toEqual({ids:["wall"]});
  });
  it("includes committed siblings when a grouped window is selected, without adding unrelated layers",()=>{
    const graph:Extract<KernelReadProjectionV2["documentGraph"],{status:"ready"}>={
      status:"ready",unitSystem:4,metresPerUnit:1,sourceOmissions:[],layers:[],groups:[{id:"facade",name:"Facade",members:["a","b"]}],
      materials:[],definitions:[],instances:[],definitionViews:[],
      objects:["window","wall","other"].map((id,i)=>({id:["a","b","c"][i]!,entityId:id,name:id,owner:{kind:"model"},layer:"layer",material:null,material_source:"layer",mode:"normal"})),
    };
    const view:KernelReadProjectionV2={documentId:"habitat",revision:2,caches:[],unavailable:[],undoDepth:1,redoDepth:0,documentGraph:graph};
    expect(collectDrawingScope({view,curve:{documentId:view.documentId,revision:view.revision,kind:"curve",entityId:"window"}},view,["manual-group"])).toEqual({ids:["window","wall","manual-group"]});
  });
  it("reads active cut planes in native metres with the selected sign",()=>{
    expect(captureDrawingSection({enabled:true,axis:"z",position:1.2,flip:true},[])).toEqual({origin:[0,0,1.2],normal:[0,0,-1]});
    expect(captureDrawingSection({enabled:false,axis:"x",position:0},[])).toBeUndefined();
  });
});
