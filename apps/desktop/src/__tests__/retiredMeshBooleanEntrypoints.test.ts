import { NEXT_COMMAND } from "../app/commands/dispatch/routeResult";
import { beforeModelingCommands, refuseLegacyMeshBoolean } from "../app/commands/dispatch/beforeModelingCommands";
import {routeDocumentEdits, type DocumentEditsPorts} from "../app/commands/dispatch/documentEdits";
import {runParsedCommandV2, type RunParsedCommandV2Ports} from "../app/commands/dispatch/runParsedCommandV2";
import {DocumentStore} from "../app/documentStore";
import {createExactAppSessionV2} from "../app/exactAppSessionV2";
import {createExactLineStartGateV2} from "../app/exactLineAppToolV2";
import {createExactInteractionSelectionV2} from "../app/exactInteractionSelectionV2";
import {createWorkbenchFeaturePickerV2} from "../app/workbenchFeaturePickerV2";
import {createExactSurfacePickToolV2} from "../app/exactSurfacePickToolV2";
import {createExactCurveEditPickToolV2} from "../app/exactCurveEditPickToolV2";
import {bindKernelViewportV2} from "../app/kernelViewportV2";
import {bindExactSubobjectEditV2} from "../app/exactSubobjectEditV2";
import {resolveCommandInput} from "../rhino/commands";
import {DEFAULT_RHINO_OPTIONS} from "../rhino/arch";
import {WORLD_TOP_CPLANE} from "../viewport/cplane";
import type {CurveData} from "../types/blueprint";
import {expect,it,vi} from "vitest";
import {BOOLEAN_OPS, DEFAULT_LAYERS} from "../app/constants";
// @ts-expect-error -- Vite ?raw import
import app from "../App.tsx?raw";
// @ts-expect-error -- Vite ?raw import
import helper from "../app/appHelpers.ts?raw";
// @ts-expect-error -- Vite ?raw import
import ingress from "../app/projectIngress.ts?raw";
// @ts-expect-error -- Vite ?raw import
import exchange from "../app/projectExchangeExport.ts?raw";

it("does not publish triangle boolean/Join results from the application command paths",async()=>{
 expect(app.match(/nativeMeshBoolean|MeshCsgEmptyResult|captureBooleanPair|joinMeshes\(/)?.[0]).toBeUndefined();
 expect(helper).not.toContain('import("../core/geometry/meshCsg")');
 for(const name of ["BooleanUnion", "BooleanSplit"]) {
   const effects: string[]=[];
   const handled=await beforeModelingCommands({
    current:()=>true,
     documentAndView:()=>NEXT_COMMAND, layer:async()=>false, plugin:async()=>false,
     refusesMeshBoolean:()=>refuseLegacyMeshBoolean(name,"en-US",(_kind,text)=>effects.push(text)),
     firstCompatibilityPack:async()=>{throw new Error("triangle fallback reached");},
   });
   expect(handled).toBe(true);
   expect(effects).toEqual([name+" requires two exact Rust solids. Meshes were not changed."]);
 }
});
const ref=<T>(current:T)=>({current});
const noop=()=>{};
const point=(x:number)=>({x,y:0,z:0});

it("Join publishes the original curve id and consumes no mixed curve/mesh selection",()=>{
 const line=(id:string,x:number):CurveData=>({id,kind:"Line",name:id,closed:false,layer:"Default",
   color:[61,211,245],points:[point(x),point(x+1)]});
 const a=line("a",0), b=line("b",1), extra=line("other",10);
 const scene=[extra,b,a], selection=ref(["a","b"]);
 const commit=vi.fn<DocumentEditsPorts["commit"]>(()=>true), log=vi.fn();
 const ports:DocumentEditsPorts={
   sceneCurvesRef:ref(scene), selectedCurveIdsRef:selection, selectedMeshIdsRef:ref([]),
   rhinoOptionsRef:ref(DEFAULT_RHINO_OPTIONS), layersRef:ref(DEFAULT_LAYERS), groupEditCtxRef:ref(null),
   hiddenMeshIdsRef:ref([]), hiddenCurveIdsRef:ref([]), sceneMeshesRef:ref([]), deletedMeshIdsRef:ref([]),
   lockedMeshIdsRef:ref([]), lockedCurveIdsRef:ref([]), annotationsRef:ref([]), sceneLightsRef:ref([]),
   selectedLightIdRef:ref(null), selectedAnnotationIdRef:ref(null), groupsRef:ref([]), blocksRef:ref([]), blockInstancesRef:ref([]),
   historyLinksRef:ref(new Map()), setSceneLights:noop, setSelectedLightId:noop, setAnnotations:noop,
   setSelectedAnnotationId:noop, pushHistory:noop, refuseRectangleLegacyEdit:()=>false, doUndo:noop, doRedo:noop,
   resolveSelectedCurves:()=>selection.current.flatMap(id=>scene.filter(curve=>curve.id===id)), commit,log,
 };
 routeDocumentEdits(ports,{name:"Join"});
 expect(commit.mock.calls).toEqual([[{sceneCurves:[extra,{...a,kind:"Polyline",points:[point(0),point(1),point(2)]}],
   selectedCurveIds:["a"]}]]);
 expect(log).toHaveBeenLastCalledWith("result","Join: joined two curves.");
 ports.selectedMeshIdsRef.current=["mesh"];
 routeDocumentEdits(ports,{name:"Join"});
 expect(commit).toHaveBeenCalledOnce();
 expect(log).toHaveBeenLastCalledWith("error","Join: do not mix curves and meshes.");
});

it("exact Boolean dispatch respects current minted selections, and never falls through to legacy geometry",async()=>{
 expect(BOOLEAN_OPS.BooleanUnion).toBe("Union");
 expect(BOOLEAN_OPS.MeshBooleanUnion).toBeUndefined();
 const documentStore:RunParsedCommandV2Ports["documentStore"]=new DocumentStore("m");
 const write=vi.fn(), log=vi.fn(), legacy=vi.fn(async()=>{});
 const display={kind:"body",status:"ready",placement:{origin:point(0),x_axis:point(1),y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}},
   positions:[[0,0,0],[1,0,0],[0,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2],
   edges:[[0,0,0],[1,0,0]],triangleFaceIds:["f"],edgeSegmentIds:["e"]};
 let revision=0;
 const exactV2=createExactAppSessionV2(documentStore,true,()=>({dispose:noop,async send(input){
   const {op,documentId,command}=JSON.parse(input), base_revision=revision;
   if(op==="execute"){revision++;write(command);}
   const views=revision>0 ? [{entityId:"a",display},{entityId:"b",display}] : [];
   const result=op==="read"?{op,undoDepth:revision,redoDepth:0,views}:
     op==="execute"?{op,reply:{base_revision,revision,output:{kind:"edited"}}}:{op};
   return {kind:"reply",output:JSON.stringify({protocolVersion:2,ok:true,documentId,revision,result})};
 }}),()=>"exact");
 const owner=await exactV2.ensure(()=>true);
 expect((await owner!.controller.execute(exactV2.current()!,{type:"box"})).kind).toBe("published");
 write.mockClear();
 const view=documentStore.getKernelReadProjectionV2()!, body=bindKernelViewportV2(view,exactV2.current);
 const binding={...body,...bindExactSubobjectEditV2(body,exactV2.current)}, exactPicks=createExactInteractionSelectionV2();
 const first=body.resolveBody(view.caches[0])!, second=body.resolveBody(view.caches[1])!;
 exactPicks.body(view,{intent:"body",pick:second,previous:first});
 const stillFocused=exactPicks.get().body!, denied=async()=>({kind:"rejected",code:"testUnexpected"} as const);
 const idle={start:noop,cancel:noop,point:async()=>{},explicit:async()=>{},reconcile:noop,text:()=>false,accepts:()=>false};
 const ports:RunParsedCommandV2Ports={
   documentStore,exactV2,viewV2:binding,exactPicks,log,lang:"en",executeParsedBody:legacy,
   rhinoOptionsRef:ref(DEFAULT_RHINO_OPTIONS),setSelectedMeshIds:noop,setSelectedCurveIds:noop,
   selectedMeshIdsRef:ref([]),selectedCurveIdsRef:ref([]),interactiveSessionRef:ref(null),pendingExplicitEdits:ref(new Set()),
   cplaneRef:ref(WORLD_TOP_CPLANE),projectNameRef:ref("test"), lineStartGate:createExactLineStartGateV2(),
   primitiveGate:createExactLineStartGateV2(),clearExactSelectionV2:exactPicks.clear,handleClearSubObject:noop,
   exactEligible:()=>false,lineLayerReady:()=>true,runExactPrimitiveV2:async()=>{},
   exactSurface:createExactSurfacePickToolV2({current:exactV2.current,prepare:denied,execute:denied,mintId:()=>"",report:log}),
   exactCurveEdit:createExactCurveEditPickToolV2({authority:()=>undefined,execute:denied,mintId:()=>"",report:log}),
   featurePicker:createWorkbenchFeaturePickerV2({current:exactV2.current,owns:()=>false,execute:denied,mintId:()=>"",report:log,language:()=>"en"}),
   solidTool:{start:async()=>{},cancel:()=>false,confirm:async()=>false,view:undefined,panel:undefined},
   exactContour:{start:async()=>{},pick:noop,cancel:noop,ui:null,preview:null}, exactMove:idle,exactAngle:idle,exactLine:idle,
 };
 // The live exact authority must consume the official shortcuts without
 // exposing their ordinary clipboard/metadata callbacks or split fallback.
 for(const command of ["Cut","Group","Ungroup","Join","Lock","UnlockAll","UnlockSelected","ShowSelected","Block","Split"]){
   const parsed=resolveCommandInput(command,undefined,{authority:"exactV2"});
   expect(parsed).toBeTruthy();
   await runParsedCommandV2(ports,parsed!);
   expect(write).not.toHaveBeenCalled();
   expect(legacy).not.toHaveBeenCalled();
   expect(documentStore.getKernelReadProjectionV2()).toBe(view);
 }
 const run=()=>runParsedCommandV2(ports,resolveCommandInput("BooleanUnion",undefined,{authority:"exactV2"})!);
 const readAuthority=binding.editAuthority;
 // An active selection change can occur at the same publication revision.
 ports.viewV2={...binding,editAuthority(){
   exactPicks.body(view,{intent:"body",pick:first});
   return readAuthority();
 }};
 await run();
 expect(write).not.toHaveBeenCalled();
 expect(legacy).not.toHaveBeenCalled();
 expect(documentStore.getKernelReadProjectionV2()).toBe(view);
 expect(log).toHaveBeenLastCalledWith("info",expect.stringContaining("No geometry changed"));
 ports.viewV2=binding;
 exactPicks.body(view,stillFocused);
 await run();
 expect(write.mock.calls).toEqual([[{type:"boolean",operation:"union",left:"a",right:"b"}]]);
 expect(legacy).not.toHaveBeenCalled();
 expect(documentStore.getKernelReadProjectionV2()).toMatchObject({revision:2,undoDepth:2});
});

it("keeps independent user paths for open, drop, export and both SketchUp and CAD",()=>{
 expect(app).toContain("createProjectIngress({");
 expect(app).toContain("createExchangeExport({");
 expect(ingress.match(/importCadFileBytes\(file\.name, bytes\)/g)).toHaveLength(2);
 for(const required of ["handleImportedGeometry(result, file.name)", "openCadFile(", "openSkpFile("]) expect(ingress).toContain(required);
 for(const required of ["exportObj(meshes,", "exportStl(meshes,", "exportPly(meshes,"]) expect(exchange).toContain(required);
 // CAD/SKP publication is exercised with real file round-trips in cadExchangeFlow.test.ts.
});
