import {expect,it,vi} from "vitest";
import {resolveCommandInput} from "../../../rhino/commands";
import {routeBlockInstances,type BlockInstancesPorts} from "./blockCommands";
import {createParsedCommandDispatcher} from "./parsedCommandDispatcher";
import {NEXT_COMMAND} from "./routeResult";

it("routes the real BlockEdit command to the active linked instance before legacy packs can consume it",async()=>{
  const unexpected=():never=>{throw Error("BlockEdit crossed a legacy/deferred command boundary");};
  const miss=():typeof NEXT_COMMAND=>NEXT_COMMAND;
  const ref=<T,>(current:T)=>({current});
  const owner={id:"instance",blockName:"Lobby Door",objectIds:["curve"],
    insertion:[3,2,0] as [number,number,number],scale:1,angleDeg:0};
  const enterBlockEdit=vi.fn();
  const ports:BlockInstancesPorts={
    enterBlockEdit,groupEditCtxRef:ref(null),sceneMeshesRef:ref([]),sceneCurvesRef:ref([]),
    selectedMeshIdsRef:ref([]),selectedCurveIdsRef:ref(["curve"]),activeLayerRef:ref("Default"),
    blocksRef:ref([]),blockInstancesRef:ref([owner]),blockObjectMapRef:ref(new Map([["curve",owner.id]])),
    log:unexpected,pushHistory:unexpected,commit:unexpected,refuseRectangleLegacyEdit:unexpected,
    allMeshesNow:unexpected,resolveSelected:unexpected,resolveSelectedCurves:unexpected,
    curveTransform:unexpected,uniqueMeshName:unexpected,
  };
  const dispatch=createParsedCommandDispatcher({
    angleCommand:miss,measurementCommand:miss,canonicalDeleteCommand:miss,extrudeSurfaceCommand:miss,
    guardedSubdCommand:miss,cutMeshesCommand:miss,selectComponentsCommand:miss,nativeSubdEditsCommand:miss,
    interactiveEntryCommand:miss,primitivesCommand:miss,curveSolidsCommand:miss,transformsCommand:miss,
    documentEditsCommand:miss,fileExchangeCommand:miss,selectionCommand:miss,selectionFiltersCommand:miss,
    metadataCommand:miss,blockInstancesCommand:input=>routeBlockInstances(ports,input),constructionPlanesCommand:miss,
    analysisCommand:miss,meshRepairCommand:miss,viewToolsCommand:miss,displayAidsCommand:miss,blueprintCommand:miss,
  },{
    runGapBudgetR6Pack:unexpected,runGapR9Pack:unexpected,runSubdR7Pack:unexpected,runWaveR8Pack:unexpected,
    runLightsPack:unexpected,runDraftingPack:unexpected,loadSubdModule:unexpected,loadLazyViewportOps:unexpected,
  },{
    captureCommandMeshScopeStep:()=>({pendingEditCurrent:()=>true,clearCommandFace:unexpected,
      selectCommandMeshes:unexpected,selectCommandCurves:unexpected,readMeshScope:unexpected}),
    admitLegacyFaceRouteStep:()=>true,captureCommandPackFenceStep:()=>({capturePackValidity:()=>()=>true,validR610:undefined}),
    startChainCommandStep:()=>({pendingKind:null}),routeWorkspaceCommandStep:unexpected,bindCommandConstructionPlaneStep:unexpected,
    readCommandLayout:()=>({current:()=>true,write:unexpected,show:unexpected}),
    readPlane:unexpected,language:unexpected,makeSelectionOperations:unexpected,makeSubdOperations:unexpected,
    handleLayerStateCommand:unexpected,handlePluginCommand:unexpected,log:unexpected,
  });
  const parsed=resolveCommandInput("BlockEdit");
  if (!parsed) throw Error("BlockEdit is missing from the command registry");
  await dispatch(parsed);
  expect(enterBlockEdit.mock.calls).toEqual([[owner.id]]);
});
