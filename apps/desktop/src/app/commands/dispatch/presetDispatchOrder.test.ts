import {describe,expect,it,vi} from "vitest";
import {resolveCommandInput} from "../../../rhino/commands";
import {boxTypedPoint,primitiveBoxPlane} from "../../../rhino/orientedBoxGesture";
import {WORLD_TOP_CPLANE} from "../../../viewport/cplane";
import type {CameraPreset,ViewportLayout} from "../../../types/blueprint";
import {createParsedCommandDispatcher} from "./parsedCommandDispatcher";
import {routeViewTools,type ViewToolsPorts} from "./viewToolCommands";
import {NEXT_COMMAND} from "./routeResult";

function harness(admitted=true,current=true,initialLayout:ViewportLayout="single") {
  const unexpected=():never=>{throw Error("unexpected command domain");};
  const miss=():typeof NEXT_COMMAND=>NEXT_COMMAND;
  let pane:CameraPreset="perspective", layout=initialLayout;
  const log=vi.fn(), startChain=vi.fn(()=>({pendingKind:null}));
  const view:Pick<ViewToolsPorts,"setCameraPreset"|"setViewportLayout"|"log">={
    setCameraPreset:p=>{pane=typeof p==="function"?p(pane):p;},
    setViewportLayout:l=>{layout=typeof l==="function"?l(layout):l;},log,
  };
  // A cold geometry module may remain unavailable across subsequent keyboard events.
  // Never stall the test waiting for it: snapshot the pane, then release it.
  let release!:()=>void;
  const waiting=new Promise<void>(done=>{release=done;});
  const load=vi.fn(async():Promise<never>=>{await waiting;throw Error("deferred-modeling");});
  const dispatch=createParsedCommandDispatcher({
    angleCommand:miss,measurementCommand:miss,canonicalDeleteCommand:miss,extrudeSurfaceCommand:miss,
    guardedSubdCommand:miss,cutMeshesCommand:miss,selectComponentsCommand:miss,nativeSubdEditsCommand:miss,
    interactiveEntryCommand:miss,primitivesCommand:miss,curveSolidsCommand:miss,transformsCommand:miss,
    documentEditsCommand:miss,fileExchangeCommand:miss,selectionCommand:miss,selectionFiltersCommand:miss,
    metadataCommand:miss,blockInstancesCommand:miss,constructionPlanesCommand:unexpected,
    analysisCommand:miss,meshRepairCommand:miss,viewToolsCommand:i=>routeViewTools(view as ViewToolsPorts,i),
    displayAidsCommand:miss,blueprintCommand:miss,
  },{
    runGapBudgetR6Pack:unexpected,runGapR9Pack:unexpected,runSubdR7Pack:unexpected,runWaveR8Pack:unexpected,
    runLightsPack:unexpected,runDraftingPack:unexpected,loadSubdModule:load,loadLazyViewportOps:unexpected,
  },{
    captureCommandMeshScopeStep:()=>({pendingEditCurrent:()=>current,clearCommandFace:unexpected,
      selectCommandMeshes:unexpected,selectCommandCurves:unexpected,readMeshScope:unexpected}),
    admitLegacyFaceRouteStep:()=>admitted?true:undefined,captureCommandPackFenceStep:()=>({capturePackValidity:()=>()=>true,validR610:undefined}),
    startChainCommandStep:startChain,routeWorkspaceCommandStep:unexpected,bindCommandConstructionPlaneStep:unexpected,
    readCommandLayout:()=>({current:()=>true,write:unexpected,show:unexpected}),
    readPlane:unexpected,language:unexpected,makeSelectionOperations:unexpected,makeSubdOperations:unexpected,
    handleLayerStateCommand:unexpected,handlePluginCommand:unexpected,log:unexpected,
  });
  return {issue:(text:string)=>dispatch(resolveCommandInput(text)!),load,release,log,startChain,
    state:()=>({pane,layout}),boxPoint:()=>boxTypedPoint(primitiveBoxPlane(WORLD_TOP_CPLANE,pane,layout==="single"),[0,0,0],"2m 3m","m")};
}

describe("typed camera preset followed by a command that captures its pane",()=>{
  it.each([["Front","front",[2,0,3]],["Right","right",[0,2,3]]] as const)(
    "publishes %s to the Box frame without waiting for modeling modules",async(name,pane,point)=>{
      const h=harness(true,true,name==="Front"?"single":"4view"),done=h.issue(name),state=h.state(),corner=h.boxPoint();
      h.release();await done.catch((e:Error)=>{if(e.message!=="deferred-modeling")throw e;});
      expect(state).toEqual({pane,layout:"single"});
      expect(corner).toEqual(point);
      expect(h.log.mock.calls).toEqual([["result",`Viewport: ${name}.`]]);
      expect(h.startChain).toHaveBeenCalledTimes(1);
      expect(h.load).not.toHaveBeenCalled();
    });
  it.each([[false,true],[true,false]])("honors legacy admission %s and current command ownership %s",async(admitted,current)=>{
    const h=harness(admitted,current),done=h.issue("Front");h.release();
    await done.catch((e:Error)=>{if(e.message!=="deferred-modeling")throw e;});
    expect(h.state()).toEqual({pane:"perspective",layout:"single"});expect(h.log).not.toHaveBeenCalled();
  });
  it("leaves parameterized View to its own compatibility handler",async()=>{
    const h=harness(),done=h.issue("View Top");h.release();
    await expect(done).rejects.toThrow("deferred-modeling");
    expect(h.state()).toEqual({pane:"perspective",layout:"single"});expect(h.load).toHaveBeenCalledTimes(1);
  });
});
