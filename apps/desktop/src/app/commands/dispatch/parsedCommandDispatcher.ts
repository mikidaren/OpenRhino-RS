import { beforeModelingCommands,refuseLegacyMeshBoolean } from "./beforeModelingCommands";
import { createSubdCommandOperations } from "./createSubdCommandOperations";
import { createSelectionCommandOperations } from "./createSelectionCommandOperations";
import { NEXT_COMMAND } from "./routeResult";
import { viewportInteractionGeneration } from "../../../rhino/interactionPreference";
import { suggestCommands,type RhinoCommandSpec,type ParsedCommand } from "../../../rhino/commands";
import { parsePolarAxis } from "../../../rhino/polarAxis";
import { CAMERA_BY_COMMAND } from "../../constants";
import type { Pt } from "../../types";
import { parseNumOpt,parseVecOpt } from "../../sceneHelpers";
import type { routeAngle,routeMeasurement } from "./measurement";
import type { routeCanonicalDelete } from "./canonicalGuards";
import type { routeExtrudeSurface } from "./surfaceCommands";
import type { routeGuardedSubd } from "./guardedSubd";
import type { routeCutMeshes } from "./cutMeshCommands";
import type { routeSelectComponents } from "./componentSelection";
import type { routeNativeSubdEdits } from "./nativeSubdCommands";
import type { routeInteractiveEntry } from "./interactiveEntry";
import type { routePrimitives } from "./primitiveCommands";
import type { routeCurveSolids } from "./curveSolidCommands";
import type { routeTransforms } from "./transformCommands";
import type { routeDocumentEdits } from "./documentEdits";
import type { routeFileExchange } from "./exchangeCommands";
import type { routeSelection } from "./selectionCommands";
import type { routeSelectionFilters } from "./selectionFilters";
import type { routeMetadata } from "./metadataCommands";
import type { routeBlockInstances } from "./blockCommands";
import type { routeConstructionPlanes } from "./constructionPlaneCommands";
import {isSurfaceAnalysisCommandV2} from "../../surfaceAnalysisOptionsV2";
import type { routeAnalysis } from "./analysisCommands";
import type { routeMeshRepair } from "./meshRepairCommands";
import type { routeViewTools } from "./viewToolCommands";
import type { routeDisplayAids } from "./displayCommands";
import type { routeBlueprint } from "./blueprintCommands";
import type { createGapBudgetR6Pack,createGapR9Pack,createSubdR7Pack,createWaveR8Pack,createLightsPack,createDraftingPack,DraftingPackInput } from "./compatibilityPacks";
import type { captureCommandMeshScope } from "./captureCommandMeshScope";
import type { admitLegacyFaceRoute } from "./admitLegacyFaceRoute";
import type { captureCommandPackFence } from "./captureCommandPackFence";
import type { startChainCommand } from "./startChainCommand";
import type { routeWorkspaceCommand } from "./routeWorkspaceCommand";
import type { bindCommandConstructionPlane } from "./bindCommandConstructionPlane";
import type { PendingExplicitEdit } from "./commandOwnership";
import type { CPlaneState } from "../../../viewport/cplane";
import type { AppLanguage } from "../../../i18n";
import { useCallback,useLayoutEffect,useRef } from "react";

/** A family is bound only to its own UI capabilities, never the entire App. */
type Bound<F> = F extends (ports: infer P, ...args: infer A) => infer R ? (...args: A) => R : never;

interface DomainRoutes {
  angleCommand: Bound<typeof routeAngle>;
  measurementCommand: Bound<typeof routeMeasurement>;
  canonicalDeleteCommand: Bound<typeof routeCanonicalDelete>;
  extrudeSurfaceCommand: Bound<typeof routeExtrudeSurface>;
  guardedSubdCommand: Bound<typeof routeGuardedSubd>;
  cutMeshesCommand: Bound<typeof routeCutMeshes>;
  selectComponentsCommand: Bound<typeof routeSelectComponents>;
  nativeSubdEditsCommand: Bound<typeof routeNativeSubdEdits>;
  interactiveEntryCommand: Bound<typeof routeInteractiveEntry>;
  primitivesCommand: Bound<typeof routePrimitives>;
  curveSolidsCommand: Bound<typeof routeCurveSolids>;
  transformsCommand: Bound<typeof routeTransforms>;
  documentEditsCommand: Bound<typeof routeDocumentEdits>;
  fileExchangeCommand: Bound<typeof routeFileExchange>;
  selectionCommand: Bound<typeof routeSelection>;
  selectionFiltersCommand: Bound<typeof routeSelectionFilters>;
  metadataCommand: Bound<typeof routeMetadata>;
  blockInstancesCommand: Bound<typeof routeBlockInstances>;
  constructionPlanesCommand: Bound<typeof routeConstructionPlanes>;
  analysisCommand: Bound<typeof routeAnalysis>;
  meshRepairCommand: Bound<typeof routeMeshRepair>;
  viewToolsCommand: Bound<typeof routeViewTools>;
  displayAidsCommand: Bound<typeof routeDisplayAids>;
  blueprintCommand: Bound<typeof routeBlueprint>;
}
interface CompatibilityRoutes {
  runGapBudgetR6Pack: ReturnType<typeof createGapBudgetR6Pack>;
  runGapR9Pack: ReturnType<typeof createGapR9Pack>;
  runSubdR7Pack: ReturnType<typeof createSubdR7Pack>;
  runWaveR8Pack: ReturnType<typeof createWaveR8Pack>;
  runLightsPack: ReturnType<typeof createLightsPack>;
  runDraftingPack: ReturnType<typeof createDraftingPack>;
  loadSubdModule: () => Promise<typeof import("../../../core/geometry/subd")>;
  loadLazyViewportOps: () => Promise<typeof import("../../../viewport/lazyViewportOps")>;
}
interface CommandSessionOperations {
  captureCommandMeshScopeStep: Bound<typeof captureCommandMeshScope>;
  admitLegacyFaceRouteStep: Bound<typeof admitLegacyFaceRoute>;
  captureCommandPackFenceStep: Bound<typeof captureCommandPackFence>;
  startChainCommandStep: Bound<typeof startChainCommand>;
  routeWorkspaceCommandStep: Bound<typeof routeWorkspaceCommand>;
  bindCommandConstructionPlaneStep: Bound<typeof bindCommandConstructionPlane>;
  readCommandLayout: () => DraftingPackInput["commandLayout"];
  readPlane: () => CPlaneState;
  language: () => AppLanguage;
  makeSelectionOperations: () => ReturnType<typeof createSelectionCommandOperations>;
  makeSubdOperations: (engine: Pick<typeof import("../../../core/geometry/subd"), "cloneSubDCage" | "subdCageToMesh">) => ReturnType<typeof createSubdCommandOperations>;
  handleLayerStateCommand: (name:string, raw:string, options:Record<string,string>) => Promise<boolean>;
  handlePluginCommand: (name:string, raw:string, options:Record<string,string>) => Promise<boolean>;
  log: (kind: "error" | "info", text: string) => void;
}

export function createParsedCommandDispatcher(domains: DomainRoutes, extensions: CompatibilityRoutes, session: CommandSessionOperations) {
  const {
    angleCommand, measurementCommand, canonicalDeleteCommand, extrudeSurfaceCommand,
    guardedSubdCommand, cutMeshesCommand, selectComponentsCommand, nativeSubdEditsCommand,
    interactiveEntryCommand, primitivesCommand, curveSolidsCommand, transformsCommand,
    documentEditsCommand, fileExchangeCommand, selectionCommand, selectionFiltersCommand,
    metadataCommand, blockInstancesCommand, constructionPlanesCommand, analysisCommand,
    meshRepairCommand, viewToolsCommand, displayAidsCommand, blueprintCommand,
  } = domains;
  const {
    runGapBudgetR6Pack, runGapR9Pack, runSubdR7Pack, runWaveR8Pack, runLightsPack, runDraftingPack,
    loadSubdModule, loadLazyViewportOps,
  } = extensions;
  const {
    captureCommandMeshScopeStep, admitLegacyFaceRouteStep, captureCommandPackFenceStep,
    startChainCommandStep, routeWorkspaceCommandStep, bindCommandConstructionPlaneStep,
    readCommandLayout, readPlane, language, makeSelectionOperations, makeSubdOperations,
    handleLayerStateCommand, handlePluginCommand, log,
  } = session;
  return async (parsed: ParsedCommand, pending?: PendingExplicitEdit, ownsAiSession?: () => boolean): Promise<void> => {
    if (ownsAiSession?.() === false) return;
    const spec: RhinoCommandSpec = parsed.spec;
    const name = spec.name;
    if(isSurfaceAnalysisCommandV2(name)){
      const response=displayAidsCommand({name,raw:parsed.rawArgs});
      if(response!==NEXT_COMMAND)return response;
    }
    {
      const response = angleCommand({ parsed, name });
      if (response !== NEXT_COMMAND) return response;
    }
    const toolGeneration=viewportInteractionGeneration();
    const commandLayout = readCommandLayout();
    {
      const response = measurementCommand({ parsed, name });
      if (response !== NEXT_COMMAND) return response;
    }
    const { pendingEditCurrent, clearCommandFace, selectCommandMeshes, selectCommandCurves, readMeshScope } = captureCommandMeshScopeStep({ pending, name, inMacro: !!parsed.inMacro });
    const current = () => pendingEditCurrent() && ownsAiSession?.() !== false;
    // Exact deletions must never fall through to mesh tombstones, face
    // editing or the legacy light/annotation Delete paths.
    {
      const response = canonicalDeleteCommand({ ownsAiSession, pending, parsed, name, pendingEditCurrent, readMeshScope });
      if (response !== NEXT_COMMAND) return response;
    }
    if (!admitLegacyFaceRouteStep({ name })) return;
    // Cut owns one transaction; the legacy compatibility pack cannot stage it.
    if (name === "Cut") {
      if (current()) documentEditsCommand({ name });
      return;
    }
    // In particular, old ShowSelected could be consumed as a compatibility
    // command before it got to the authoritative layer/object mask handler.
    if (["Group","Ungroup","Lock","Unlock","UnlockAll","UnlockSelected","ShowSelected"].includes(name)) {
      if (!current()) return;
      const {visibleMeshes,visibleCurves,applySelection}=makeSelectionOperations();
      const response=metadataCommand({ownsAiSession,name,pendingEditCurrent,options:parsed.options,
        visibleMeshes,visibleCurves,applySelection});
      if (response!==NEXT_COMMAND) return response;
      return;
    }
    const captureCommandPackFenceResult = captureCommandPackFenceStep({ parsed, name });
    if (!captureCommandPackFenceResult) return;
    const { capturePackValidity, validR610 } = captureCommandPackFenceResult;
    const startChainCommandResult = startChainCommandStep({ parsed, name });
    if (!startChainCommandResult) return;
    const { pendingKind } = startChainCommandResult;
    // The next point tool captures the active pane. A fixed camera preset must
    // reach the ordinary view setter before deferred geometry packs can yield.
    if (Object.prototype.hasOwnProperty.call(CAMERA_BY_COMMAND, name)) {
      if (!current()) return;
      const response = viewToolsCommand({ parsed, spec, name });
      if (response !== NEXT_COMMAND) return response;
    }
    // Clearing a legacy selection has no geometry or extension owner. Finish it in this turn:
    // a late clear after a newer creating command would put the wrong operation on top of Undo.
    if (name === "SelNone") {
      const cleared = selectionCommand({ name });
      if (cleared !== NEXT_COMMAND) return cleared;
    }
    // A queued whole-object selection must not arrive after a newer clear.
    // These built-ins do not need the modeling packs.
    if (["SelAll","SelLast","SelCrv","SelSrf","SelPolysrf","Invert"].includes(name)) {
      if (!current()) return;
      const selected = selectionCommand({ name });
      if (selected !== NEXT_COMMAND) return selected;
    }
    {
      const response = extrudeSurfaceCommand({ ownsAiSession, parsed, spec, name, clearCommandFace, capturePackValidity, pendingKind });
      if (response !== NEXT_COMMAND) return response;
    }
    {
      const response = guardedSubdCommand({ parsed, name, readMeshScope });
      if (response !== NEXT_COMMAND) return response;
    }
    {
      const response = cutMeshesCommand({ parsed, name, readMeshScope });
      if (response !== NEXT_COMMAND) return response;
    }
    {
      const response = selectComponentsCommand({ parsed, name, pendingKind });
      if (response !== NEXT_COMMAND) return response;
    }
    const options = parsed.options;
    const num = (aliases: string[], fallback: number) => parseNumOpt(options, aliases, fallback);
    if (name === "SelPrev") {
      if (!current()) return;
      const restored = selectionFiltersCommand({ parsed, name, options, num, ...makeSelectionOperations() });
      if (restored !== NEXT_COMMAND) return restored;
    }
    const vec = (aliases: string[], fallback: Pt) => parseVecOpt(options, aliases, fallback);
    // BlockEdit fits a live organization selection, never the old pack's
    // detached geometry path. Finish it before any asynchronous pack load.
    if (name === "BlockEdit") {
      if (!current()) return;
      const response = blockInstancesCommand({name, options, num, vec, applySelection:()=>{}});
      if (response !== NEXT_COMMAND) return response;
    }
    const centerVec = (fallback: Pt = [0, 0, 0]) =>
      vec(["Center", "Centre", "Point", "Base", "Origin"], fallback);

    /* Q-25B: lazy SubD engine (cached dynamic import; see loadSubdModule). */
    const {
      bevelSubDFace,
      cloneSubDCage,
      createSubDBoxCage,
      createSubDConeCage,
      createSubDCylinderCage,
      createCheckedSubDLoftCage,
      createExactOpenSubDLoftCage,
      createSubDSweep1Cage,
      createMultiPipeCage,
      createSubDPlaneCage,
      createSubDSphereCage,
      createSubDTorusCage,
      Bevel: bevelSubDR7,
      Bridge: bridgeSubDR7,
      InsertEdge: insertSubDEdgeR7,
      QuadRemesh: quadRemeshR7,
      Reflect: reflectSubDR7,
      RemoveCrease: removeCreaseR7,
      Slide: slideSubDR7,
      SoftTransform: softTransformR7,
      SubDCrease: creaseSubDR7,
      SubDDisplayToggle: toggleSubDDisplayR7,
      ToSubD: toSubDR7,
      extrudeSubDFace,
      insetSubDFace,
      reflectSubDCage,
      subdCageToMesh,
    } = await loadSubdModule();
    if (!current()) return;

    {
      const response = nativeSubdEditsCommand({ parsed, name, options, subdCageToMesh });
      if (response !== NEXT_COMMAND) return response;
    }
    /* Q-25B/Q-25: lazy drafting / mesh-analysis / clipping engines (cached). */
    const {
      computeContourCurves,
      computeMake2D,
      computeSectionCurves,
      computeSilhouetteCurves,
      fillMeshHoles,
      reduceMesh,
      repairMesh,
      unweldMesh,
      weldMesh,
    } = await loadLazyViewportOps();
    if (!current()) return;

    if (await beforeModelingCommands({
      current,
      documentAndView: () => routeWorkspaceCommandStep({ parsed, name, options }),
      layer: () => handleLayerStateCommand(name, parsed.rawArgs, options),
      plugin: () => handlePluginCommand(name, parsed.rawArgs, options),
      refusesMeshBoolean: () => refuseLegacyMeshBoolean(name, language(), log),
      firstCompatibilityPack: () => runGapBudgetR6Pack({
        current, parsed, name, commandLayout, selectCommandMeshes, selectCommandCurves, validR610, options,
      }),
    }) || !current()) return;
    const { lastSubDEntry, selectedSubDEntries, resolveSubDEntries, commitSubDEntries, createSubDObject, applyToSubD } = makeSubdOperations({ cloneSubDCage, subdCageToMesh });
    if (await runGapR9Pack({
      current, parsed, name, commandLayout, selectCommandMeshes, selectCommandCurves, capturePackValidity,
      options, num, centerVec, createSubDBoxCage, createSubDConeCage, createSubDCylinderCage,
      createSubDPlaneCage, createSubDSphereCage, createSubDTorusCage, commitSubDEntries,
      createSubDObject,
    }) || !current()) return;
    if (await runSubdR7Pack({
      current, parsed, spec, name, options, applyToSubD, commitSubDEntries, createSubDObject,
      resolveSubDEntries, selectedSubDEntries,
    }) || !current()) return;
    const polarAxis = name==="ArrayPolar" ? parsePolarAxis(options,readPlane()) : undefined;
    {
      const response = interactiveEntryCommand({ parsed, name, toolGeneration, options, polarAxis });
      if (response !== NEXT_COMMAND) return response;
    }
    {
      const response = primitivesCommand({ ownsAiSession, name, pendingEditCurrent, options, num, centerVec });
      if (response !== NEXT_COMMAND) return response;
    }
    {
      const response = curveSolidsCommand({ parsed, name, options, num, centerVec, subdCageToMesh, createSubDObject });
      if (response !== NEXT_COMMAND) return response;
    }
    {
      const response = transformsCommand({ parsed, name, options, num, vec, centerVec, polarAxis });
      if (response !== NEXT_COMMAND) return response;
    }
    {
      const response = documentEditsCommand({ name });
      if (response !== NEXT_COMMAND) return response;
    }
    {
      const response = fileExchangeCommand({ name, options });
      if (response !== NEXT_COMMAND) return response;
    }
    {
      const response = selectionCommand({ name });
      if (response !== NEXT_COMMAND) return response;
    }
    const { visibleMeshes, visibleCurves, applySelection, rememberSelection, curveLength } = makeSelectionOperations();
    {
      const response = selectionFiltersCommand({ parsed, name, options, num, visibleMeshes, visibleCurves, rememberSelection, applySelection, curveLength });
      if (response !== NEXT_COMMAND) return response;
    }
    {
      const response = metadataCommand({ ownsAiSession, name, pendingEditCurrent, options, visibleMeshes, visibleCurves, applySelection });
      if (response !== NEXT_COMMAND) return response;
    }
    {
      const response = blockInstancesCommand({ name, options, num, vec, applySelection });
      if (response !== NEXT_COMMAND) return response;
    }
    const { setCPlaneLive } = bindCommandConstructionPlaneStep();
    {
      const response = constructionPlanesCommand({ parsed, name, options, vec, setCPlaneLive });
      if (response !== NEXT_COMMAND) return response;
    }
    {
      const response = analysisCommand({ parsed, name, options });
      if (response !== NEXT_COMMAND) return response;
    }
    {
      const response = meshRepairCommand({ name, num, fillMeshHoles, reduceMesh, repairMesh, unweldMesh, weldMesh });
      if (response !== NEXT_COMMAND) return response;
    }
    {
      const response = viewToolsCommand({ parsed, spec, name });
      if (response !== NEXT_COMMAND) return response;
    }
    if (await runWaveR8Pack({
      current, ownsAiSession, parsed, name, pendingEditCurrent, options, num, vec, setCPlaneLive,
    }) || !current()) return;
    if (await runLightsPack({
      current, parsed, name, options, num, vec, slideSubDR7, softTransformR7, fillMeshHoles, applyToSubD,
      resolveSubDEntries,
    }) || !current()) return;
    {
      const response = displayAidsCommand({ name });
      if (response !== NEXT_COMMAND) return response;
    }
    if (await runDraftingPack({
      current, parsed, name, commandLayout, options, num, vec, centerVec, computeContourCurves, computeMake2D,
      computeSectionCurves, computeSilhouetteCurves,
    }) || !current()) return;
    {
      const response = blueprintCommand({ name });
      if (response !== NEXT_COMMAND) return response;
    }
    const suggestion = suggestCommands(name, 1)[0];
    log(
      "error",
      `Error: command “${name}” is not implemented yet.` +
        (suggestion ? ` Did you mean ${suggestion.name}?` : ""),
    );
  };
}

/** Publish committed render bindings, while active commands retain their captured session fences. */
export function useParsedCommandDispatcher(domains: DomainRoutes, extensions: CompatibilityRoutes, session: CommandSessionOperations) {
  const dispatch = createParsedCommandDispatcher(domains, extensions, session);
  const current = useRef(dispatch);
  useLayoutEffect(() => { current.current = dispatch; }, [dispatch]);
  return useCallback((...args: Parameters<typeof dispatch>) => current.current(...args), []);
}
