import {expect,it} from "vitest";
import {resolveCommandInput} from "../../../rhino/commands";
import {createParsedCommandDispatcher} from "./parsedCommandDispatcher";
import {routeSelection,type SelectionPorts} from "./selectionCommands";
import {NEXT_COMMAND} from "./routeResult";
import {routeSelectionFilters,type SelectionFiltersPorts} from "./selectionFilters";
import {createSelectionCommandOperations} from "./createSelectionCommandOperations";
import type {TriMeshData} from "../../../types/blueprint";

function setup(waitForSubd?:Promise<void>, pendingEditCurrent=()=>true) {
  const unexpected = (): never => {throw Error("Selection crossed a deferred modeling or extension boundary");};
  const miss = (): typeof NEXT_COMMAND => NEXT_COMMAND;
  const routes:string[]=[];
  const trace = (route:string) => (): typeof NEXT_COMMAND => {routes.push(route);return NEXT_COMMAND;};
  const selected = {current:["existing"]}, curves = {current:[] as string[]}, history:string[][]=[];
  const previousSelectionRef = {current:{meshes:["recent"],curves:[] as string[]}};
  const mesh = (id:string):TriMeshData => ({id,name:id,layer:"Default",color:[100,100,100],
    positions:[[0,0,0],[1,0,0],[0,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2],edges:[]});
  const allMeshesNow = waitForSubd ? () => [mesh("existing"),mesh("recent")] : unexpected;
  const selection:SelectionPorts={
    nativeSubDSelectionRef:{current:[]},chainRef:{current:null},subDPostSelectRef:{current:null},
    sceneCurvesRef:{current:[{id:"line",kind:"Line",closed:false,points:[{x:0,y:0,z:0},{x:1,y:0,z:0}]}]},hiddenMeshIdsRef:{current:[]},hiddenCurveIdsRef:{current:[]},
    setAnnotations:()=>{},setSelectedAnnotationId:()=>{},lockedMeshIdsRef:{current:[]},selectedMeshIdsRef:selected,
    selectedCurveIdsRef:curves,lockedCurveIdsRef:{current:[]},layersRef:{current:[]},annotationsRef:{current:[]},
    subObjectRef:{current:null},lastCreatedIdsRef:{current:["recent"]},selectedAnnotationIdRef:{current:null},
    cadAnnotationPick:{current:null},log:()=>{},allMeshesNow,previousSelectionRef,
    commit(patch,record=true) {
      if(record)history.push([...selected.current,...curves.current]);
      selected.current=patch.selectedMeshIds ?? selected.current;
      curves.current=patch.selectedCurveIds ?? curves.current;
      return true;
    },
  };
  const restorePorts:Pick<SelectionFiltersPorts,"previousSelectionRef"|"selectedMeshIdsRef"|"selectedCurveIdsRef"|"commit"|"log"> = {
    ...selection,previousSelectionRef,
  };
  const dispatch = createParsedCommandDispatcher({
    angleCommand: miss,
    measurementCommand: miss,
    canonicalDeleteCommand: miss,
    extrudeSurfaceCommand: trace("extrude"),
    guardedSubdCommand: trace("guardedSubD"),
    cutMeshesCommand: trace("cutMeshes"),
    selectComponentsCommand: trace("components"),
    nativeSubdEditsCommand: miss,
    interactiveEntryCommand: miss,
    primitivesCommand: miss,
    curveSolidsCommand: miss,
    transformsCommand: miss,
    documentEditsCommand: miss,
    fileExchangeCommand: miss,
    selectionCommand: input => {
      routes.push("wholeSelection");
      return routeSelection(selection, input);
    },
    selectionFiltersCommand: input => input.name === "SelPrev"
      ? routeSelectionFilters(restorePorts as SelectionFiltersPorts,input) : NEXT_COMMAND,
    metadataCommand: miss,
    blockInstancesCommand: miss,
    constructionPlanesCommand: miss,
    analysisCommand: miss,
    meshRepairCommand: miss,
    viewToolsCommand: miss,
    displayAidsCommand: miss,
    blueprintCommand: miss
  }, {
    runGapBudgetR6Pack: async()=>false,
    runGapR9Pack: async()=>false,
    runSubdR7Pack: async()=>false,
    runWaveR8Pack: unexpected,
    runLightsPack: unexpected,
    runDraftingPack: unexpected,
    loadSubdModule: waitForSubd ? async()=>{await waitForSubd;return import("../../../core/geometry/subd");} : unexpected,
    loadLazyViewportOps: waitForSubd ? ()=>import("../../../viewport/lazyViewportOps") : unexpected
  }, {
    captureCommandMeshScopeStep: () => ({ pendingEditCurrent, clearCommandFace:unexpected,
      selectCommandMeshes:unexpected, selectCommandCurves:unexpected, readMeshScope:unexpected }),
    admitLegacyFaceRouteStep: ()=>true,
    captureCommandPackFenceStep: ()=>({capturePackValidity:()=>()=>true,validR610:undefined}),
    startChainCommandStep: ()=>({pendingKind:null}),
    routeWorkspaceCommandStep: miss,
    bindCommandConstructionPlaneStep: unexpected,
    readCommandLayout: ()=>({current:()=>true,write:unexpected,show:unexpected}),
    readPlane: unexpected,
    language: ()=>"en",
    makeSelectionOperations: ()=>createSelectionCommandOperations({...selection,previousSelectionRef}),
    makeSubdOperations: ()=>({lastSubDEntry:unexpected,selectedSubDEntries:unexpected,resolveSubDEntries:unexpected,
      commitSubDEntries:unexpected,createSubDObject:unexpected,applyToSubD:unexpected}),
    handleLayerStateCommand: async()=>false,
    handlePluginCommand: async()=>false,
    log: unexpected
  });
  const state=()=>[...selected.current,...curves.current];
  const run=(name:string)=>dispatch(resolveCommandInput(name)!);
  return {state,run,history,routes};
}

it("clears the selection before a later creation can claim the next Undo checkpoint", async () => {
  const {state,run,history}=setup();
  const settled=run("SelNone");
  // This assertion is deliberately before awaiting the returned command.
  // A second command arriving now must see the already-cleared selection.
  const stateOnReturn=state(), snapshotsOnReturn=[...history];
  await settled;
  expect(stateOnReturn).toEqual([]);
  expect(snapshotsOnReturn).toEqual([["existing"]]);
});

it.each([
  ["SelAll",["existing","recent","line"]],
  ["ss",["recent"]],
  ["SelCrv",["line"]],
  ["SelSrf",["existing","recent"]],
  ["SelPolysrf",["existing","recent"]],
  ["Inv",["recent","line"]],
  ["SelPrevious",["recent"]],
] as const)("%s finishes before a later SelNone, even with deferred modeling code",async(name,expected)=>{
  let warm!: () => void;
  const cold = new Promise<void>(resolve => { warm = resolve; });
  const {run,state,history}=setup(cold);
  const earlier=run(name);
  const stateBeforeClear=state();
  const later=run("SelNone");
  const stateAfterClear=state();
  warm();
  await Promise.all([earlier,later]);
  expect({afterPick:stateBeforeClear,afterClear:stateAfterClear,afterSettle:state(),history}).toEqual({
    afterPick:expected,afterClear:[],afterSettle:[],history:[["existing"],expected],
  });
});


it("retains the existing immediate SelNone route independently of the edit fence",async()=>{
  const {run,state,history,routes}=setup(undefined,()=>false);
  await run("SelNone");
  expect(state()).toEqual([]);
  expect(history).toEqual([["existing"]]);
  expect(routes).toEqual(["wholeSelection"]);
});

it.each(["ExtrudeSrf","SubDBox","InvertSubObjects"])("%s retains its existing route, not the early whole-object selector",async(name)=>{
  const {run,state,routes}=setup(Promise.resolve(),()=>false);
  await run(name);
  expect(routes).toEqual(["extrude","guardedSubD","cutMeshes","components"]);
  expect(state()).toEqual(["existing"]);
});
