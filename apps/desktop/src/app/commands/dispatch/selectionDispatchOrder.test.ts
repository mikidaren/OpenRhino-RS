import {expect,it} from "vitest";
import {resolveCommandInput} from "../../../rhino/commands";
import {createParsedCommandDispatcher} from "./parsedCommandDispatcher";
import {routeSelection,type SelectionPorts} from "./selectionCommands";
import {NEXT_COMMAND} from "./routeResult";

it("clears the selection before a later creation can claim the next Undo checkpoint", async () => {
  const unexpected = (): never => {throw Error("SelNone crossed a deferred modeling or extension boundary");};
  const miss = (): typeof NEXT_COMMAND => NEXT_COMMAND;
  const selected = {current:["existing"]}, history:string[][]=[];
  const selection:SelectionPorts={
    nativeSubDSelectionRef:{current:[]},chainRef:{current:null},subDPostSelectRef:{current:null},
    sceneCurvesRef:{current:[]},hiddenMeshIdsRef:{current:[]},hiddenCurveIdsRef:{current:[]},
    setAnnotations:()=>{},setSelectedAnnotationId:()=>{},lockedMeshIdsRef:{current:[]},selectedMeshIdsRef:selected,
    selectedCurveIdsRef:{current:[]},lockedCurveIdsRef:{current:[]},layersRef:{current:[]},annotationsRef:{current:[]},
    subObjectRef:{current:null},lastCreatedIdsRef:{current:[]},selectedAnnotationIdRef:{current:null},
    cadAnnotationPick:{current:null},log:()=>{},allMeshesNow:unexpected,
    commit(patch,record) {
      if(record)history.push([...selected.current]);
      selected.current=patch.selectedMeshIds ?? selected.current;
      return true;
    },
  };
  const dispatch = createParsedCommandDispatcher({
    angleCommand: miss,
    measurementCommand: miss,
    canonicalDeleteCommand: miss,
    extrudeSurfaceCommand: miss,
    guardedSubdCommand: miss,
    cutMeshesCommand: miss,
    selectComponentsCommand: miss,
    nativeSubdEditsCommand: miss,
    interactiveEntryCommand: miss,
    primitivesCommand: miss,
    curveSolidsCommand: miss,
    transformsCommand: miss,
    documentEditsCommand: miss,
    fileExchangeCommand: miss,
    selectionCommand: input => routeSelection(selection, input),
    selectionFiltersCommand: miss,
    metadataCommand: miss,
    blockInstancesCommand: miss,
    constructionPlanesCommand: miss,
    analysisCommand: miss,
    meshRepairCommand: miss,
    viewToolsCommand: miss,
    displayAidsCommand: miss,
    blueprintCommand: miss
  }, {
    runGapBudgetR6Pack: unexpected,
    runGapR9Pack: unexpected,
    runSubdR7Pack: unexpected,
    runWaveR8Pack: unexpected,
    runLightsPack: unexpected,
    runDraftingPack: unexpected,
    loadSubdModule: unexpected,
    loadLazyViewportOps: unexpected
  }, {
    captureCommandMeshScopeStep: () => ({ pendingEditCurrent:()=>true, clearCommandFace:unexpected,
      selectCommandMeshes:unexpected, selectCommandCurves:unexpected, readMeshScope:unexpected }),
    admitLegacyFaceRouteStep: ()=>true,
    captureCommandPackFenceStep: ()=>({capturePackValidity:()=>()=>true,validR610:undefined}),
    startChainCommandStep: ()=>({pendingKind:null}),
    routeWorkspaceCommandStep: unexpected,
    bindCommandConstructionPlaneStep: unexpected,
    readCommandLayout: ()=>({current:()=>true,write:unexpected,show:unexpected}),
    readPlane: unexpected,
    language: unexpected,
    makeSelectionOperations: unexpected,
    makeSubdOperations: unexpected,
    handleLayerStateCommand: unexpected,
    handlePluginCommand: unexpected,
    log: unexpected
  });
  const command=resolveCommandInput("SelNone");
  if (!command) throw Error("missing selection command");
  const settled=dispatch(command);
  // This assertion is deliberately before awaiting the returned command.
  // A second command arriving now must see the already-cleared selection.
  const stateOnReturn=[...selected.current], snapshotsOnReturn=[...history];
  await settled;
  expect(stateOnReturn).toEqual([]);
  expect(snapshotsOnReturn).toEqual([["existing"]]);
});
