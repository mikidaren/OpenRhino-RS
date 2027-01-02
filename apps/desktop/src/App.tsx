import {useTextAnnotationDialog} from "./app/useTextAnnotationDialog";
import {effectiveCPlaneForPane as textEffectivePlane} from "./viewport/cplane";
import {ExactKernelLockBanner} from "./components/ExactKernelLockBanner";
import {pencilSurfacePrompt} from "./app/pencilSurfacePrompt";
import {createBlankNativeLayerV2} from "./app/blankNativeLayerV2";
import {useScenes} from "./scenes/useScenes";
import {AssetTools,AssetShelf,AssetPanels,Workspace,assetFiles,StudioPane,dockPanels} from "./tomoAsset/host";
import {ScenePanel,SceneTabs} from "./scenes/Scenes";
import {useClearLegacySelectionV2,useExactRootCommandV2} from "./app/useExactRootSelectionRegistrationV2";
import { applyExactLayerPanelActionV2 } from "./app/exactDocumentEditV2"; import { createExactClipboardV2, type ExactClipboardPortsV2 } from "./app/exactClipboardV2"; import { beginExactGumballExtrudeV2 } from "./app/exactGumballExtrudeV2";
import {findNativeLayerV2,resolveExactBlueprintLayerV2} from "./app/exactLayerCreationV2";
import {parseExactPushPullOptionsV2,type ExactPushPullOptionsV2} from "./app/exactPushPullOptionsV2";
import {exactPointDefinitionV2} from "./app/exactPointCatalogV2";
import {exactPointDraftPreviewCurrentV2} from "./app/exactPointCommandV2";
import { beginDirectOrdinaryCopy } from "./app/directOrdinaryCopy";
import { stageBlockDefinitionEdit, stageBlockMemberMove } from "./app/blockDefinitionEdit";
import { repeatCommand } from "./app/commands/dispatch/repeatCommand";
import { useParsedCommandDispatcher } from "./app/commands/dispatch/parsedCommandDispatcher";
import { captureCommandMeshScope,type CaptureCommandMeshScopeInput } from "./app/commands/dispatch/captureCommandMeshScope";
import { admitLegacyFaceRoute,type AdmitLegacyFaceRouteInput } from "./app/commands/dispatch/admitLegacyFaceRoute";
import { captureCommandPackFence,type CaptureCommandPackFenceInput } from "./app/commands/dispatch/captureCommandPackFence";
import { startChainCommand,type StartChainCommandInput } from "./app/commands/dispatch/startChainCommand";
import { routeWorkspaceCommand,type RouteWorkspaceCommandInput } from "./app/commands/dispatch/routeWorkspaceCommand";
import { bindCommandConstructionPlane } from "./app/commands/dispatch/bindCommandConstructionPlane";
import { createGapBudgetR6Pack,createGapR9Pack,createSubdR7Pack,createWaveR8Pack,createLightsPack,createDraftingPack } from "./app/commands/dispatch/compatibilityPacks";
import { dispatchRawCommand } from "./app/commands/dispatch/rawCommandRoutes";
import {createDimensionAnnotation} from "./app/dimensionAnnotation";
import { useCommandSessionStart } from "./app/commands/dispatch/useCommandSessionStart";
import { useInteractiveCommandInput } from "./app/commands/dispatch/useInteractiveCommandInput";
import { parseSketchCopyArrayInput, stageSketchCopyArray, type SketchCopyTransformRecord } from "./rhino/sketchCopyArray";
import { createSubdCommandOperations } from "./app/commands/dispatch/createSubdCommandOperations";
import { createSelectionCommandOperations } from "./app/commands/dispatch/createSelectionCommandOperations";
import { beginCommandLineLease, useCommandDispatch } from "./app/commands/useCommandDispatch";
import {importIndustrialFileB3} from "./app/exactIndustrialImportB3";
import {routeIndustrialExportB3} from "./app/workbenchIndustrialExchangeB3";
import {useExactQuantityWorkbenchV2} from "./app/useExactQuantityWorkbenchV2";
import { useMake2dWorkbenchB1 } from "./app/useMake2dWorkbenchB1";
import { runParsedCommandV2 } from "./app/commands/dispatch/runParsedCommandV2";
import { runNewDocumentCommand } from "./app/commands/dispatch/runNewDocumentCommand";
import { runBoxBatchCommand } from "./app/commands/dispatch/runBoxBatchCommand";
import { runRawProjectCommand } from "./app/commands/dispatch/runRawProjectCommand";
import { runRawExtensionCommand } from "./app/commands/dispatch/runRawExtensionCommand";
import { resolveRawCatalogCommand } from "./app/commands/dispatch/resolveRawCatalogCommand";
import { routeAngle,type AngleInput } from "./app/commands/dispatch/measurement";
import { routeMeasurement,type MeasurementInput } from "./app/commands/dispatch/measurement";
import { routeCanonicalDelete,type CanonicalDeleteInput } from "./app/commands/dispatch/canonicalGuards";
import { routeExtrudeSurface,type ExtrudeSurfaceInput } from "./app/commands/dispatch/surfaceCommands";
import { routeGuardedSubd,type GuardedSubdInput } from "./app/commands/dispatch/guardedSubd";
import { routeCutMeshes,type CutMeshesInput } from "./app/commands/dispatch/cutMeshCommands";
import { routeSelectComponents,type SelectComponentsInput } from "./app/commands/dispatch/componentSelection";
import { routeNativeSubdEdits,type NativeSubdEditsInput } from "./app/commands/dispatch/nativeSubdCommands";
import { routeInteractiveEntry,type InteractiveEntryInput } from "./app/commands/dispatch/interactiveEntry";
import { routePrimitives,type PrimitivesInput } from "./app/commands/dispatch/primitiveCommands";
import { routeCurveSolids,type CurveSolidsInput } from "./app/commands/dispatch/curveSolidCommands";
import { routeTransforms,type TransformsInput } from "./app/commands/dispatch/transformCommands";
import { routeDocumentEdits,type DocumentEditsInput } from "./app/commands/dispatch/documentEdits";
import { routeFileExchange,type FileExchangeInput } from "./app/commands/dispatch/exchangeCommands";
import { routeSelection,type SelectionInput } from "./app/commands/dispatch/selectionCommands";
import { routeSelectionFilters,type SelectionFiltersInput } from "./app/commands/dispatch/selectionFilters";
import { routeMetadata,type MetadataInput } from "./app/commands/dispatch/metadataCommands";
import { routeBlockInstances,type BlockInstancesInput } from "./app/commands/dispatch/blockCommands";
import { routeConstructionPlanes,type ConstructionPlanesInput } from "./app/commands/dispatch/constructionPlaneCommands";
import { routeAnalysis,type AnalysisInput } from "./app/commands/dispatch/analysisCommands";
import { routeMeshRepair,type MeshRepairInput } from "./app/commands/dispatch/meshRepairCommands";
import { routeViewTools,type ViewToolsInput } from "./app/commands/dispatch/viewToolCommands";
import { routeDisplayAids,type DisplayAidsInput } from "./app/commands/dispatch/displayCommands";
import { routeBlueprint,type BlueprintInput } from "./app/commands/dispatch/blueprintCommands";
import { NEXT_COMMAND } from "./app/commands/dispatch/routeResult";
import { useExactWorkbenchV2 } from "./app/useExactWorkbenchV2";
import { dispatchWorkbenchPointV2,useExactPointToolsV2,workbenchOwnsPointSessionV2 } from "./app/useExactPointToolsV2";
import { useGeometryArrival } from "./app/exchange/useGeometryArrival";
import { useGrasshopperExchange } from "./app/exchange/useGrasshopperExchange";
import { useCadFileRead } from "./app/exchange/useCadFileRead";
import { useCadImportPublication } from "./app/exchange/useCadImportPublication";
import { useDxfExport } from "./app/exchange/useDxfExport";
import { useSketchUpExchange } from "./app/exchange/useSketchUpExchange";
import { CadImportControls,ExchangeFilePickers } from "./app/exchange/CadImportControls";
import type { CadImportState } from "./app/exchange/exchangePorts";
import { extrudePlanarSurface,validatePlanarExtrusionSource } from "./core/geometry/extrudePlanarSurface";
import { needsFeatureArgsV2 } from "./app/workbenchFeaturePickerV2";
import { workbenchStepExportV2 } from "./app/workbenchExportOptionsV2";
import type { ConfirmedExactNewV2 } from "./app/projectIngress";
import { createExchangeExport } from "./app/projectExchangeExport";
import { applyLayerHierarchyV2,nativeLayerHierarchyV2 } from "./app/exactLayerHierarchyV2";
import { collectWorkspaceLayers,createLayerPanelActions,inspectWorkspaceLayers,quickWorkspaceLayers,useNativeCurrentLayerV2,workspaceLayerObjectCounts } from "./app/workspaceLayers";
import { createProjectIngress } from "./app/projectIngress";
import { createProjectReplace,createProjectSave } from "./app/projectPersistence";
import { approvePortableProjectReplacement } from "./app/portableProjectReplacement";
import { useLocalProjectAutosave } from "./app/localProjectAutosave";
import { NativeDocumentInspectorV2 } from "./components/NativeDocumentInspectorV2";
import type {AiExactBoxMetresV2} from "./ai/exactAiActionV2";
import {prepareHostExactBoxReviewV2} from "./ai/hostExactBoxReviewV2";
import { exactSaveBlockedByOwnerV2,isExactToolbarArgumentCommandV2 } from "./app/exactAppSessionV2";
import {useExactInteractionRefV2} from "./app/exactPreviewAuthorityV2";
import { isExactCurveV2 } from "./app/exactCurveV2";
import { importExactNative3dmV2 } from "./app/exactNative3dmImportV2";
import { type ColdKernelOpenV2 } from "./app/kernelSessionProjectHostV2";
import { useGlobalKeyboard } from "./app/useGlobalKeyboard";
import type {ViewportCameraActionPort} from "./viewport/viewportCameraActions";
import { runRhinoPlatformShortcut } from "./app/rhinoPlatformShortcutActions";
import type { PackedMixedDxfReceipt } from "./cad/packedMixedDxfReceipt";
import { createPackedViewportCadLeases } from "./viewport/packedCadViewportProof";
import { prepareDrawingExtrusion,type CadDrawingBatch } from "./app/aiDrawingEvidence";
import { readBrandPreference } from "./core/brandStorage";
import {
NAMED_VIEWS_STORAGE_KEY,
loadNamedCPlanes,
saveNamedCPlanes,boundsOfPoints,loadNamedViews,
makeCachedLoader,
cplaneForReference
} from "./app/appHelpers";
import {
  buildBakedTransformedMeshes,
  buildLayerStateApplyPatch,
  collectLayerStateEntries,
  findCourtyardCurvePair,
  nextDefaultLayerStateName,
  nextUniqueObjectName,
  parseLayerStateCommandArgs,
  pickFallbackCurve,
  resolveCurveTransformOptions,
  saveNamedViewsToStorage,
  type CapturedCamera,
  type LegacySnapshot,
  type PendingExplicitEdit,
  type RestoreCameraSignal,
} from "./app/appPureHelpers";
import type { PhysicalEdgePick } from "./viewport/marqueeSelect";
import { stageCurrentLayerMove } from "./app/rhino/currentLayerMove";
import { MAX_ELEVATION_MESHES } from "./ai/selectedElevation";
import { openVisibilityCounts,openVisibilityHint } from "./app/openVisibilityHint";
import { setLayerMask,trimLayerOwners } from "./app/layerMasks";
import { selectedRenderMeshes } from "./app/selectedRender";
import { prepareSelectedMove,selectedMoveLabel } from "./app/selectedMoveReceipt";
import { singleExtrudeProfile } from "./app/rhino/ordinaryCurveEdits";
import { copiedBlockPatch } from "./app/blockCopy";
import { stageBlockAppearance } from "./app/blockAppearance";
import { stageBlockMoves } from "./app/blockMove";
import { stageCurveBlockMoves } from "./app/curveBlockMove";
import { stageGroupGumballRelations } from "./app/groupGumballRelations";
import { cloneCopiedGroups, cloneCopiedBlockInstances } from "./app/groupCopy";
import { affinePointTransform } from "./core/geometry/meshPlacement";
import { useGroupBlockController } from "./app/useGroupBlockController";
import { useGroupEditAppBindings,groupInspectorSummary } from "./app/groupEditGestures";
import { startProtectedObjectPick } from "./app/protectedObjectPick";
import { useObjectClipboard } from "./app/useObjectClipboard";
import { curveTransform } from "./app/curveAffine";
import { blockObjectAxis } from "./viewport/blockObjectAxis";
import { guardBlockCopy } from "./app/guardBlockCopy";
import { beginBlockBatch } from "./app/blockBatch";
import { beginBlockGumball } from "./app/blockGumball";
import { useSubDEdgeFilter } from "./app/useSubDEdgeFilter";
import { useRevolveSubD } from "./rhino/useRevolveSubD";
import { pickChamferLine } from "./rhino/chamferCommand";
import { applyCornerEdit } from "./rhino/cornerEdit";
import { pickFilletLine } from "./rhino/filletCommand";
import { useKnifeStrip } from "./rhino/useKnifeStrip";
import { useMatchSubD } from "./rhino/useMatchSubD";
import { beginCell } from "./rhino/unitCell";
import { applyExactArrayOutcomeV2 } from "./app/exactArrayToolV2";
import { standaloneTargets } from "./app/standaloneTargets";
import { createOrdinaryScaleGuard,type OrdinaryScaleState } from "./app/ordinaryScaleTicket";
import { stageArrayOffsets,stageLegacyArray } from "./app/legacyArray";
import { canMeasureVolume } from "./core/meshVolumeGate";
import { hasClosedSubDCage } from "./app/subDClosure";
import { copiedArchProps } from "./app/copiedArchProps";
import { stageAffineSubDCages } from "./app/affineSubDCages";
import { useLoftSubD } from "./rhino/useLoftSubD";
import { ChunkSuspense as Suspense,endColdStart } from "./app/chunkRecovery";
import { startDefaultKernelRead,type DefaultKernelCommand } from "./app/defaultKernelRead";
import { type ColdKernelOpen,retireColdKernel } from "./app/coldKernelOpen";
import { lazy,useCallback,useEffect,useLayoutEffect,useMemo,useRef,useState,useSyncExternalStore } from "react";
import type { CSSProperties,PointerEvent as ReactPointerEvent } from "react";
import {
Activity,
AlertTriangle,
CheckCircle2,
ChevronLeft,
ChevronRight,
GripVertical,
Keyboard,
Layers,
SlidersHorizontal,
Timer,
} from "lucide-react";
import { stopViewportToolKeys } from "./components/stopViewportToolKeys";
import { useProfileTools,useProfileMaterials,useProfilePushPull,useProfileSubDPicking } from "./app/useProfileTools";
import {curveLayerMaterialRoute,useNativeMaterials,RhinoMaterials} from "./app/nativeMaterials";
import { NO_SKETCHUP_MATERIAL_IDS,useSketchUpMaterialView } from "./app/useSketchUpMaterialView";
import { armLocalComponent,armLocalComponentCreation,localComponentChoice,type LocalComponentCreationScope,type LocalComponentWorkspace } from "./app/localComponentPlacement";
import type { LocalComponentMenu } from "./components/sketchUpTools/SketchupLocalComponents";
import type { SketchUpWorkbenchTrayProps } from "./components/sketchUpTray/SketchUpWorkbenchTray";
import type { SelectionFilterState } from "./components/SelectionFilterBar";
/* Q-8B: keep index-*.js < 700 kB — the 3D viewport (and its Three.js scene
   code) is its own lazy chunk instead of weighing down the entry chunk. */
declare const __CANONICAL_KERNEL__:boolean;
const BlueprintCanvas = lazy(() => import("./components/BlueprintCanvas"));
/* Q-13B: Rhino 9 floating Selection Filter dock (own lazy chunk). */
const SelectionFilterBar = lazy(() => import("./components/SelectionFilterBar"));
const SketchUpWorkbenchTray = lazy(() => import("./components/sketchUpTray/SketchUpWorkbenchTray"));
/* Q-23B: type-only — the runtime Grasshopper importer stays lazy
   (dynamic import in importGrasshopperFile) out of the entry chunk. */
import type { BlueprintCommentGroup } from "./components/BlueprintCanvas";
import { accentBlueprintPreview } from "./app/blueprintLivePreview";
import {
DEFAULT_SUN_STUDY_STATE,
computeSolarPosition,
createSunStudyState, solarRenderAzimuth,
formatSolarTime,
} from "./rhino/sunStudy";
import type { SunStudyState } from "./rhino/sunStudy";
import {projectEnvironment,restoreEnvironment} from "./viewport/hdri";
import {WeatherPanel} from "./render/WeatherPanel";
import { flushSync } from "react-dom";
import CommandBar from "./components/CommandBar";
import { type SketchAxisLock } from "./viewport/sketchAxis";
import { createSketchMoveDirection } from "./app/rhino/sketchMoveDirection";
import { canSketchPullReplace } from "./viewport/sketchKeys";
import type { ActivePromptState } from "./components/CommandBar";
import { contextTargetCommands,planContextTarget,type ContextPlan } from "./viewport/contextTarget";
import type { FrontHit } from "./viewport/frontContextHit";
import type { ViewportContextPosition } from "./viewport/viewportContext";
import { RhinoLeftSidebar,RhinoTopToolbar } from "./components/RhinoToolbars";
import type { RibbonTabId } from "./components/RhinoToolbars";
import { SUPER_LINE } from "./rhino/sketchSuperLine";
import RhinoStatusBar from "./components/RhinoStatusBar";
import { RhinoDockResizeHandle, RhinoLeftDockFrame } from "./components/RhinoDockResizeHandle";
import { RhinoRightPanelRail, rhinoRailPanelInitiallyEnabled } from "./components/RhinoRightPanelRail";
import { useRhinoDockWidths } from "./viewport/useRhinoDockWidths";
import { WorkspaceMenu } from "./app/WorkspaceMenu";
import { SkipToStandard } from "./components/SkipToStandard";
import { planarMeshNormal } from "./viewport/gumball";
import type { SurfaceExtrudeHost } from "./viewport/surfaceExtrude";
import {
WORLD_TOP_CPLANE
} from "./viewport/cplane";
import type { CPlaneState } from "./viewport/cplane";
import { DeferredPanel } from "./components/DeferredPanel";
import { EngineeringLauncher } from "./engineering/EngineeringLauncher";
import {useDxfCaseOverlay} from "./bim/dxfCaseOverlay"; import { useNativeTomoAIHost } from "./app/useNativeTomoAIHost";
import { useDwgFloorUnderlays } from "./app/useDwgFloorUnderlays";
import { NativeTomoAIPanel, useNativeTomoAI } from "./components/NativeTomoAIPanel";
import type { TomoAIPromptSignal } from "./components/TomoAIPanel";
import { createImportedDrawingSheetSession } from "./ai/importedDrawingSheetSession";
import type { NamedViewBookmark } from "./components/NamedViewsPopover";
/* Q-20B: Rhino 9 floating Sun & Shadow Study panel (own lazy chunk, so
   SunStudyPanel-*.js splits out of the entry bundle). The pure solar
   engine in rhino/sunStudy is tiny and dependency-free, so App imports
   it statically for the live render sync. */
const SunStudyPanel = lazy(() => import("./components/SunStudyPanel"));
const ViewportContextMenu = lazy(() => import("./components/ViewportContextMenu"));
const MiddleMousePopup = lazy(() => import("./components/MiddleMousePopup"));
const SketchupToolStrip = lazy(() => import("./components/SketchupToolStrip").then((m) => ({ default: m.SketchupToolStrip })));
const SketchupTopToolbar = lazy(() => import("./components/SketchupChrome").then((m) => ({ default: m.SketchupTopToolbar })));
const SketchupStatus = lazy(() => import("./components/SketchupChrome").then((m) => ({ default: m.SketchupStatus })));
const KineticTimeline = lazy(() => import("./components/KineticTimeline"));
const NamedViewsPopover = lazy(() => import("./components/NamedViewsPopover"));
const TomoAIPanel = lazy(() => import("./components/TomoAIPanel"));
const LayoutSheetView = lazy(() => import("./components/LayoutSheetView"));
const DimensionSettingsDialog=lazy(()=>import("./components/DimensionSettingsDialog"));
/* Q-25B/Q-25: Make2D/Contour/Section/Silhouette engines are lazy-loaded
   via the cached dynamic import of ./viewport/lazyViewportOps inside
   executeParsed. Only the erased type import remains static; the sync
   layout-sheet initializer value is inlined below (same values as
   defaultLayoutSheet) so App never statically imports drafting. */
import type { DraftingAnnotation,LayoutSheet } from "./viewport/drafting";
import { exactLayoutGeometryV2 } from "./app/exactLayoutGeometryV2";
import {useBim,focusBody} from "./bim/useBim";
import { ExactArchInspector, ExactRhinoStatusBar, ExactViewport3D, countStatusObjectsOutsideExactV2 } from "./app/ExactWorkbenchReadersV2";
import { retainedExportNotice } from "./cad/retainedExportNotice";
import type { ImportBounds } from "./cad/importArrival";
import { mixedGroupPick } from "./rhino/mixedGroupPick";
import { releaseLayerIsolation,stageLayerIsolation,type LayerIsolationState } from "./cad/layerIsolation";
import {
DEFAULT_ARCH_LEVELS,
DEFAULT_RHINO_OPTIONS,
defaultArchProps,
deleteSubObjectFaceLocal,
insetFaceLocal,resizeMeshToDimensions
} from "./rhino/arch";
import { useWallCutPreference,wallCutPreference } from "./rhino/wallCutPreference";
import { isCurrentViewportGesture,subscribeViewportInteractionTransition,useViewportInteractionProfile,viewportInteractionGeneration,viewportInteractionProfile } from "./rhino/interactionPreference";
import { retireWorkspaceInteractionDraft } from "./rhino/workspaceInteractionDraft";
import {
computeMeshStats,extrudeCurveLocal,
getCatalog,
isTauriRuntime,transformMeshLocal
} from "./api/bridge";
import { sketchPullOwner } from "./app/rhino/faceEditOwner";
import { EMPTY_WALL_OBSTACLES,type WallScope } from "./app/rhino/wallHole";
import { legacyExactAuthoringNotice,useWallPreview } from "./app/rhino/useWallPreview";
import { makeRectangleSurface } from "./core/geometry/rectangleSurface";
import { makeCircleSurface } from "./core/geometry/circleSurface";
import { createSketchRectangleRegionStore } from "./app/rhino/sketchRectangleRegionStore";
import { createSketchRectanglePicker } from "./app/rhino/sketchRectanglePicker";
import { createSketchRectangleDividerEditor } from "./app/sketchRectangleDividerEdit";
import { beginFaceCopy,captureFacePick,editableFaceSource } from "./app/rhino/pushPullEdit";
import { armSketchPushPull } from "./app/rhino/sketchPushPull";
import type { SketchPullHost } from "./viewport/sketchPullInput";
import { formatMeasurement } from "./core/measurement";
// Settings must remain accessible after an open tab outlives a deployment.
const RhinoOptionsModal = lazy(() => import("./components/RhinoOptionsModal"));
const RhinoLayerPanel = lazy(() =>
  import("./components/RhinoLayerPanel").then((m) => ({ default: m.RhinoLayerPanel })),
);
const RhinoLayerStatePanel = lazy(() =>
  import("./components/RhinoLayerStatePanel").then(m => ({default:m.RhinoLayerStatePanel})),
);
/* Q-24B: Plug-in Manager modal is LAZY-LOADED so it and the plug-in
   engines stay out of the entry chunk (index-*.js < 700 kB). */
const PluginManagerModal = lazy(() => import("./components/PluginManagerModal"));
/* Q-21B: type-only import (erased at build) — the runtime layer-state
   manager is lazy-loaded via dynamic import() below. */
import type { LayerStateEntry,SavedLayerState } from "./rhino/layerStates";
import {readProjectSnapshot} from "./app/readProjectSnapshot";
import { DocumentStore,type DocumentUndoScope } from "./app/documentStore";
import { createOpenGate,rustProjectProtected } from "./app/projectOpen";
/* Q-16B: type-only import (erased at build) — the runtime serializer is
   lazy-loaded via dynamic import() below so the entry chunk stays small. */
import type { Tomo3DCommentGroup } from "./core/projectIO";
import type { ReferenceImage } from "./core/referenceImage";
const ReferenceImagesPanel = lazy(() => import("./components/ReferenceImagesPanel").then((m) => ({ default: m.ReferenceImagesPanel })));
/* Q-25B: the SubD runtime (Catmull-Clark engine + Rhino 7 suite re-exported
   via `./core/geometry/subd`) is lazy-loaded through the cached dynamic
   `loadSubdModule()` helper below so it stays out of the entry chunk
   (`index-*.js` < 600 kB). Only the erased type import remains static. */
import type { SubDCage } from "./core/geometry/subd";
import type { ClippingPlaneConfig } from "./viewport/controlPoints";
/* Q-25B: rhino8 clipping/CPlane engines are lazy-loaded via a cached
   dynamic import inside executeParsed (all uses are command branches). */
import type { ClippingSectionState } from "./viewport/rhino8";
/* Q-25B/Q-25: mesh-repair/reduce engines are lazy-loaded via the cached
   dynamic import of ./viewport/lazyViewportOps inside executeParsed.
   Only the erased type import remains static; the sync overlay
   initializer value is inlined below (same values as
   DEFAULT_ANALYSIS_OVERLAYS) so App never statically imports it. */
import type { AnalysisOverlayState } from "./viewport/analysisModes";
import { createSceneLight,type SceneLight } from "./core/sceneLightModel";
import {effectiveSceneLight,editableSceneLight,lightLayerIdentity,replaceSceneLight,stageSceneLightRows,subscribeSceneLightSelection} from "./app/sceneLightHost";
import {lightFromPlacement,routeSceneLightCommand} from "./app/sceneLightCommands";
import {SceneLightInspector} from "./components/SceneLightInspector";
import { useWorkspaceUiScale } from "./viewport/useWorkspaceUiScale";
import type { UvMappingMode } from "./viewport/uvMapping";
import {
DEFAULT_MMB_COMMANDS,
RHINO_COMMAND_CATALOG,
formatCommandOptions,resolveCommandInput,routeRhinoZoom,type ParsedCommand
} from "./rhino/commands";
import {
computeDimmedIdsForEditMode,
expandSelectionForGroupsAndBlocks,
labelForEditContext,
} from "./rhino/groupEdit";
import {
applyInteractivePoint,componentScale1D,
computeInteractivePreview,
finishInteractiveSession,scaleMeshAlongAxis,
scaleCurveAlongAxis,
shouldCommitDefaultOnEmptyEnter,
startInteractiveSession, startDotLabelEdit,startDimensionBaselineEdit,
updateInteractiveSelection
} from "./rhino/interactive";
import { polarTransforms } from "./rhino/polarCopies";
import type { SessionStepOutcome } from "./rhino/interactive";
import { interactiveAffine } from "./rhino/interactiveAffine";
import { includesCurveTargets,editCurves,unsupportedScale2D } from "./rhino/translateCurves";
import { surfaceExtrusionArgs } from "./rhino/surfaceExtrusionArgs";
import { t } from "./i18n";
import type { AppLanguage } from "./i18n";
import type {
ArchLevelDef,
ArchObjectProps,
BlueprintGraph,
CameraPreset,
CommandLogEntry,
CurveData,
DisplayMode,
EvaluationResult,
GumballMode,
GumballTransformDelta,
InteractiveSessionState,
OsnapFilters,
NodeSpec,
PinValue,
RhinoOptionsState,
SubObjectSelection,TriMeshData,
Vec3,
ViewportLayout
} from "./types/blueprint";
import { DEFAULT_OSNAP_FILTERS } from "./types/blueprint";
import type {
AidKey,
CurveTransformOptions,
DockTab,
DocSnapshot,
KeyboardActions,
LayoutMode,
LayerState,
ModelState,
Pt,
} from "./app/types";
import { readLayoutPreference,rememberLayoutPreference } from "./app/layoutPreference";
import { createWorkspaceLayoutLink,finishWorkspaceSplitter,workspaceSplitterRatioAt,type WorkspaceSplitterPress } from "./app/workspaceLayoutLink";
import {
DEFAULT_AIDS,
EMPTY_GRAPH,isWorkspaceTemplateLayers,workspaceTemplateLayers,
LAYER_PALETTE,
MESH_COLORS
} from "./app/constants";
import {
clone,findOptString,
fmt2,
fmtVec,rgbCss,
uid
} from "./app/sceneHelpers";
import { updateMeshIds } from "./viewport/selectionGesture";
import { blockMemberIndex } from "./core/projectRelations";
import { draftingVisibleGeometry } from "./app/draftingVisibility";
import { translateAnnotation, translateSceneLight } from "./app/auxiliaryObjectEdit";
import { fillCurveSlot } from "./core/blueprint/fillCurveSlot";
import { blueprintMovePreviewNodesV2,useBlueprintPreviewMoveV2,type BlueprintMoveHistoryV2 } from "./app/useBlueprintPreviewMoveV2";
import { prepareExactBlueprintBakeV2,resolveExactBlueprintBakeSelectionV2,type ExactBlueprintBakeSelectionV2 } from "./core/blueprint/exactBlueprintBakeV2";
import { useBlueprintRuntime } from "./app/useBlueprintRuntime";
import { useRhinoOptions } from "./app/useRhinoOptions";
import { createModelOptionsRef,optionsWithModelUnits,prepareModelOptionsUiChange } from "./app/modelUnits";
const ShortcutsPanel = lazy(() => import("./app/ShortcutsPanel"));
const WorkspaceShortcutsDialog = lazy(() => import("./app/WorkspaceShortcutsDialog"));
/* ------------------------------------------------------------------ */
/* NamedView camera bookmarks (Rhino 9 `NamedView`)                    */
/* ------------------------------------------------------------------ */
/* ------------------------------------------------------------------ */
/* Rhino 6 groups / block instances / history / named CPlanes          */
/* ------------------------------------------------------------------ */
/* ------------------------------------------------------------------ */
/* Q-25B: cached lazy loader for the SubD engine chunk. The module is
   fetched on first SubD command (and warmed on mount below); the sync
   control-point callback reads `subdModuleCache` once it has landed. */
/* ------------------------------------------------------------------ */

type SubdModule = typeof import("./core/geometry/subd");
let subdModulePromise: Promise<SubdModule> | null = null;
let subdModuleCache: SubdModule | null = null;

function loadSubdModule(): Promise<SubdModule> {
  if (!subdModulePromise) {
    subdModulePromise = import("./core/geometry/subd").then((mod) => {
      subdModuleCache = mod;
      return mod;
    });
  }
  return subdModulePromise;
}

/* Q-25B: generic cached lazy loaders for the remaining heavy engines whose
   only App uses live inside the async executeParsed command executor. */

/* Q-25: single lazy barrel (never statically imported) so drafting.ts and
   analysisModes.ts stay out of the entry chunk with no Vite
   static+dynamic import warnings. */
const loadLazyViewportOps = makeCachedLoader(() => import("./viewport/lazyViewportOps"));
const loadRhino8Module = makeCachedLoader(() => import("./viewport/rhino8"));

/* ------------------------------------------------------------------ */
/* App                                                                 */
/* ------------------------------------------------------------------ */

const loadSketchUp = () => import("./cad/readSkp");
const exactStepIssue = "STEP export does not preserve exact solids. Use Save to preserve the B-Rep.";
const tomo3dmLabel = "TOMO 交换格式（非 Rhino 原生 3DM） / TOMO exchange (not native Rhino 3DM)";

export default function App() {
  const [workspaceLayoutBoot] = useState(() => {
    const baseline = {mode:readLayoutPreference(),ratio:0.68};
    const link = createWorkspaceLayoutLink(import.meta.env.VITE_TOMO_WORKSPACE_LAYOUT_PREFS === "1",
      viewportInteractionProfile(),baseline,()=>window.localStorage);
    return {link,live:link?.initial??baseline};
  });
  const workspaceLayoutLink=workspaceLayoutBoot.link;
  const [layoutMode, setLayoutMode] = useState<LayoutMode>(workspaceLayoutBoot.live.mode);
  const [rendering,setRendering]=useState(false);
  const [renderMenuCmd,setRenderMenuCmd]=useState<{id:number;kind:import("./render/RenderPane").RenderMenuCommandKind}|undefined>();
  const dispatchRenderMenu=(kind:import("./render/RenderPane").RenderMenuCommandKind)=>{chooseWorkspaceLayoutButton("split",true);setRenderMenuCmd(old=>({id:(old?.id??0)+1,kind}));};
  const renderCamera=useRef<import("./render/studio").CameraSource|null>(null);
  const inRender=rendering&&layoutMode!=="blueprint";
  const layoutModeRef=useRef(layoutMode);
  layoutModeRef.current=layoutMode;
  const [catalog, setCatalog] = useState<NodeSpec[]>([]);
  const [status, setStatus] = useState("Ready");
  const {
    graph, graphRef, changeGraph, result, resultRef, replaceResult,
    compiling, autoEval, setAutoEval, compileGraph,
  } = useBlueprintRuntime(setStatus);
  const [selectedNodeId, setSelectedNodeId] = useState<string | null>(null);
  /* Q-23B: Blueprint comment groups owned here so Grasshopper imports and
     project opens can load them into the editor; BlueprintCanvas reports
     manual edits back through onCommentGroupsChange. */
  const [blueprintCommentGroups, setBlueprintCommentGroups] = useState<BlueprintCommentGroup[]>([]);

  const [displayMode, setDisplayMode] = useState<DisplayMode>("shaded");
  /* Wave R6-4c: CurvatureGraph / Dir / ShowEdges analysis overlays */
  /* Q-25: same values as DEFAULT_ANALYSIS_OVERLAYS in analysisModes,
     inlined so App does not statically import the lazy chunk. */
  const [analysisOverlays, setAnalysisOverlays] = useState<AnalysisOverlayState>({
    curvatureGraph: false,
    dir: false,
    dirFlip: false,
    nakedEdges: false,
  });
  const analysisOverlaysRef = useRef(analysisOverlays);
  analysisOverlaysRef.current = analysisOverlays;
  const [cameraPreset, setCameraPreset] = useState<CameraPreset>("perspective");
  const [referenceImages, setReferenceImages] = useState<ReferenceImage[]>([]);
  const referenceImagesRef = useRef<ReferenceImage[]>([]);
  const referenceEpochRef = useRef(0);
  const [referencesOpen, setReferencesOpen] = useState(false);
  const [activeReferenceId, setActiveReferenceId] = useState<string | null>(null);
  const [focusReference, setFocusReference] = useState<{ seq: number; image: ReferenceImage }>();
  const referenceFileInputRef = useRef<HTMLInputElement>(null);
  const replaceReferenceImages = useCallback((images: ReferenceImage[]) => {
    // Snapshots share immutable image metadata and data URLs.
    for (const image of images) {
      Object.freeze(image.origin);
      Object.freeze(image);
    }
    Object.freeze(images);
    referenceImagesRef.current = images;
    setReferenceImages(images);
  }, []);
  const [viewportLayout, setViewportLayout] = useState<ViewportLayout>("single");
  // Only explicit workspace choices persist, never automatic reveals (GH, references, projects).
  const chooseLayout = (mode: LayoutMode) => {
    setLayoutMode(mode);
    rememberLayoutPreference(mode);
  };
  const [ribbonTab, setRibbonTab] = useState<RibbonTabId>("Standard");
  const [fitSignal, setFitSignal] = useState(0);
  const [importFocus, setImportFocus] = useState<{revision:number; bounds:ImportBounds} | null>(null);
  const [fitSelectedSignal, setFitSelectedSignal] = useState(0);

  const [aids, setAids] = useState<ModelState>(DEFAULT_AIDS);
  /* Q-13B: Rhino 9 Selection Filter state + floating dock visibility. */
  /* Same value as DEFAULT_SELECTION_FILTER in SelectionFilterBar;
     inlined so App does not statically import the lazy dock chunk. */
  const [selectionFilter, setSelectionFilter] = useState<SelectionFilterState>({
    enabled: true,
    curves: true,
    surfaces: true,
    subd: true,
    meshes: true,
    annotations: true,
    lights: true,
    subObjects: true,
  });
  const [selectionFilterOpen, setSelectionFilterOpen] = useState(false);
  const selectionFilterRef = useRef(selectionFilter);
  selectionFilterRef.current = selectionFilter;
  const selectionFilterOpenRef = useRef(selectionFilterOpen);
  selectionFilterOpenRef.current = selectionFilterOpen;
  /* Q-20B: Rhino 9 Sun & Shadow Study state + floating panel visibility. */
  const [sunStudyState, setSunStudyState] = useState<SunStudyState>(() => ({
    ...DEFAULT_SUN_STUDY_STATE,
  }));
  const [sunStudyOpen, setSunStudyOpen] = useState(false);
  const sunStudyStateRef = useRef(sunStudyState);
  sunStudyStateRef.current = sunStudyState;
  const sunStudyOpenRef = useRef(sunStudyOpen);
  sunStudyOpenRef.current = sunStudyOpen;
  const {
    rhinoOptions:deviceRhinoOptions,
    setRhinoOptions,
    rhinoOptionsRef:deviceRhinoOptionsRef,
    optionsOpen,
    setOptionsOpen,
    optionsSection,
    setOptionsSection,
  } = useRhinoOptions();
  const [archPropsMap, setArchPropsMap] = useState<Record<string, ArchObjectProps>>({});
  const [levels] = useState<ArchLevelDef[]>(() => clone(DEFAULT_ARCH_LEVELS));
  const [subObjectSelection, setSubObjectSelection] = useState<SubObjectSelection | null>(null);
  const { nativeSubDSelection, physicalEdgeSelection, setPhysicalEdgeSelection, physicalEdgeRef,
    subDSelectionMode, setSubDSelectionMode, subDPostSelectKind, setSubDPostSelectKind, nativeSubDSelectionRef,
    softCreasePreview, setSoftCreasePreview, softCreaseAbort, chainRef, subDPostSelectRef,
    syncNativeSubDSelection, stopSubDPostSelect,
    sketchUpTrayOpen, setSketchUpTrayOpen, sketchUpTrayPinned, setSketchUpTrayPinned, sketchUpTrayFocus,
    sketchUpTrayTrigger, sketchUpTrayOpenSections, setSketchUpTrayOpenSections, sketchUpTrayClosedSections,
    setSketchUpTrayClosedSections, toggleSketchUpTray, closeSketchUpTray, showSketchUpTraySection,
    pendingPushPull } = useProfileTools();

  const [captureSignal, setCaptureSignal] = useState(0), sheetCapture = useRef<((url:string)=>void) | null>(null);
  const [cursorPos, setCursorPos] = useState<[number, number, number]>([0, 0, 0]);
  /* Wave L: PointsOn grips, ClippingPlane section cut, Turntable orbit */
  const [pointsOn, setPointsOn] = useState(false);
  const [clippingPlane, setClippingPlane] = useState<ClippingPlaneConfig>({
    enabled: false,
    axis: "z",
    position: 18,
    flip: false,
  });
  /* Wave R8-1B: Rhino 8 named ClippingSections (+ linked drawings) */
  const [clippingSections, setClippingSections] = useState<ClippingSectionState[]>([]);
  const [selectedClippingSectionId, setSelectedClippingSectionId] = useState<string | null>(null);
  const [turntable, setTurntable] = useState(false);
  /* Wave R6-6B1: Rhino 6 scene lights + UV texture mapping */
  const [sceneLights, setSceneLights] = useState<SceneLight[]>([]);
  const [selectedLightId, setSelectedLightId] = useState<string | null>(null);
  const [uvMappings, setUvMappings] = useState<Record<string, UvMappingMode>>({});
  const [mappingWidgetVisible, setMappingWidgetVisible] = useState(false);
  /* Wave C-1I: native CAD (.dxf/.dwg) import dialog + hidden file picker. */
  // Creating new retained references is an import pilot. Opening certified
  // references in issued projects uses the existing read-only viewport.
  const retainedDxfEnabled = import.meta.env.VITE_RETAINED_DXF_LINES === "1";
  const automaticSheetReadout = import.meta.env.VITE_TOMO_AUTOMATIC_SHEET_READOUT === "1";
  const retainedCadClaim = useRef<object | null>(null);
  const [cadImportModalState, setCadImportModalState] = useState<CadImportState | null>(null);
  const cadRead = useRef<AbortController | null>(null);
  const aiCadBatch = useRef<CadDrawingBatch|null>(null);
  useEffect(() => () => cadRead.current?.abort(), []);
  const cadFileInputRef = useRef<HTMLInputElement | null>(null);
  /* Wave SKP-4: SketchUp (.skp) picker + in-flight import abort handle.
     openskp stays out of the entry chunk: readSkp/skpExchange are only
     reached via dynamic import() inside the handlers below. */
  const skpFileInputRef = useRef<HTMLInputElement | null>(null);
  const skpAbortRef = useRef<AbortController | null>(null);
  useEffect(() => () => skpAbortRef.current?.abort(), []);

  /* Wave R6-3a: construction plane, groups, block instances, named CPlanes */
  const [cplane, setCplane] = useState<CPlaneState>(WORLD_TOP_CPLANE);
  const groupBlock = useGroupBlockController();
  const { groups, setGroups, blocks, setBlocks, groupEditCtx, setGroupEditCtx, groupEditCtxRef,
    groupsRef, blocksRef, blockInstancesRef, blockObjectMapRef, historyLinksRef,
    clipboardRef, clipboardBlockLinksRef, applyRelations, restoreRelations,
    attachAndSyncNewBlockObjects } = groupBlock;
  const [namedCplanes, setNamedCplanes] = useState<Record<string, CPlaneState>>(() => loadNamedCPlanes());

  const [documentStore] = useState(() => new DocumentStore<LegacySnapshot>(deviceRhinoOptions.units));
  // Geometry uses a synchronous external-store snapshot. Never render a cut
  // stored in the preceding project even if local view state lags a frame.
  const [clippingViewSession, setClippingViewSession] = useState(() => documentStore.session);
  const clippingViewIsCurrent = clippingViewSession === documentStore.session;
  const packedDxfProofSession=useRef<object|null>(null);
  const packedDxfProofLease=useMemo(createPackedViewportCadLeases,[]);
  const packedDxfProofEnabled=import.meta.env.VITE_EXPERIMENTAL_PACKED_TOP_DXF_SNAPS==="1";
  const mixedPackedDxfEnabled=packedDxfProofEnabled&&import.meta.env.VITE_EXPERIMENTAL_PACKED_MIXED_DXF_SNAPS==="1";
  const mixedDxfProof=useRef<{session:object;receipt:PackedMixedDxfReceipt}|null>(null);
  const mixedDxfVisibility=useRef<{ids:readonly string[];hidden:ReadonlySet<string>}|null>(null);
  const [drawingSheetFiles] = useState(() => createImportedDrawingSheetSession(
    () => ({
      session:documentStore.session,revision:documentStore.revision,marker:documentStore.marker,graph:graphRef.current,
    }),
    async (bytes,signal) => (await import("./ai/readBrowserDrawingSheet")).readBrowserDrawingSheet(bytes,signal),
  ));
  useEffect(() => {
    if (!automaticSheetReadout) return;
    const stop=documentStore.subscribe(drawingSheetFiles.expireOnDocumentChange);
    return () => { stop();drawingSheetFiles.invalidate(); };
  },[automaticSheetReadout,documentStore,drawingSheetFiles]);
  const closeCadImport = useCallback(() => {
    cadRead.current?.abort();
    retainedCadClaim.current=null;
    drawingSheetFiles.cancelPending();
    setCadImportModalState(null);
  }, [drawingSheetFiles]);
  const {sceneMeshes, sceneCurves, hiddenMeshIds, hiddenCurveIds, deletedMeshIds, cadLineReferences, modelUnits, exactRegistry:renderRegistry} =
    useSyncExternalStore(documentStore.subscribe, documentStore.getSnapshot);
  const rhinoOptions=useMemo(()=>optionsWithModelUnits(deviceRhinoOptions,modelUnits),[deviceRhinoOptions,modelUnits]);
  const rhinoOptionsRef=useMemo(()=>createModelOptionsRef(documentStore,deviceRhinoOptionsRef),[documentStore,deviceRhinoOptionsRef]);
  const {sceneMeshesRef, sceneCurvesRef, hiddenMeshIdsRef, hiddenCurveIdsRef, deletedMeshIdsRef, exactRegistry} = documentStore.refs;
  const [annotations, setAnnotations] = useState<DraftingAnnotation[]>([]);
  const [selectedAnnotationId, setSelectedAnnotationId] = useState<string | null>(null);
  const [layoutOpen, setLayoutOpen] = useState(false),[dimensionSettingsOpen,setDimensionSettingsOpen]=useState(false);
  /* Q-25: same values as defaultLayoutSheet() in drafting, inlined so
     App does not statically import the lazy chunk. */
  const [blankLayoutSheet] = useState<LayoutSheet>(() => ({
    paperSize: "A4",
    project: "TOMO3D Project",
    scale: "1:100",
    date: new Date().toISOString().slice(0, 10),
    drawingNo: "A-101",
    details: [{ id: "detail-1", name: "Detail 1", view: "top", scale: 100 }],
  }));
  const [layoutSheet, setLayoutSheet] = useState(blankLayoutSheet);
  const [lockedMeshIds, setLockedMeshIds] = useState<string[]>([]);
  const [selectedMeshIds, setSelectedMeshIds] = useState<string[]>([]);
  const [selectedCurveIds, setSelectedCurveIds] = useState<string[]>([]);
  const [lockedCurveIds, setLockedCurveIds] = useState<string[]>([]);
  useEffect(() => () => softCreaseAbort.current?.abort(),
    [sceneMeshes, nativeSubDSelection, hiddenMeshIds, lockedMeshIds, deletedMeshIds]);
  const [layers, setLayers] = useState(() => workspaceTemplateLayers(viewportInteractionProfile()));
  const [activeLayer, setActiveLayer] = useState("Default");
  /* Named layer states belong to the open project, not browser preferences. */
  const [savedLayerStates, setSavedLayerStates] = useState<SavedLayerState[]>([]);
  /* Q-24B: Plug-in Manager open state + enabled plug-in count for the
     status-bar Plugins chip (officials default to enabled = 5). */
  const [pluginManagerOpen, setPluginManagerOpen] = useState(false);
  const [enabledPluginCount, setEnabledPluginCount] = useState<number | undefined>(undefined);

  const [logs, setLogs] = useState<CommandLogEntry[]>([]);
  const [activePrompt, setActivePrompt] = useState<(ActivePromptState & {
    surfaceDrawing?: {
      session: InteractiveSessionState;
      rim: Pt[];
      height(point: Pt): number;
      current(): boolean;
      pick(point: Pt): void;
    };
  }) | null>(null);
  const [lastCommand, setLastCommand] = useState<string | null>(null);
  const [focusRequest, setFocusRequest] = useState<{ seq: number; seedText?: string } | undefined>(undefined);

  const [viewportMenu, setViewportMenu] = useState<(ViewportContextPosition & {
    context?: { plan: ContextPlan; session: object; revision: number };
  }) | null>(null);
  const closeViewportMenu = useCallback(() => setViewportMenu(null), []);
  const [mmbOpen, setMmbOpen] = useState(false);
  const [mmbPosition, setMmbPosition] = useState({ x: 160, y: 140 });
  const [mmbPinned, setMmbPinned] = useState(false);

  /* ---- Rhino 9 `NamedView` camera bookmarks ---- */
  const [namedViews, setNamedViews] = useState<NamedViewBookmark[]>(() => loadNamedViews());
  const [namedViewsOpen, setNamedViewsOpen] = useState(false);
  const [restoreCameraSignal, setRestoreCameraSignal] = useState<RestoreCameraSignal | null>(null);
  const captureCameraRef = useRef<(() => CapturedCamera | null) | null>(null);
  /* Wave R9-1B: TomoAI assistant panel (TomoAI / AI / Tomo3DAI). */
  const [tomoAIOpen, setTomoAIOpen] = useState(false);
  const [tomoAISignal, setTomoAISignal] = useState<TomoAIPromptSignal | null>(null);
  const tomoAISignalSeqRef = useRef(0);
  const namedViewSeqRef = useRef(0);
  const namedViewsOpenRef = useRef(false);
  const inheritedNamedViewsRef = useRef(namedViews);
  const namedViewsRef = useRef(namedViews);

  const [shortcutsOpen, setShortcutsOpen] = useState(false);
  const [diagnosticsExpanded, setDiagnosticsExpanded] = useState(false);
  useEffect(() => {
    if (result?.diagnostics.some((d) => /error|fatal/i.test(d.severity))) {
      setDiagnosticsExpanded(true);
    }
  }, [result]);
  const [rightDockOpen, setRightDockOpen] = useState(() => viewportInteractionProfile() !== "sketchup" && rhinoRailPanelInitiallyEnabled("Layers"));
  const [dockTab, setDockTab] = useState<DockTab>(() => viewportInteractionProfile() === "sketchup" ? "properties" : "layers");
  const [interactiveSession, setInteractiveSession] = useState<InteractiveSessionState | null>(null);
  const localComponentPlacement = useRef<{ mode:InteractiveSessionState; lease:NonNullable<ReturnType<typeof armLocalComponent>> }|null>(null);
  const [hoverPoint, setHoverPoint] = useState<Pt>([0, 0, 0]);
  const [osnapFilters, setOsnapFilters] = useState<OsnapFilters>({
    end: true,
    near: true,
    point: true,
    mid: true,
    cen: true,
    int: false,
    perp: false,
    tan: false,
    quad: false,
    grid: true,
  });
  const [splitRatio, setSplitRatio] = useState(workspaceLayoutBoot.live.ratio);
  const [kineticOpen, setKineticOpen] = useState(false);
  const [newLayerName, setNewLayerName] = useState("");

  /* ---- refs mirrored for use inside command handlers ---- */
  const lockedMeshIdsRef = useRef(lockedMeshIds);
  lockedMeshIdsRef.current = lockedMeshIds;
  const selectedMeshIdsRef = useRef(selectedMeshIds);
  selectedMeshIdsRef.current = selectedMeshIds;
  const selectedCurveIdsRef = useRef(selectedCurveIds);
  selectedCurveIdsRef.current = selectedCurveIds;
  const lockedCurveIdsRef = useRef(lockedCurveIds);
  lockedCurveIdsRef.current = lockedCurveIds;
  const layersRef = useRef(layers);
  layersRef.current = layers;
  const savedLayerStatesRef = useRef<SavedLayerState[]>([]);
  savedLayerStatesRef.current = savedLayerStates;
  const activeLayerRef = useRef(activeLayer), activeLayerVersion=useRef(0);
  activeLayerRef.current = activeLayer;

  const interactiveSessionRef = useRef<InteractiveSessionState | null>(null);
  interactiveSessionRef.current = interactiveSession;
  const sketchAxisLock = useRef<SketchAxisLock | null>(null);
  const viewportElevatorRef=useRef<import("./viewport/rhinoPointModifiers").ViewportElevatorHandle|null>(null);
  const sketchMoveDirection = useMemo(createSketchMoveDirection, []);
  const hoverPointRef = useRef<Pt>([0, 0, 0]);
  hoverPointRef.current = hoverPoint;
  const aidsRef = useRef(aids);
  aidsRef.current = aids;
  const archPropsMapRef = useRef(archPropsMap);
  archPropsMapRef.current = archPropsMap;
  /* Drafting annotations + hatch pattern scale (R6-5B). */
  const annotationsRef = useRef<DraftingAnnotation[]>(annotations);
  annotationsRef.current = annotations;
  /* Wave R6-9A mirrors so workflowCommandsR69 can read layout/camera/display state. */
  const layoutSheetRef = useRef<LayoutSheet>(layoutSheet);
  const writeLayoutSheet = useCallback((next: LayoutSheet) => {
    layoutSheetRef.current = next;
    setLayoutSheet(next);
  }, []);
  const bindDocumentLayout = useCallback((session: object) => {
    const current = () => documentStore.session === session;
    return {
      current,
      write: (next: LayoutSheet | ((sheet: LayoutSheet) => LayoutSheet)) => {
        if (!current()) return;
        writeLayoutSheet(typeof next === "function" ? next(layoutSheetRef.current) : next);
      },
      show: (open: boolean) => { if (current()) setLayoutOpen(open); },
    };
  }, [documentStore, writeLayoutSheet]);
  const layoutPanelActions = bindDocumentLayout(documentStore.session);
  const viewportLayoutRef = useRef(viewportLayout);
  viewportLayoutRef.current = viewportLayout;
  const cameraPresetRef = useRef(cameraPreset), activeModelPaneRef=useRef<CameraPreset>(cameraPreset);
  cameraPresetRef.current = cameraPreset;
  const displayModeRef = useRef(displayMode);
  displayModeRef.current = displayMode;
  const lastNonXRayModeRef = useRef<DisplayMode>("shaded");
  const lastSketchCopyRef = useRef<SketchCopyTransformRecord | null>(null);
  const hatchSpacingRef = useRef(1);
  const subObjectRef = useRef<SubObjectSelection | null>(null);
  const osnapFiltersRef = useRef(osnapFilters);
  osnapFiltersRef.current = osnapFilters;
  const splitRatioRef = useRef(splitRatio);
  splitRatioRef.current = splitRatio;
  const readWorkspaceLayout=useCallback(()=>({mode:layoutModeRef.current,ratio:splitRatioRef.current}),[]);
  const showWorkspaceLayout=useCallback((next:ReturnType<typeof readWorkspaceLayout>)=>{
    if(next.mode!==layoutModeRef.current){layoutModeRef.current=next.mode;setLayoutMode(next.mode);}
    if(next.ratio!==splitRatioRef.current){splitRatioRef.current=next.ratio;setSplitRatio(next.ratio);}
  },[]);
  const chooseWorkspaceLayoutButton=(mode:LayoutMode,render=false)=>{
    setRendering(render);
    if(render){setLayoutMode(mode);return;}
    if(!workspaceLayoutLink||mode==="blueprint"){chooseLayout(mode);return;}
    showWorkspaceLayout(workspaceLayoutLink.choose(readWorkspaceLayout(),mode));
  };
  const lastExecutedRef = useRef<ParsedCommand | null>(null);
  const coldIntent = useRef({ stopped: false });
  const pendingExplicitEdits = useRef(new Set<PendingExplicitEdit>());
  const lastNonEnterCommandRef = useRef<ParsedCommand | null>(null);
  const lastCreatedIdsRef = useRef<string[]>([]);
  const subdCagesRef = useRef<Map<string, SubDCage>>(new Map());
  const clippingPlaneRef = useRef<ClippingPlaneConfig>(clippingPlane);
  if (clippingViewIsCurrent) clippingPlaneRef.current = clippingPlane;
  /* Wave R8-1B mirrors */
  const clippingSectionsRef = useRef<ClippingSectionState[]>(clippingSections);
  if (clippingViewIsCurrent) clippingSectionsRef.current = clippingSections;
  const selectedClippingSectionIdRef = useRef<string | null>(selectedClippingSectionId);
  if (clippingViewIsCurrent) selectedClippingSectionIdRef.current = selectedClippingSectionId;
  const turntableRef = useRef(turntable);
  turntableRef.current = turntable;
  /* Wave R6-6B1 mirrors for the command handlers */
  const sceneLightsRef = useRef<SceneLight[]>(sceneLights);
  sceneLightsRef.current = sceneLights;
  const selectedLightIdRef = useRef<string | null>(selectedLightId);
  selectedLightIdRef.current = selectedLightId;
  const selectedAnnotationIdRef = useRef<string | null>(selectedAnnotationId);
  selectedAnnotationIdRef.current = selectedAnnotationId;
  // A saved "selected" flag is display state, not authority to export. Bind
  // explicit selections to the current document and geometry selection.
  const cadAnnotationPick = useRef<{
    rows: DraftingAnnotation[]; meshes: string[]; curves: string[]; ids: Set<string>;
  } | null>(null);
  const rememberAnnotationPick = useCallback((rows:DraftingAnnotation[], ids:string[]) => {
    cadAnnotationPick.current = ids.length ? {
      rows, meshes:selectedMeshIdsRef.current, curves:selectedCurveIdsRef.current, ids:new Set(ids),
    } : null;
  }, []);
  const uvMappingsRef = useRef<Record<string, UvMappingMode>>(uvMappings);
  uvMappingsRef.current = uvMappings;
  const mappingWidgetVisibleRef = useRef(mappingWidgetVisible);
  mappingWidgetVisibleRef.current = mappingWidgetVisible;
  const lightNameSeqRef = useRef(0);
  const lastCurveRef = useRef<CurveData | null>(null);
  /* Wave R6-3a: CPlane stack, groups, blocks, RecordHistory parent→child links */
  const cplaneRef = useExactInteractionRefV2(cplane);
  const cplaneStackRef = useRef<{ stack: CPlaneState[]; index: number }>({ stack: [cplane], index: 0 });
  const namedCplanesRef = useRef<Record<string, CPlaneState>>(namedCplanes);
  namedCplanesRef.current = namedCplanes;
  const previousSelectionRef = useRef<{ meshes: string[]; curves: string[] }>({ meshes: [], curves: [] });
  const layerIsolationRef = useRef<LayerIsolationState | null>(null);
  const isolateRestoreRef = useRef<{ hiddenMeshes: string[]; hiddenCurves: string[] } | null>(null);
  /* Timestamp of the last interactive-command geometry commit. A RMB click
     that finishes an interactive command must not immediately relaunch it. */
  const lastInteractiveCommitAtRef = useRef(0);
  /* True while `executeParsed` is running because of a repeat (RMB / Enter
     on an empty line) — repeats must never invent geometry sources. */
  const repeatingRef = useRef(false);
  const nameSeqRef = useRef<Record<string, number>>({});
  const blueprintFocusRef = useRef(false), blueprintMoveOwner=useRef<{node:string;session:object}>();
  const blueprintMoveHistory=useRef<BlueprintMoveHistoryV2|null>(null), blueprintMoveTravel=useRef<(direction:"undo"|"redo",focus:boolean)=>boolean|undefined>();
  const fileInputRef = useRef<HTMLInputElement | null>(null);
  /* Q-23B: dedicated Grasshopper picker for the ImportGH command. */
  const ghFileInputRef = useRef<HTMLInputElement | null>(null);
  /* Q-16B: .tomo3d.json project Save/Open. `projectNameRef` is the
     current document name (Save filename); `pendingCommentGroupsRef`
     holds comment groups restored from a project file — BlueprintCanvas
     owns that UI state, so App cannot render them, but it preserves
     them across the next save instead of dropping them. */
  const projectFileInputRef = useRef<HTMLInputElement | null>(null);
  const projectNameRef = useRef("Untitled");
  const pendingCommentGroupsRef = useRef<Tomo3DCommentGroup[] | undefined>(undefined);

  const actionsRef = useRef<KeyboardActions>({
    undo: () => undefined,
    redo: () => undefined,
    executeRaw: () => undefined,
    repeatLast: () => undefined,
    acceptPrompt: () => undefined,
    cancelPrompt: () => undefined,
    escape: () => undefined,
    deleteSmart: () => undefined,
    focusCommand: () => undefined,
    copySelection: () => undefined,
    pasteClipboard: () => undefined,
    duplicateSelection: () => undefined,
  });

  const isTauri = useMemo(() => isTauriRuntime(), []);

  // Warm SubD for the synchronous control-point callback. Optional command
  // packs load only when a matching command is used.
  useEffect(() => {
    void loadSubdModule();
  }, []);

  /* ---------------- Rhino aids sync (options state, persistence & theme sync live in useRhinoOptions) ---------------- */
  useEffect(() => {
    const showGrid = rhinoOptions.grid.showGrid;
    const gridSnapStep = rhinoOptions.modelingAids.gridSnapStep;
    setAids((prev) =>
      prev.showGrid === showGrid && prev.gridSnapStep === gridSnapStep
        ? prev
        : { ...prev, showGrid, gridSnapStep },
    );
  }, [rhinoOptions.grid.showGrid, rhinoOptions.modelingAids.gridSnapStep]);

  /* ---------------- logging ---------------- */
  const log = useCallback((kind: CommandLogEntry["kind"], text: string, warnings?: readonly string[]) => {
    const time = new Date().toLocaleTimeString([], { hour12: false });
    const entry = { id: uid("log"), time, kind, text, warnings };
    setLogs((prev) => {
      const history = prev.slice(-299);
      // Keep just the latest import report, not hundreds of large arrays.
      if (warnings) {
        const old = history.findIndex(line => line.warnings);
        if (old >= 0) history[old] = { ...history[old], warnings: undefined };
      }
      return [...history, entry];
    });
  }, []);
  const kernelDocumentSession=documentStore.session;
  const kernelRead=useSyncExternalStore(documentStore.subscribe,documentStore.getKernelReadProjection);
  const clearLegacySubObjects=useCallback(()=>{
    if(subObjectRef.current){subObjectRef.current=null;setSubObjectSelection(null);}
    if(nativeSubDSelectionRef.current.length||physicalEdgeRef.current.length)syncNativeSubDSelection([]);
  },[syncNativeSubDSelection]);
  const clearLegacySelection=useClearLegacySelectionV2(clearLegacySubObjects,selectedMeshIdsRef,selectedCurveIdsRef,setSelectedMeshIds,setSelectedCurveIds);
  const exactBlockFromView=useRef<ReturnType<typeof useExactPointToolsV2>["exactOrganization"]["startBlockEdit"]>();
  const {openingPreview,exactV2, exactSurface, readV2, lineStartGate, primitiveGate, exactPicks, paintBoxPreview, clearExactSelectionV2,readLastPublishedIds,armExactSelectionRetention,
    inspectExactMass, featurePicker, exactCurveEdit, viewV2, onExactMarquee, onBeginExactGumballV2,onBeginExactSubGripV2,onExtractExactSubobjectV2,onTransformExactSubobjectV2,onBeginExactSubTransformV2,onBeginExactSketchPullV2,
    solidTool, solidCancelRef,selectedExactGroup,exactGroupEdit,exactDrawingOccurrencesV2,exitExactGroup,arrayPreview,unionPreview} = useExactWorkbenchV2({documentStore, isTauri, log, rhinoOptionsRef,
    hiddenMeshIdsRef, lockedMeshIdsRef, deletedMeshIdsRef,hiddenCurveIdsRef,lockedCurveIdsRef, clearLegacySelection, blueprintFocusRef,cplaneRef,exactBlockFromView,readPointSession:()=>interactiveSessionRef.current,setPointSession(next){interactiveSessionRef.current=next;setInteractiveSession(next);}});
  const sceneLightEditable=useCallback((light:SceneLight)=>editableSceneLight(light,layersRef.current,documentStore.getKernelReadProjectionV2()?.documentGraph),[documentStore]);
  const selectSceneLight=useCallback((id:string|null)=>{if(id&&!sceneLightsRef.current.some(l=>l.id===id&&sceneLightEditable(l)))return false;if(id){clearLegacySelection();clearExactSelectionV2();cadAnnotationPick.current=null;selectedAnnotationIdRef.current=null;setSelectedAnnotationId(null);blueprintFocusRef.current=false;setSelectedClippingSectionId(null);setDockTab("properties");}selectedLightIdRef.current=id;setSelectedLightId(id);return true;},[sceneLightEditable,clearLegacySelection,clearExactSelectionV2]);
  useEffect(()=>subscribeSceneLightSelection(exactPicks,()=>selectedLightIdRef.current,()=>selectSceneLight(null)),[exactPicks,selectSceneLight]);
  const {readExactRootSelectionRef,exactSelectionCommand,selectExactLayer}=useExactRootCommandV2({currentView:documentStore.getKernelReadProjectionV2,currentLease:exactV2.current,picks:exactPicks,lastPublishedIds:readLastPublishedIds,log,onApplied:()=>{clearLegacySelection();selectSceneLight(null);blueprintFocusRef.current=false;}});
  const defaultKernelCommand = useRef<DefaultKernelCommand|null>(null);
  const pendingColdKernel=useRef<ColdKernelOpen>();
  useEffect(()=>{
    const prepared=pendingColdKernel.current;
    pendingColdKernel.current=undefined;
    if(!prepared)return;
    const dispose=startDefaultKernelRead(documentStore,message=>log("error",message),undefined,
      command=>{defaultKernelCommand.current=command;},undefined,prepared);
    if(prepared&&!dispose)retireColdKernel(prepared);
    return dispose;
  },[documentStore,kernelDocumentSession,log]);

  /* ---------------- Q-20B: Sun & Shadow Study sync + commands ---------------- */
  /* Panel changes sync straight into rhinoOptions.render: elevation from the
     astronomical altitude, azimuth including the north rotation, and the
     shadows toggle (shadowsEnabled — true while the study shadows are on). */
  const handleSunStudyChange = useCallback(
    (next: SunStudyState) => {
      const canonical = createSunStudyState(next);
      sunStudyStateRef.current = canonical;
      setSunStudyState(canonical);
      const pos = computeSolarPosition(
        canonical.latitudeDeg,
        canonical.month,
        canonical.day,
        canonical.solarHour,
        canonical.northAngleDeg,
      );
      const sunAzimuthDeg = solarRenderAzimuth(pos.azimuthDeg, canonical.northAngleDeg);
      setRhinoOptions((prev) =>
        prev.render.sunElevationDeg === pos.altitudeDeg &&
        prev.render.sunAzimuthDeg === sunAzimuthDeg &&
        prev.render.shadowsEnabled === canonical.shadows
          ? prev
          : {
              ...prev,
              render: {
                ...prev.render,
                sunElevationDeg: pos.altitudeDeg,
                sunAzimuthDeg,
                shadowsEnabled: canonical.shadows,
              },
            },
      );
    },
    [setRhinoOptions],
  );

  /**
   * `Sun`/`SunStudy` toggle the floating SunStudyPanel; `SunOn` opens it (and
   * syncs the study into the render options), `SunOff` closes it. Returns
   * false for any other command so callers can fall through.
   */
  const updateSketchUpRender = useCallback((patch:Partial<RhinoOptionsState["render"]>) => {
    setRhinoOptions(prev=>({...prev,render:{...DEFAULT_RHINO_OPTIONS.render,...prev.render,...patch}}));
  },[setRhinoOptions]);
  const changeSketchUpEnvironment = useCallback<SketchUpWorkbenchTrayProps["onEnvironmentChange"]>(
    (presetId,patch)=>updateSketchUpRender({
      sketchUpEnvironmentPreset:presetId,
      sketchUpEnvironmentBackground:presetId==="none" ? undefined : patch.appearance.viewportBgTop,
      sketchUpEnvironmentLightStyle:presetId==="none" ? undefined : patch.render.envStyle,
      exposure:patch.render.exposure,sunAzimuthDeg:patch.render.sunAzimuthDeg,
    }),[updateSketchUpRender]);

  const applySunStudyCommand = useCallback(
    (command: string): boolean => {
      const cmd = command.trim().toLowerCase().replace(/^_+/, "");
      if (cmd !== "sun" && cmd !== "sunstudy" && cmd !== "sunon" && cmd !== "sunoff") {
        return false;
      }
      const open =
        cmd === "sunoff" ? false : cmd === "sunon" ? true : !sunStudyOpenRef.current;
      sunStudyOpenRef.current = open;
      setSunStudyOpen(open);
      const s = createSunStudyState(sunStudyStateRef.current);
      const pos = computeSolarPosition(
        s.latitudeDeg,
        s.month,
        s.day,
        s.solarHour,
        s.northAngleDeg,
      );
      const sunAzimuthDeg = (((pos.azimuthDeg + s.northAngleDeg) % 360) + 360) % 360;
      if (open) {
        handleSunStudyChange(s);
      }
      log(
        "result",
        `Sun Study ${open ? "on" : "off"} — altitude ${pos.altitudeDeg.toFixed(1)}°, ` +
          `azimuth ${sunAzimuthDeg.toFixed(1)}° at ${formatSolarTime(s.solarHour)} ` +
          `(lat ${s.latitudeDeg.toFixed(2)}°, ${s.month}/${s.day}).`,
      );
      return true;
    },
    [handleSunStudyChange, log],
  );

  /* ---------------- initial load ---------------- */
  // The browser node catalog is only consumed by BlueprintCanvas. Keep
  // the desktop backend check and default Split startup unchanged.
  const needsCatalog = !catalog.length && (isTauri || layoutMode !== "viewport");
  useEffect(() => {
    if (!needsCatalog) return;
    let cancelled = false;
    (async () => {
      try {
        const cat = await getCatalog();
        if (cancelled) return;
        setCatalog(cat);
        if (graphRef.current === EMPTY_GRAPH && !sceneMeshesRef.current.length && !sceneCurvesRef.current.length) log("info", `Catalog loaded (${cat.length} node types). Blank workspace ready — type Help.`);
      } catch (e) {
        if (!cancelled) log("error", `Backend load failed: ${e instanceof Error ? e.message : String(e)}`);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [log, needsCatalog]);

  /* ---------------- undo / redo stack ---------------- */
  const devRectangleRegions=import.meta.env.VITE_SKETCH_RECTANGLE_REGIONS === "1";
  const rectangleRegionStoreRef=useRef<ReturnType<typeof createSketchRectangleRegionStore<LegacySnapshot>> | null>(null);
  const makeDividerEditor=useRef<(viewLease:()=>object|undefined)=>ReturnType<typeof createSketchRectangleDividerEditor<LegacySnapshot>>>();
  const takeSnapshot = useCallback((): LegacySnapshot => {
    return {...clone({
      graph: graphRef.current,
      commentGroups: pendingCommentGroupsRef.current,
      lastCreatedIds: lastCreatedIdsRef.current,
      groups: groupsRef.current,
      blocks: blocksRef.current,
      blockInstances: blockInstancesRef.current,
      historyLinks: [...historyLinksRef.current],
      subdCages: [...subdCagesRef.current],
      hiddenMeshIds: hiddenMeshIdsRef.current,
      lockedMeshIds: lockedMeshIdsRef.current,
      selectedMeshIds: selectedMeshIdsRef.current,
      selectedCurveIds: selectedCurveIdsRef.current,
      hiddenCurveIds: hiddenCurveIdsRef.current,
      lockedCurveIds: lockedCurveIdsRef.current,
      deletedMeshIds: deletedMeshIdsRef.current,
      layers: layersRef.current,
      activeLayer: activeLayerRef.current,
      archPropsMap: archPropsMapRef.current,
      cplane: cplaneRef.current,
      annotations: annotationsRef.current, layoutSheet:layoutSheetRef.current,
      sceneLights: sceneLightsRef.current,
    }), referenceImages: referenceImagesRef.current, layerIsolation: layerIsolationRef.current};
  }, []);

  const pushHistory = useCallback(() => {
    documentStore.checkpoint(takeSnapshot);
  }, [documentStore, takeSnapshot]);

  const publishLightRows=useCallback((rows:SceneLight[])=>{sceneLightsRef.current=rows;setSceneLights(rows);if(!rows.some(l=>l.id===selectedLightIdRef.current)){selectedLightIdRef.current=null;setSelectedLightId(null);}},[]);
  const applySnapshot = useCallback((snap: LegacySnapshot, scope:DocumentUndoScope="full") => {
    if(scope==="annotations"){
      const next=clone(snap.annotations??[]);annotationsRef.current=next;setAnnotations(next);
      if(snap.layoutSheet)writeLayoutSheet(clone(snap.layoutSheet));
      publishLightRows(clone(snap.sceneLights??[]));
      if(!next.some(a=>a.id===selectedAnnotationIdRef.current)){selectedAnnotationIdRef.current=null;setSelectedAnnotationId(null);}
      return;
    }
    if (scope==="blueprint") {changeGraph(clone(snap.graph));pendingCommentGroupsRef.current=snap.commentGroups;setBlueprintCommentGroups(snap.commentGroups??[]);return;}
    const { referenceImages: savedReferences, layerIsolation, ...metadata } = snap;
    layerIsolationRef.current = layerIsolation ?? null;
    const s = clone(metadata) as LegacySnapshot & {
      cplane?: CPlaneState;
      annotations?: DraftingAnnotation[];
      sceneLights?: SceneLight[];
    };
    const owners = blockMemberIndex(s.blockInstances ?? []);
    // Undo/Redo replaces the drawing's source scene. Do not leave a locked
    // segment ready to accept a point against the restored document.
    if (interactiveSessionRef.current?.exactPencilReset ||
        (sketchAxisLock.current && sketchAxisLock.current.session === interactiveSessionRef.current)) {
      interactiveSessionRef.current = null;
      setInteractiveSession(null);
    }
    lastCreatedIdsRef.current = s.lastCreatedIds;
    if (scope === "full") {
      changeGraph(s.graph);
      pendingCommentGroupsRef.current = s.commentGroups;
      setBlueprintCommentGroups(s.commentGroups ?? []);
    }
    restoreRelations(s, owners);
    subdCagesRef.current = new Map(s.subdCages ?? []);
    subObjectRef.current = null;
    setSubObjectSelection(null);
    syncNativeSubDSelection([]);
    stopSubDPostSelect();
    lockedMeshIdsRef.current = s.lockedMeshIds;
    setLockedMeshIds(s.lockedMeshIds);
    selectedMeshIdsRef.current = s.selectedMeshIds;
    setSelectedMeshIds(s.selectedMeshIds);
    selectedCurveIdsRef.current = s.selectedCurveIds ?? [];
    setSelectedCurveIds(s.selectedCurveIds ?? []);
    lockedCurveIdsRef.current = s.lockedCurveIds ?? [];
    setLockedCurveIds(s.lockedCurveIds ?? []);
    layersRef.current = s.layers;
    setLayers(s.layers);
    if(activeLayerRef.current!==s.activeLayer)activeLayerVersion.current++; activeLayerRef.current = s.activeLayer;
    setActiveLayer(s.activeLayer);
    archPropsMapRef.current = s.archPropsMap ?? {};
    setArchPropsMap(s.archPropsMap ?? {});
    if (s.cplane) {
      cplaneRef.current = s.cplane;
      setCplane(s.cplane);
    }
    if(s.layoutSheet)writeLayoutSheet(s.layoutSheet);
    if (s.annotations !== undefined) {
      annotationsRef.current = s.annotations;
      setAnnotations(s.annotations);
    }
    if (s.sceneLights !== undefined) publishLightRows(s.sceneLights);
    replaceReferenceImages(savedReferences ?? []);
    setActivePrompt(null);
  }, [changeGraph, replaceReferenceImages, restoreRelations,writeLayoutSheet,publishLightRows]);

  const publishPatch = useCallback(
    (patch: Partial<DocSnapshot>, nextScene: ReturnType<typeof documentStore.getSnapshot>, nextOwners?: ReturnType<typeof blockMemberIndex>) => {
      if (patch.cplane !== undefined) {
        cplaneRef.current = patch.cplane;
        setCplane(patch.cplane);
      }
      if (patch.layoutSheet !== undefined) writeLayoutSheet(patch.layoutSheet);
      if (patch.referenceImages !== undefined) replaceReferenceImages(patch.referenceImages);
      if (patch.layerIsolation !== undefined) layerIsolationRef.current = patch.layerIsolation;
      if (patch.annotations !== undefined) {annotationsRef.current=patch.annotations;setAnnotations(patch.annotations);}
      if(patch.sceneLights!==undefined)publishLightRows(patch.sceneLights);
      applyRelations(patch, nextOwners);
      if (patch.subdCages !== undefined) subdCagesRef.current = new Map(patch.subdCages);
      if (patch.graph !== undefined) {
        changeGraph(patch.graph);
      }
      if (patch.commentGroups !== undefined) {
        pendingCommentGroupsRef.current = patch.commentGroups;
        setBlueprintCommentGroups(patch.commentGroups);
      }
      if (patch.lockedMeshIds !== undefined) {
        lockedMeshIdsRef.current = patch.lockedMeshIds;
        setLockedMeshIds(patch.lockedMeshIds);
      }
      // A face pick is transient: a new object selection or replacement mesh invalidates it.
      if (subObjectRef.current && (patch.selectedMeshIds || patch.selectedCurveIds || patch.sceneMeshes)) {
        subObjectRef.current = null;
        setSubObjectSelection(null);
      }
      if (physicalEdgeRef.current.length && (patch.selectedMeshIds !== undefined || patch.selectedCurveIds !== undefined)) {
        physicalEdgeRef.current = [];
        setPhysicalEdgeSelection([]);
      }
      if (patch.selectedMeshIds !== undefined) {
        selectedMeshIdsRef.current = patch.selectedMeshIds;
        setSelectedMeshIds(patch.selectedMeshIds);
      }
      if (patch.selectedCurveIds !== undefined) {
        selectedCurveIdsRef.current = patch.selectedCurveIds;
        setSelectedCurveIds(patch.selectedCurveIds);
      }
      if (patch.lockedCurveIds !== undefined) {
        lockedCurveIdsRef.current = patch.lockedCurveIds;
        setLockedCurveIds(patch.lockedCurveIds);
      }
      if (patch.layers !== undefined) {
        layersRef.current = patch.layers;
        setLayers(patch.layers);
      }
      if ((patch.sceneMeshes || patch.sceneCurves || patch.layers || patch.hiddenMeshIds || patch.hiddenCurveIds ||
           patch.lockedMeshIds || patch.lockedCurveIds) && layersRef.current.some(l=>l.layerHidden || l.layerLocked)) {
        const next = trimLayerOwners(layersRef.current, [...nextScene.sceneMeshes, ...(resultRef.current?.meshes ?? [])],
          nextScene.sceneCurves, nextScene.hiddenMeshIds, nextScene.hiddenCurveIds, lockedMeshIdsRef.current, lockedCurveIdsRef.current);
        if (next !== layersRef.current) {
          layersRef.current = next;
          setLayers(next);
        }
      }
      if (patch.activeLayer !== undefined) {
        if(activeLayerRef.current!==patch.activeLayer)activeLayerVersion.current++; activeLayerRef.current = patch.activeLayer;
        setActiveLayer(patch.activeLayer);
      }
      if (patch.archPropsMap !== undefined) {
        archPropsMapRef.current = patch.archPropsMap;
        setArchPropsMap(patch.archPropsMap);
      }
    },
    [applyRelations, changeGraph, replaceReferenceImages, writeLayoutSheet,publishLightRows],
  );

  const commit = useCallback(
    (patch: Partial<DocSnapshot>, record: boolean | "replace" = true, scope:DocumentUndoScope="full",
      cold?:{opened:ColdKernelOpen|ColdKernelOpenV2;current:()=>boolean;managedPrior?:ColdKernelOpenV2["projection"]}, confirmedNew?:ConfirmedExactNewV2) => {
      endColdStart();
      const publish=(next:ReturnType<typeof documentStore.getSnapshot>)=>{
        const nextOwners = patch.blockInstances && blockMemberIndex(patch.blockInstances);
        if (record === "replace") {
          // Only a validated replacement invalidates old drafting/preview
          // consumers, and it does so before the Store notifies any reader.
          cadAnnotationPick.current = null;
          selectedAnnotationIdRef.current = null;
          setSelectedAnnotationId(null);
          replaceResult(null);
          if (patch.layoutSheet !== undefined) setLayoutOpen(false);
          if (patch.cplane !== undefined) cplaneStackRef.current = { stack: [patch.cplane], index: 0 };
        }
        publishPatch(patch, next, nextOwners);
      };
      const changed=confirmedNew&&record==="replace"
        ? documentStore.replaceWithBlankAfterExactV2(patch,takeSnapshot,publish,confirmedNew.view,confirmedNew.current)
        : cold&&record==="replace"
        ? ("projection" in cold.opened
          ? documentStore.replaceWithColdKernelV2(patch,takeSnapshot,publish,cold.opened.projection,cold.opened,cold.opened.token,cold.current,cold.managedPrior)
          : documentStore.replaceWithColdKernel(patch,takeSnapshot,publish,cold.opened.reply,cold.opened.token,cold.current))
        : documentStore.commit(patch,takeSnapshot,publish,record==="replace"?"replace":record?"record":"update",scope);
      if(!changed) {
        if(documentStore.hasKernelHistoryAuthority()) {
          const chinese=rhinoOptionsRef.current.appearance.language==="zh-CN";
          log("error",chinese
            ?"这项操作未写入精确工程。可在当前窗口保存精确模型；如需导入普通几何，请使用另一个空白工程。"
            :"This operation did not change the exact project. Save the exact model here; to import ordinary geometry, use a separate blank project.");
        } else log("error","Exact solids: legacy exact solids are read-only. Mesh changes are disabled.");
      }
      return changed;
    },
    [documentStore, takeSnapshot, publishPatch, replaceResult, log],
  );

  const commitLightRows=useCallback((rows:SceneLight[],recoverMasks=false)=>{const current=sceneLightsRef.current,next=stageSceneLightRows(current,rows,sceneLightEditable,lightLayerIdentity(activeLayerRef.current,documentStore.getKernelReadProjectionV2()?.documentGraph),recoverMasks);if(!next){log("info","Light edit refused: invalid geometry or hidden/locked light.");return false;}return next===current||commit({sceneLights:[...next]});},[commit,sceneLightEditable,documentStore,log]);
  const appendSceneLight=useCallback(async(source:SceneLight)=>{const session=documentStore.session,revision=documentStore.revision,layer=activeLayerRef.current;
    if(!documentStore.getKernelReadProjectionV2()&&exactEligible()){const current=()=>documentStore.session===session&&documentStore.revision===revision&&activeLayerRef.current===layer&&exactEligible();const owner=await exactV2.ensure(current);if(!owner||!current()){log("info","Light creation could not open the exact document. No light was added.");return false;}}
    const light={...source,...lightLayerIdentity(layer,documentStore.getKernelReadProjectionV2()?.documentGraph)};if(!sceneLightEditable(light)){log("info","Choose a visible unlocked layer for the light.");return false;}if(!commitLightRows([...sceneLightsRef.current,light]))return false;selectSceneLight(light.id);return true;
  },[commitLightRows,documentStore,sceneLightEditable,selectSceneLight,log,exactV2]);
  const updateSceneLight=useCallback((id:string,patch:Partial<SceneLight>)=>{const light=sceneLightsRef.current.find(l=>l.id===id);if(!light||!sceneLightEditable(light))return false;const rows=replaceSceneLight(sceneLightsRef.current,id,patch);return !!rows&&commitLightRows(rows);},[sceneLightEditable,commitLightRows]);
  const handleMoveLight=useCallback((id:string,delta:Pt)=>{const light=sceneLightsRef.current.find(l=>l.id===id);return !!light&&updateSceneLight(id,translateSceneLight(light,delta));},[updateSceneLight]);
  const optionsDocumentSession=documentStore.session,optionsDocumentRevision=documentStore.revision;
  const graphHistoryOwner = useMemo(() => ({
    get session() { return documentStore.session; },
    get graph() { return graphRef.current; },
  }), [documentStore, graphRef]);
  const applyRhinoOptionsFromUi=useMemo(
    ()=>prepareModelOptionsUiChange(documentStore,units=>commit({modelUnits:units}),setRhinoOptions),
    [documentStore,optionsDocumentSession,optionsDocumentRevision,commit,setRhinoOptions],
  );

  // These ordinary commands cannot yet preserve owned face-region identities
  // or the V7 relationship constraints. Refuse before any legacy side effect.
  const refuseRectangleLegacyEdit=useCallback((command:string,ids:readonly string[])=>{
    if(!documentStore.getSnapshot().sketchRectangleOwners.some(owner=>ids.includes(owner.meshId))) return false;
    log("error",rhinoOptionsRef.current.appearance.language==="zh-CN"
      ? `${command}：暂不支持实验矩形面及其混合选择。没有改动；如需操作其它对象，请单独选择。`
      : `${command}: experimental SketchUp rectangles cannot use this command. Nothing changed; select ordinary objects on their own.`);
    return true;
  },[documentStore,log]);

  const [assets]=useState(()=>new Workspace(()=>documentStore.revision,documentStore.getKernelReadProjectionV2));
  const doUndo = useCallback(function undo(fromBlueprint=blueprintFocusRef.current) {
    const local=fromBlueprint?blueprintMoveHistory.current:null,session=documentStore.session,authored=graphRef.current; if(exactV2.deferHistory(()=>{if(documentStore.session===session&&(!local||blueprintFocusRef.current&&blueprintMoveHistory.current&&graphRef.current===authored))undo(!!local);}))return;
    const traveled=blueprintMoveTravel.current?.("undo",fromBlueprint)??local?.travel("undo");if(traveled!==undefined){if(!traveled)log("info","Undo: no Blueprint change.");return;}
    if(assets.undoLatest(false))return;
    if(documentStore.canTravelNativeAnnotations("undo")&&documentStore.undo(takeSnapshot,applySnapshot)){log("result","Auxiliary Undo complete.");return;}
    if((!documentStore.canTravelBlueprint("undo")||!exactV2.active()?.controller.canSave())&&exactV2.history("undo"))return;
    const kernel=defaultKernelCommand.current;
    if(kernel?.ownsHistory()) {
      void kernel.run("undo").then(ok=>{if(ok)log("result","Rust Undo complete.");});
      return;
    }
    if (!documentStore.undo(takeSnapshot, applySnapshot)) {
      log("info", "Undo: nothing to undo.");
      return;
    }
    log("result", "Undo — reverted the last change (Ctrl+Z).");
  }, [applySnapshot, assets, documentStore, exactV2, log, takeSnapshot]);
  const doRedo = useCallback(function redo(fromBlueprint=blueprintFocusRef.current) {
    const local=fromBlueprint?blueprintMoveHistory.current:null,session=documentStore.session,authored=graphRef.current; if(exactV2.deferHistory(()=>{if(documentStore.session===session&&(!local||blueprintFocusRef.current&&blueprintMoveHistory.current&&graphRef.current===authored))redo(!!local);}))return;
    const traveled=blueprintMoveTravel.current?.("redo",fromBlueprint)??local?.travel("redo");if(traveled!==undefined){if(!traveled)log("info","Redo: no Blueprint change.");return;}
    if(assets.undoLatest(true))return;
    if(documentStore.canTravelNativeAnnotations("redo")&&documentStore.redo(takeSnapshot,applySnapshot)){log("result","Auxiliary Redo complete.");return;}
    if(!documentStore.canRedoNativeHistoryV2()){log("info","Redo: previous native redo branch was replaced by a host object edit.");return;}
    if((!documentStore.canTravelBlueprint("redo")||!exactV2.active()?.controller.canSave())&&exactV2.history("redo"))return;
    const kernel=defaultKernelCommand.current;
    if(kernel?.ownsHistory()) {
      void kernel.run("redo").then(ok=>{if(ok)log("result","Rust Redo complete.");});
      return;
    }
    if (!documentStore.redo(takeSnapshot, applySnapshot)) {
      log("info", "Redo: nothing to redo.");
      return;
    }
    log("result", "Redo — reapplied the undone change (Ctrl+Y).");
  }, [applySnapshot, assets, documentStore, exactV2, log, takeSnapshot]);
  /* ---------------- kinetic timeline ---------------- */
  const handleKineticSliderUpdate = useCallback(
    (nodeId: string, value: number) => {
      if (!Number.isFinite(value)) return;
      const current = graphRef.current;
      const index = current.nodes.findIndex((n) => n.id === nodeId);
      if (index < 0) return;
      const node = current.nodes[index];
      if (!node) return;
      const prev = node.params["value"];
      if (prev && prev.kind === "Float" && prev.value === value) return;
      const pin: PinValue = { kind: "Float", value };
      const nextGraph: BlueprintGraph = {
        ...current,
        nodes: current.nodes.map((n, i) =>
          i === index ? { ...n, params: { ...n.params, value: pin } } : n,
        ),
      };
      // Animation frames bypass document history. The runtime samples motion.
      changeGraph(nextGraph, true);
    },
    [changeGraph],
  );

  const lang: AppLanguage = rhinoOptions.appearance.language === "zh-CN" ? "zh-CN" : "en";
  const blankBuildHint = graph === EMPTY_GRAPH && autoEval && !compiling
    ? (lang === "zh-CN" ? "已就绪，添加节点后自动求值" : "Ready · adding a node builds automatically")
    : null;
  const loft = useLoftSubD(sceneCurves, lang === "zh-CN");
  const beginLoft = loft.begin;
  const cancelLoft = loft.cancel;
  const revolveUI = useRevolveSubD(lang === "zh-CN");
  const beginRevolve = revolveUI.begin, cancelRevolve = revolveUI.cancel;
  const transientMesh = revolveUI.mesh ?? loft.mesh;
  const knifeUI = useKnifeStrip(sceneMeshes, subdCagesRef.current, lang === "zh-CN");
  const beginKnife = knifeUI.begin, cancelKnife = knifeUI.cancel;
  const matchUI = useMatchSubD(sceneMeshes, lang === "zh-CN", rhinoOptions.units);
  const beginMatch = matchUI.begin, cancelMatch = matchUI.cancel;

  /* ---------------- mesh resolution helpers ---------------- */
  const allMeshesNow = useCallback((): TriMeshData[] => {
    const deleted = new Set(deletedMeshIdsRef.current);
    return [...(resultRef.current?.exactBlueprint ? [] : resultRef.current?.meshes ?? []), ...sceneMeshesRef.current].filter(
      (m) => !deleted.has(m.id),
    );
  }, []);

  const resolveSelected = useCallback((): TriMeshData[] => {
    const selected = new Set(selectedMeshIdsRef.current);
    const locked = new Set(lockedMeshIdsRef.current);
    return allMeshesNow().filter((m) => selected.has(m.id) && !locked.has(m.id));
  }, [allMeshesNow]);

  const resolveSelectedCurves = useCallback((): CurveData[] => {
    const selected = new Set(selectedCurveIdsRef.current);
    const hidden = new Set(hiddenCurveIdsRef.current);
    const locked = new Set(lockedCurveIdsRef.current);
    return sceneCurvesRef.current.filter(
      (c) => selected.has(c.id ?? "") && !hidden.has(c.id ?? "") && !locked.has(c.id ?? ""),
    );
  }, []);

  /* ---------------- Q-21B: Rhino 9 Layer State Manager ---------------- */
  const layerStateEntriesNow = useCallback(
    (): LayerStateEntry[] => collectLayerStateEntries(layersRef.current, allMeshesNow(), sceneCurvesRef.current),
    [allMeshesNow],
  );

  const applyLayerStateEntries = useCallback(
    (entries: readonly LayerStateEntry[], only?: "visibility" | "lock") => {
      if (entries.length === 0) return;
      commit(
        buildLayerStateApplyPatch({
          entries,
          only,
          meshes: allMeshesNow(),
          curves: sceneCurvesRef.current,
          layers: layersRef.current,
          hiddenMeshIds: hiddenMeshIdsRef.current,
          hiddenCurveIds: hiddenCurveIdsRef.current,
          lockedMeshIds: lockedMeshIdsRef.current,
          lockedCurveIds: lockedCurveIdsRef.current,
          selectedMeshIds: selectedMeshIdsRef.current,
          selectedCurveIds: selectedCurveIdsRef.current,
        }),
      );
    },
    [allMeshesNow, commit],
  );

  /**
   * `LayerStateManager` / `SaveLayerState` / `RestoreLayerState`, handled
   * in App BEFORE every lazy gap-fill pack via a dynamic import of
   * ./rhino/layerStates (keeps the manager out of the entry chunk).
   * Bare LayerStateManager opens its own dock panel; with a state name it
   * restores that state (saved or built-in preset). Options: Action=
   * Save|Restore|Delete|Rename, Name=/State=, NewName= (rename).
   */
  const handleLayerStateCommand = useCallback(
    async (
      rawName: string,
      rawArgs: string,
      options?: Record<string, string>,
    ): Promise<boolean> => {
      const parsed = parseLayerStateCommandArgs(rawName, rawArgs, options);
      if (!parsed) return false;
      const { displayName, argName, action, newName } = parsed;
      const session = documentStore.session;
      const mod = await import("./rhino/layerStates");
      if (documentStore.session !== session) return true;
      const setDocumentStates = (next: SavedLayerState[]): SavedLayerState[] => {
        savedLayerStatesRef.current = next;
        setSavedLayerStates(next);
        return next;
      };
      const openManager = (): void => {
        setDockTab("layerStates");
        setRightDockOpen(true);
        const known = savedLayerStatesRef.current.map((s) => s.name);
        log(
          "result",
          `Layer State Manager: ${known.length} saved state(s) (${known.join(", ") || "none"}) ` +
            `plus presets ${mod.BUILT_IN_LAYER_STATE_NAMES.join(", ")}. ` +
            "Use SaveLayerState <name> / RestoreLayerState <name> or the Layer States dock.",
        );
      };
      if (action === "save") {
        const name = argName || nextDefaultLayerStateName(savedLayerStatesRef.current);
        const created = mod.createLayerState(name, layerStateEntriesNow());
        setDocumentStates(mod.saveLayerState(savedLayerStatesRef.current, created));
        log("result", `${displayName}: saved layer state "${created.name}" (${created.layers.length} layer(s)).`);
        return true;
      }
      if (action === "delete") {
        if (!argName) {
          log("error", `${displayName}: no layer state name given (Name=<name> or a bare name argument).`);
          return true;
        }
        const next = mod.deleteLayerState(savedLayerStatesRef.current, argName);
        if (next === savedLayerStatesRef.current) { log("info", `${displayName}: layer state "${argName}" not found.`); return true; }
        setDocumentStates(next);
        log("result", `${displayName}: deleted layer state "${argName}".`);
        return true;
      }
      if (action === "rename") {
        if (!argName || !newName) {
          log("error", `${displayName}: rename needs the current name and NewName=<new name>.`);
          return true;
        }
        const next = mod.renameLayerState(savedLayerStatesRef.current, argName, newName);
        if (next === savedLayerStatesRef.current) { log("info", `${displayName}: could not rename "${argName}" to "${newName}" (missing or name already exists).`); return true; }
        setDocumentStates(next);
        log("result", `${displayName}: renamed layer state "${argName}" to "${newName}".`);
        return true;
      }
      if (action === "restore") {
        if (!argName) {
          openManager();
          return true;
        }
        const entries = layerStateEntriesNow();
        const state =
          mod.getLayerState(savedLayerStatesRef.current, argName) ??
          mod.builtInLayerState(argName, entries);
        if (!state) {
          log(
            "error",
            `${displayName}: layer state "${argName}" not found. Saved: ` +
              `${savedLayerStatesRef.current.map((s) => s.name).join(", ") || "(none)"}; ` +
              `presets: ${mod.BUILT_IN_LAYER_STATE_NAMES.join(", ")}.`,
          );
          return true;
        }
        applyLayerStateEntries(mod.restoreLayerState(state, entries));
        log("result", `${displayName}: restored layer state "${state.name}" (${state.layers.length} layer(s)).`);
        return true;
      }
      openManager();
      return true;
    },
    [applyLayerStateEntries, documentStore, layerStateEntriesNow, log],
  );

  const resolveSelectedCurve = useCallback(
    (): CurveData | null =>
      pickFallbackCurve(
        resolveSelectedCurves()[0],
        sceneCurvesRef.current,
        hiddenCurveIdsRef.current,
        lastCurveRef.current,
        resultRef.current?.curves ?? [],
      ),
    [resolveSelectedCurves],
  );

  const uniqueCurveName = useCallback(
    (base: string): string =>
      nextUniqueObjectName(base, sceneCurvesRef.current.map((c) => c.name), nameSeqRef.current, `curve:${base}`),
    [],
  );

  const curveOptsFromCommand = useCallback(
    (cmdName: string, vec: (aliases: string[], fallback: Pt) => Pt): CurveTransformOptions =>
      resolveCurveTransformOptions(cmdName, vec),
    [],
  );

  const uniqueMeshName = useCallback(
    (base: string): string =>
      nextUniqueObjectName(base, allMeshesNow().map((m) => m.name), nameSeqRef.current, base),
    [allMeshesNow],
  );

  const bakeTransformed = useCallback(
    (sources: TriMeshData[], transform: (m: TriMeshData) => TriMeshData, mode: "replace" | "copy") =>
      buildBakedTransformedMeshes({
        sources,
        sceneMeshes: sceneMeshesRef.current,
        hiddenMeshIds: hiddenMeshIdsRef.current,
        activeLayer: activeLayerRef.current,
        transform,
        mode,
      }),
    [],
  );


  const finishCreatedMesh = useCallback(
    (mesh: TriMeshData, label: string, color?: [number, number, number], subD?: SubDCage,
      selection:"preserve-curves"|"mesh-only"="preserve-curves") => {
      mesh.id = uid("mesh");
      mesh.layer = activeLayerRef.current;
      mesh.name = uniqueMeshName(mesh.name || label);
      if (color) mesh.color = [...color] as [number, number, number];
      const synced = attachAndSyncNewBlockObjects([mesh], []);
      if (!commit({
        ...synced.patch,
        sceneMeshes: [...sceneMeshesRef.current, mesh, ...synced.extraMeshes],
        selectedMeshIds: [mesh.id],
        ...(selection==="mesh-only" ? {selectedCurveIds:[]} : {}),
        archPropsMap: { ...archPropsMapRef.current, [mesh.id]: defaultArchProps(mesh) },
      })) return mesh;
      lastCreatedIdsRef.current = [mesh.id];
      const stats = computeMeshStats(mesh);
      const estimated = subD && hasClosedSubDCage(subD) && Number.isFinite(stats.volume);
      if (subD && rhinoOptionsRef.current.appearance.language === "zh-CN") {
        const units = rhinoOptionsRef.current.units;
        const summary = estimated
          ? `网格估算体积 ${formatMeasurement(Math.abs(stats.volume), 3, units)}`
          : "未封闭或无法确认闭合";
        log("result", `已在图层 ${mesh.layer} 创建 ${mesh.name}，${stats.triangles} 个三角面，${summary}，面积 ${formatMeasurement(stats.area, 2, units)}。`);
      } else {
        const quantity = !subD
          ? (canMeasureVolume(mesh, stats.volume) ? `volume ${fmt2(Math.abs(stats.volume))}` : "volume N/A (open or unverified mesh)")
          : estimated ? `mesh volume estimate ${fmt2(Math.abs(stats.volume))}`
          : "open or unverified SubD";
        log("result", `Created ${mesh.name} on layer ${mesh.layer} — ${stats.triangles} triangles, ${quantity}, area ${fmt2(stats.area)}.`);
      }
      return mesh;
    },
    [attachAndSyncNewBlockObjects, commit, log, uniqueMeshName],
  );

  const finishCreatedCurve = useCallback(
    (curve: CurveData, label: string) => {
      const stored = clone(curve);
      stored.id = uid("crv");
      stored.name = uniqueCurveName(stored.name || label);
      stored.layer = activeLayerRef.current;
      stored.color = stored.color || [61, 211, 245];
      const synced = attachAndSyncNewBlockObjects([], [stored]);
      if (!commit({
        ...synced.patch,
        sceneCurves: [...sceneCurvesRef.current, stored, ...synced.extraCurves],
        selectedCurveIds: [stored.id as string],
      })) return stored;
      lastCreatedIdsRef.current = [stored.id];
      lastCurveRef.current = stored;
      log(
        "result",
        `Created ${label} curve — ${stored.points.length} points${stored.closed ? ", closed" : ""}. ` +
          "ExtrudeCrv/Pipe will use it as the profile.",
      );
      return stored;
    },
    [attachAndSyncNewBlockObjects, commit, log, uniqueCurveName],
  );

  // Read the active document only when a runtime command requests a snapshot.
  const handlePluginCommand = useCallback(
    async (rawName: string, rawArgs = "", options?: Record<string, string>, sink?: import("./plugins/study").StudySink): Promise<boolean> => {
      const { executePluginCommand } = await import("./app/commands/pluginCommands");
      return executePluginCommand(
        {
          sceneSource: () => ({ assets, layers: layersRef.current, hidden: hiddenMeshIdsRef.current,
            displayUnits: rhinoOptionsRef.current.units, lighting: rhinoOptionsRef.current.render,
            projection: documentStore.getKernelReadProjectionV2() }),
          allMeshesNow,
          finishCreatedMesh,
          finishCreatedCurve,
          log,
          openPluginManager: () => setPluginManagerOpen(true),
          setEnabledPluginCount,
          commit,
          uniqueMeshName,
          uniqueCurveName,
          attachAndSyncNewBlockObjects,
          activeLayerRef,
          archPropsMapRef,
          sceneMeshesRef,
          sceneCurvesRef,
          lastCreatedIdsRef,
          lastCurveRef,
        },
        rawName, rawArgs, options, sink,
      );
    },
    [assets, allMeshesNow, attachAndSyncNewBlockObjects, commit, documentStore, finishCreatedCurve, finishCreatedMesh, log, rhinoOptionsRef, uniqueCurveName, uniqueMeshName],
  );

  /* Q-24B: keep the status-bar Plugins chip count in sync with the shared
     registry (the sdk and officialPlugins chunks stay lazy/dynamic). */
  useEffect(() => {
    let cancelled = false;
    let unsubscribe: (() => void) | undefined;
    void Promise.all([import("./plugins/sdk"), import("./plugins/officialPlugins")])
      .then(([sdk, officialPlugins]) => {
        if (cancelled) return;
        const syncEnabledPluginCount = () => {
          if (cancelled) return;
          const enabledIds = sdk.pluginRegistry.enabledIds();
          const enabledSet = new Set(enabledIds);
          let disabledIds = new Set<string>();
          try {
            const raw = readBrandPreference(localStorage, sdk.PLUGIN_DISABLED_STORAGE_KEY);
            const parsed: unknown = raw ? JSON.parse(raw) : [];
            if (Array.isArray(parsed)) {
              disabledIds = new Set(parsed.filter((id): id is string => typeof id === "string"));
            }
          } catch {
            disabledIds = new Set<string>();
          }
          const unregisteredEnabledCount = officialPlugins.OFFICIAL_PLUGIN_IDS.filter(
            (id) => !enabledSet.has(id) && !sdk.pluginRegistry.has(id) && !disabledIds.has(id),
          ).length;
          setEnabledPluginCount(enabledIds.length + unregisteredEnabledCount);
        };
        syncEnabledPluginCount();
        if (cancelled) return;
        unsubscribe = sdk.pluginRegistry.subscribe(syncEnabledPluginCount);
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
      unsubscribe?.();
    };
  }, []);
  const applySubObjectTransform = useCallback(
    (sub: SubObjectSelection, transform: (m: TriMeshData) => TriMeshData, label: string): boolean => {
      if (exactRegistry.current) { log("error",label+": legacy exact solids are read-only."); return false; }
      const source = allMeshesNow().find((m) => m.id === sub.meshId);
      if (!source) {
        log("error", `${label}: sub-object mesh “${sub.meshId}” no longer exists.`);
        return false;
      }
      const transformed = transform(clone(source));
      const baked = bakeTransformed([source], () => transformed, "replace");
      const nextArch = { ...archPropsMapRef.current };
      const newId = baked.newIds[0];
      if (newId && newId !== source.id && nextArch[source.id]) nextArch[newId] = nextArch[source.id];
      commit({
        sceneMeshes: baked.sceneMeshes,
        hiddenMeshIds: baked.hiddenMeshIds,
        selectedMeshIds: newId ? [newId] : [source.id],
        archPropsMap: nextArch,
      });
      subObjectRef.current = null;
      setSubObjectSelection(null);
      lastCreatedIdsRef.current = newId ? [newId] : [];
      log("result", `${label} on ${source.name} face — done (Ctrl+Z to undo).`);
      return true;
    },
    [allMeshesNow, bakeTransformed, commit, log],
  );

  const {panel:exactPanel,preview:exactPreviewScene, active:exactPreviewActive,
    wallCut:prepareCut, dispatch:dispatchExact, cancel:exactPreviewCancel, isSubmitting:exactEditSubmitting}=useWallPreview(lang==="zh-CN");
  const pickedFace = useRef<ReturnType<typeof captureFacePick>>();
  const readExactGeometryExtras=useCallback(()=>!!(blocksRef.current.length||blockInstancesRef.current.length||
    groupsRef.current.length||subdCagesRef.current.size||historyLinksRef.current.size||(!resultRef.current?.exactBlueprint&&resultRef.current?.meshes.length)),[]);
  const readExact = useCallback(()=>({
    topSingle:cameraPresetRef.current==="top" && viewportLayoutRef.current==="single" && !aidsRef.current.planar,
    cplane:cplaneRef.current,
    session:documentStore.session, revision:documentStore.revision,
    registry:exactRegistry.current, meshes:sceneMeshesRef.current, curves:sceneCurvesRef.current,
    archPropsMap:archPropsMapRef.current,
    layers:layersRef.current, activeLayer:activeLayerRef.current,
    selection:selectedMeshIdsRef.current, curveSelection:selectedCurveIdsRef.current,
    face:subObjectRef.current, pick:pickedFace.current, mode:rhinoOptionsRef.current.modelingAids.pushPullMode,
    locked:lockedMeshIdsRef.current, hidden:hiddenMeshIdsRef.current, deleted:deletedMeshIdsRef.current,
    lockedCurves:lockedCurveIdsRef.current, hiddenCurves:hiddenCurveIdsRef.current,
    busy:!!(groupEditCtxRef.current||interactiveSessionRef.current||readExactGeometryExtras()),
    mixed:!!(nativeSubDSelectionRef.current.length || selectedLightIdRef.current || selectedAnnotationIdRef.current ||
      selectedClippingSectionIdRef.current || chainRef.current || subDPostSelectRef.current || blueprintFocusRef.current),
    extras:!!(resultRef.current?.curves.length || referenceImagesRef.current.length ||
      annotationsRef.current.length || sceneLightsRef.current.length),
  }),[documentStore,readExactGeometryExtras]);
  const readWall = useCallback((): WallScope => {
    const shared = readExact();
    const preview = resultRef.current;
    return {
      ...shared,
      marker: documentStore.marker,
      // The ordinary wall lease rejects tools and target ownership, not
      // unrelated document groups or block definitions.
      busy: !!(groupEditCtxRef.current || interactiveSessionRef.current),
      previewMeshes: preview?.meshes ?? EMPTY_WALL_OBSTACLES,
      isStandalone: id => !subdCagesRef.current.has(id) &&
        !blockInstancesRef.current.some(instance => instance.id === id || instance.objectIds.includes(id)) &&
        !preview?.curves.some(curve => curve.id === id) &&
        standaloneTargets([id], [id], [id], blockObjectMapRef.current, historyLinksRef.current,
          preview?.meshes ?? EMPTY_WALL_OBSTACLES, groupsRef.current),
    };
  }, [documentStore, readExact]);
  const readFaceDocument = useCallback((id: string) => ({
    session: documentStore.session, revision: documentStore.revision, face: subObjectRef.current,
    selectedMeshIds: selectedMeshIdsRef.current, selectedCurveIds: selectedCurveIdsRef.current,
    meshes: sceneMeshesRef.current, layers: layersRef.current,
    locked: lockedMeshIdsRef.current, hidden: hiddenMeshIdsRef.current, deleted: deletedMeshIdsRef.current,
    linked: !!groupEditCtxRef.current || subdCagesRef.current.has(id) || blockObjectMapRef.current.has(id) ||
      documentStore.getSnapshot().sketchRectangleOwners.some(owner=>owner.meshId===id) ||
      historyLinksRef.current.has(id) || [...historyLinksRef.current.values()].includes(id) ||
      !!resultRef.current?.meshes.some(m => m.id === id),
  }), []);

  const {startFaceEdit,commitFaceEdit,handleSubObjectPushPull}=useProfilePushPull({
    exactRegistry,pickedFace,readFaceDocument,subObjectRef,sceneMeshesRef,lastCreatedIdsRef,rhinoOptionsRef,commit,log,
  });

  const faceCopyTicket=useRef<object | null>(null);
  const beginSubObjectFaceCopy=useCallback((face:SubObjectSelection, hit:TriMeshData) => {
    const pick=pickedFace.current;
    const id=face.meshId;
    const read=()=>readFaceDocument(id);
    const reject=(detail?:string)=>{
      log("error",detail ? "Copy face: "+detail
        : "Copy face: select one editable standalone planar mesh face.");
      return null;
    };
    const eligible=()=>!exactRegistry.current && !interactiveSessionRef.current && !clippingPlaneRef.current.enabled &&
      !selectedLightIdRef.current && !selectedAnnotationIdRef.current && !selectedClippingSectionIdRef.current &&
      pickedFace.current===pick && !!pick?.current() &&
      standaloneTargets([id],[id],[id],blockObjectMapRef.current,historyLinksRef.current,
        resultRef.current?.meshes ?? [],groupsRef.current) &&
      editableFaceSource(id,read())===hit;
    if (!eligible()) return reject();
    const normalLength=Math.hypot(...face.normal);
    if (!(normalLength>0 && Number.isFinite(normalLength))) return reject();
    try {
      const copy=beginFaceCopy(face,read);
      if (!copy || copy.source!==hit) return reject();
      const ticket=faceCopyTicket.current={};
      const {session,revision,marker}=documentStore;
      const authorized=()=>faceCopyTicket.current===ticket && documentStore.session===session &&
        documentStore.revision===revision && documentStore.marker===marker && eligible();
      const isCurrent=()=>authorized() && copy.current();
      const cancel=()=>{
        copy.cancel();
        if (faceCopyTicket.current===ticket) faceCopyTicket.current=null;
      };
      return {
        isCurrent,cancel,
        commit(offset:Pt) {
          const distance = Math.hypot(...offset);
          if (!isCurrent() || !Number.isFinite(distance) || distance<=1e-9) {cancel();return;}
          try {
            const newId=uid("mesh");
            const mesh=copy.finish(offset,newId,uniqueMeshName(hit.name+" Face Copy"));
            if (!mesh || !authorized()) return;
            if (allMeshesNow().some(other=>other.id===newId)) throw Error("Could not allocate a new object ID.");
            // Do not reuse finishCreatedMesh here: copying a face preserves its source layer.
            subObjectRef.current=null;
            pickedFace.current=undefined;
            setSubObjectSelection(null);
            commit({
              sceneMeshes:[...sceneMeshesRef.current,mesh],selectedMeshIds:[mesh.id],selectedCurveIds:[],
              archPropsMap:{...archPropsMapRef.current,[mesh.id]:defaultArchProps(mesh)},
            });
            lastCreatedIdsRef.current=[mesh.id];
            log("result","Copy face: added one open surface; the source is unchanged.");
          } catch (error) {
            reject(error instanceof Error ? error.message : String(error));
          } finally {cancel();}
        },
      };
    } catch (error) {
      return reject(error instanceof Error ? error.message : String(error));
    }
  },[allMeshesNow,commit,documentStore,log,readFaceDocument,uniqueMeshName]);


  const handleSubObjectInset = useCallback(
    (ratio: number) => {
      const sub = subObjectRef.current;
      if (!sub) {
        log("info", "Inset: Ctrl+Shift+Click any face on a solid to select it first.");
        return;
      }
      const r = Math.min(0.9, Math.max(0.01, ratio));
      applySubObjectTransform(sub, (m) => insetFaceLocal(m, sub, r), `Inset ${fmt2(r)}`);
    },
    [applySubObjectTransform, log],
  );

  const handleSubObjectDelete = useCallback(() => {
    const sub = subObjectRef.current;
    if (!sub) {
      log("info", "Delete face: Ctrl+Shift+Click any face on a solid to select it first.");
      return;
    }
    applySubObjectTransform(sub, (m) => deleteSubObjectFaceLocal(m, sub), "Delete face");
  }, [applySubObjectTransform, log]);

  const handleClearSubObject = useCallback(() => {
    solidCancelRef.current?.(); clearExactSelectionV2(); clearLegacySubObjects();
  }, [clearExactSelectionV2,clearLegacySubObjects]);

  const liveChainCage = useCallback((id:string) => {
    if (lockedMeshIdsRef.current.includes(id) || hiddenMeshIdsRef.current.includes(id) ||
        deletedMeshIdsRef.current.includes(id) || !sceneMeshesRef.current.some(m=>m.id===id)) return;
    return subdCagesRef.current.get(id);
  },[]);
  // A component carries its owner ID. Selecting that owner as well makes
  // whole-object actions (including Delete) target geometry the user did not pick.
  const selectComponents = useCallback((items:SubObjectSelection[], face:SubObjectSelection|null = null)=>{
    blueprintFocusRef.current = false;
    cadAnnotationPick.current = null;
    selectedAnnotationIdRef.current = null; setSelectedAnnotationId(null);
    selectedLightIdRef.current = null; setSelectedLightId(null);
    selectedMeshIdsRef.current=[]; setSelectedMeshIds([]);
    selectedCurveIdsRef.current=[]; setSelectedCurveIds([]);
    subObjectRef.current=face; setSubObjectSelection(face);
    pickedFace.current = face ? captureFacePick(face, () => readFaceDocument(face.meshId)) : undefined;
    syncNativeSubDSelection(items);
  },[syncNativeSubDSelection,readFaceDocument]);
  const selectComponentEdges = useCallback((physical: PhysicalEdgePick[], subd: SubObjectSelection[]) => {
    if (chainRef.current || subDPostSelectRef.current || interactiveSessionRef.current || exactRegistry.current) return;
    const merge = <T,>(previous: readonly T[], incoming: readonly T[], key: (item:T) => string) =>
      [...new Map([...previous, ...incoming].map(item => [key(item), item] as const)).values()];
    const masked = new Set(layersRef.current.filter(layer => layer.layerHidden || layer.layerLocked).map(layer => layer.name));
    const blocked = new Set([...lockedMeshIdsRef.current, ...hiddenMeshIdsRef.current, ...deletedMeshIdsRef.current]);
    const available = new Set(sceneMeshesRef.current.filter(mesh => !blocked.has(mesh.id) && !masked.has(mesh.layer || "Default")));
    const nextPhysical = merge(physicalEdgeRef.current.filter(p => available.has(p.source)),
      physical.filter(p => available.has(p.source)), p => JSON.stringify([p.source.id,p.edge]));
    const nextSubd = merge(nativeSubDSelectionRef.current, subd.filter(p => liveChainCage(p.meshId)),
      p => JSON.stringify([p.meshId,p.controlComponent]));
    if (!nextPhysical.length && !nextSubd.length) return;
    selectComponents(nextSubd);
    physicalEdgeRef.current = nextPhysical;
    setPhysicalEdgeSelection(nextPhysical);
    const count = nextPhysical.length + nextSubd.filter(p => p.kind === "edge").length;
    log("result", lang === "zh-CN" ? `已选择 ${count} 条子对象边。` : `Selected sub-object edges: ${count}.`);
  }, [selectComponents, liveChainCage, lang, log]);
  useEffect(() => {
    if (!physicalEdgeRef.current.length) return;
    const blocked = new Set([...hiddenMeshIds, ...lockedMeshIds, ...deletedMeshIds]);
    const masked = new Set(layers.filter(layer => layer.layerHidden || layer.layerLocked).map(layer => layer.name));
    const live = new Set(sceneMeshes);
    const marks = physicalEdgeRef.current.filter(p =>
      live.has(p.source) && !blocked.has(p.source.id) && !masked.has(p.source.layer || "Default"));
    if (marks.length !== physicalEdgeRef.current.length) {
      physicalEdgeRef.current = marks; setPhysicalEdgeSelection(marks);
    }
  }, [sceneMeshes, hiddenMeshIds, lockedMeshIds, deletedMeshIds, layers]);
  const edgeFilter=useSubDEdgeFilter(liveChainCage,selectComponents,log,lang==="zh-CN");
  const {begin:beginEdgeFilter,cancel:cancelEdgeFilter,advance:advanceEdgeFilter}=edgeFilter;
  const {finishChain,handleProfilePick}=useProfileSubDPicking({
    chainRef,subDPostSelectRef,nativeSubDSelectionRef,syncNativeSubDSelection,setSubDPostSelectKind,
    liveChainCage,selectComponents,lang,log,
  });
  const handleSelectSubObject = useCallback(
    (sub: SubObjectSelection | null, subtract = false, ctrl = false) => {
      // A preview triangle is not a selectable document face.
      if (exactPreviewCancel()) {handleClearSubObject(); return;}
      if(handleProfilePick(sub,subtract,ctrl))return;
      if (!sub) {
        subObjectRef.current = null;
        setSubObjectSelection(null);
        log("info", "Sub-object selection cleared.");
        return;
      }
      selectComponents([], sub);
      setRightDockOpen(true);
      setDockTab("properties");
      const kindLabel = sub.kind === "face" ? "Face" : sub.kind === "edge" ? "Edge" : "Vertex";
      const selectedOwner=exactRegistry.current?.get(sub.meshId);
      const archiveVersion=selectedOwner?.archive.version;
      log(
        "result",
        selectedOwner ? "Sub-object selected: " + kindLabel + " · ExactResize " +
          (archiveVersion===4 || archiveVersion==="canonical" ? "+0.05" : "-1") + " Preview (m)" :
          `Sub-object selected: ${kindLabel} (Area ${fmt2(sub.area)} m²) — drag Gumball normal or run PushPull / Inset.`,
      );
    },
    [log, selectComponents, handleProfilePick, exactPreviewCancel, handleClearSubObject],
  );

  const handleCapturedImage = useCallback(
    (dataUrl: string) => {
      if (documentStore.getSnapshot().cadLineReferences.length) {
        log("error", retainedExportNotice(rhinoOptionsRef.current.appearance.language === "zh-CN"));
        return;
      }
      try {
        const a = document.createElement("a");
        a.href = dataUrl;
        a.download = "tomo3d-render.png"; if(sheetCapture.current){sheetCapture.current(dataUrl);return;}
        document.body.appendChild(a);
        a.click();
        a.remove();
      } catch {
        /* PNG download is best-effort in the browser preview */
      }
      log("result", "Viewport captured to PNG.");
    },
    [documentStore, log],
  );

  const canUpdateArchProps = useCallback((ids: readonly string[]) => {
    const ctx = groupEditCtxRef.current;
    if (ctx?.kind !== "block") return true;
    const owner = blockInstancesRef.current.find(b=>b.id === ctx.instanceId);
    const selected = new Set(selectedMeshIdsRef.current);
    const unavailable = new Set([...lockedMeshIdsRef.current, ...hiddenMeshIdsRef.current, ...deletedMeshIdsRef.current]);
    const valid = owner && owner.blockName === ctx.blockName && !selectedCurveIdsRef.current.length &&
      ids.length === selected.size && new Set(ids).size === ids.length &&
      ids.every(id=>selected.has(id) && ctx.memberIds.includes(id) && owner.objectIds.includes(id) &&
        blockObjectMapRef.current.get(id) === owner.id && !unavailable.has(id) &&
        sceneMeshesRef.current.some(mesh=>mesh.id === id));
    if (!valid) log("error", lang === "zh-CN"
      ? "属性未修改。请仅选择当前图块中可见、未锁定的成员。"
      : "No changes. Select only visible, unlocked members of the block being edited.");
    return Boolean(valid);
  }, [lang, log]);

  const readSketchUpMaterialScope = useCallback(() => ({
    scene:sceneMeshesRef.current,arch:archPropsMapRef.current,
    layers:layersRef.current.map(({name,layerLocked,layerHidden})=>({name,layerLocked:!!layerLocked,layerHidden:!!layerHidden})),
    blocked:new Set([...lockedMeshIdsRef.current,...hiddenMeshIdsRef.current,...deletedMeshIdsRef.current,
      ...blockInstancesRef.current.flatMap(b=>b.objectIds),...subdCagesRef.current.keys(),
      ...historyLinksRef.current.keys(),...historyLinksRef.current.values()]),
  }),[]);
  const currentSketchUpMaterialIds = useCallback(():readonly string[] => {
    if (viewportInteractionProfile()!=="sketchup" || exactRegistry.current || groupEditCtxRef.current ||
        interactiveSessionRef.current || subObjectRef.current || nativeSubDSelectionRef.current.length ||
        selectedCurveIdsRef.current.length || selectedLightIdRef.current || selectedAnnotationIdRef.current) return NO_SKETCHUP_MATERIAL_IDS;
    return selectedMeshIdsRef.current.length ? selectedMeshIdsRef.current : NO_SKETCHUP_MATERIAL_IDS;
  },[]);
  const canSketchUpObjectPaint=useCallback(()=>viewportInteractionProfile()==="sketchup" &&
    !exactRegistry.current && !groupEditCtxRef.current && !interactiveSessionRef.current &&
    !activePrompt && !pointsOn && !subObjectRef.current && !nativeSubDSelectionRef.current.length &&
    !clippingPlaneRef.current.enabled && !clippingSectionsRef.current.some(section=>section.enabled) &&
    (displayModeRef.current==="shaded" || displayModeRef.current==="rendered"),[activePrompt,pointsOn]);
  const { sketchUpMaterialPicking, sketchUpPickedMaterial, setSketchUpPickedMaterial, sketchUpObjectPainting,
    sketchUpObjectPaintLease, sketchUpMaterialPickLease, stopSketchUpMaterialPick, stopSketchUpObjectPaint,
    beginSketchUpObjectPaint, paintSketchUpObject, beginSketchUpMaterialPick, sampleSketchUpMaterial,
    applySketchUpMaterial, editSketchUpMaterial } = useProfileMaterials({
    documentStore, currentSketchUpMaterialIds, readSketchUpMaterialScope, canSketchUpObjectPaint,
    canPick:useCallback(()=>viewportInteractionProfile()==="sketchup" && !exactRegistry.current &&
      !groupEditCtxRef.current && !interactiveSessionRef.current,[]),
    focusViewport:useCallback(()=>viewportPaneRef.current?.querySelector<HTMLCanvasElement>("canvas[data-model-viewport=true]")?.focus({preventScroll:true}),[]),
    groupMembers:useCallback(()=>groupsRef.current.flatMap(group=>group.ids),[]),
    refuseRectangleLegacyEdit, commit, lang, log,
  });

  const previewDefinitionAppearance = (id:string, materialId:ArchObjectProps["materialId"],
    presetId:ArchObjectProps["materialId"]) => {
    const ctx = groupEditCtxRef.current;
    if (ctx?.kind!=="block" || subObjectRef.current || !canUpdateArchProps([id])) return;
    const instances = blockInstancesRef.current;
    const owner = instances.find(o=>o.id===ctx.instanceId);
    const slot = owner?.objectIds.indexOf(id) ?? -1;
    const blocks = blocksRef.current;
    const defs = blocks.filter(b=>b.name.toLowerCase()===ctx.blockName.toLowerCase());
    const definitionMeshId = defs.length===1 && defs[0]?.meshes[slot]?.id;
    const zh = lang==="zh-CN";
    const refuse = () => log("error",zh
      ? "未写入。需同一定义的可见、未锁定分件，材质和外观一致，无覆盖或关联。"
      : "No changes. Need visible, unlocked separate members with matching material and appearance, no overrides or links.");
    if (!definitionMeshId) return refuse();
    const blocked = new Set([...hiddenMeshIdsRef.current,...lockedMeshIdsRef.current,...deletedMeshIdsRef.current,
      ...subdCagesRef.current.keys(),...historyLinksRef.current.keys(),...historyLinksRef.current.values()]);
    const maskedLayers = new Set(layersRef.current.filter(l=>l.layerHidden || l.layerLocked).map(l=>l.name));
    for (const m of sceneMeshesRef.current) if (maskedLayers.has(m.layer)) blocked.add(m.id);
    const draft = stageBlockAppearance({blocks,blockInstances:instances,meshes:sceneMeshesRef.current,
      archPropsMap:archPropsMapRef.current},{scope:"all-matching-slot-members",editInstanceId:ctx.instanceId,
      selectedMemberId:id,definitionMeshId,expectedMaterialId:materialId},presetId,blocked);
    if (!draft.ok) {
      if (draft.error==="Appearance already matches.") {
        log("result",zh ? "定义外观已一致，无需写入。" : draft.error);
        return;
      }
      return refuse();
    }
    const count = draft.affected.length;
    const {preset,change:finish} = draft;
    const detail = zh
      ? `将「${preset.nameZh}」写入「${ctx.blockName}」第 ${slot+1} 件？将更新 ${count} 个同槽成员的材质名和外观。新分件仅继承颜色与 PBR，不继承材质名。`
      : `Apply ${preset.name} to ${ctx.blockName}, slot ${slot+1}? Updates material and appearance of ${count} matching members. New separate inserts inherit RGB/PBR only, not material names.`;
    const revision = documentStore.revision;
    if (!window.confirm(detail+"\nRGB "+finish.color.join(", ")+" · "+(zh?"不透明度 / 粗糙度 / 金属度":"Opacity / Roughness / Metalness")+
      ": "+[finish.opacity,finish.roughness,finish.metalness].join(" / "))) return;
    if (revision!==documentStore.revision || ctx!==groupEditCtxRef.current || !canUpdateArchProps([id])) return refuse();
    commit({sceneMeshes:draft.patch.meshes,archPropsMap:draft.patch.archPropsMap});
    blocksRef.current = draft.patch.blocks;
    setBlocks(draft.patch.blocks);
    log("result",zh ? `已写入定义外观，影响 ${count} 个成员。` : `Definition appearance applied to ${count} members.`);
  };

  const handleUpdateArchProps = useCallback(
    (meshIds: string[], patch: Partial<ArchObjectProps>) => {
      if(refuseRectangleLegacyEdit("Properties",meshIds)) return;
      const next = { ...archPropsMapRef.current };
      for (const id of meshIds) {
        const mesh = allMeshesNow().find((m) => m.id === id);
        const base = next[id] ?? defaultArchProps(mesh);
        next[id] = { ...base, ...patch };
      }
      commit({archPropsMap:next});
    },
    [refuseRectangleLegacyEdit,allMeshesNow,commit],
  );

  const handleRenameMesh = useCallback(
    (meshId: string, name: string) => {
      if(refuseRectangleLegacyEdit("Rename",[meshId])) return;
      const source = allMeshesNow().find((m) => m.id === meshId);
      const clean = name.trim();
      if (!source || !clean || clean === source.name) return;
      const baked = bakeTransformed(
        [source],
        (m) => {
          const c = clone(m);
          c.name = clean;
          return c;
        },
        "replace",
      );
      const nextArch = { ...archPropsMapRef.current };
      const newId = baked.newIds[0];
      if (newId && newId !== source.id && nextArch[source.id]) nextArch[newId] = nextArch[source.id];
      commit({
        sceneMeshes: baked.sceneMeshes,
        hiddenMeshIds: baked.hiddenMeshIds,
        selectedMeshIds: baked.newIds,
        archPropsMap: nextArch,
      });
      log("result", `Renamed “${source.name}” to “${clean}”.`);
    },
    [refuseRectangleLegacyEdit,allMeshesNow, bakeTransformed, commit, log],
  );

  const handleResizeMesh = useCallback(
    (
      meshId: string,
      dims: { width?: number; depth?: number; height?: number; baseElevation?: number },
    ) => {
      if(refuseRectangleLegacyEdit("Resize",[meshId])) return;
      const source = allMeshesNow().find((m) => m.id === meshId);
      if (!source) return;
      const baked = bakeTransformed(
        [source],
        (m) => resizeMeshToDimensions(clone(m), dims),
        "replace",
      );
      const nextArch = { ...archPropsMapRef.current };
      const newId = baked.newIds[0];
      if (newId && newId !== source.id && nextArch[source.id]) nextArch[newId] = nextArch[source.id];
      commit({
        sceneMeshes: baked.sceneMeshes,
        hiddenMeshIds: baked.hiddenMeshIds,
        selectedMeshIds: baked.newIds,
        archPropsMap: nextArch,
      });
      log("result", `Resized ${source.name} — dimensions updated (Ctrl+Z to undo).`);
    },
    [refuseRectangleLegacyEdit,allMeshesNow, bakeTransformed, commit, log],
  );

  const handleAssignLayer = useCallback(
    (meshIds: string[], layer: string) => {
      if(refuseRectangleLegacyEdit("ChangeLayer",meshIds)) return;
      const idSet = new Set(meshIds);
      const sources = allMeshesNow().filter((m) => idSet.has(m.id));
      if (sources.length === 0 || !layer) return;
      const baked = bakeTransformed(
        sources,
        (m) => {
          const c = clone(m);
          c.layer = layer;
          return c;
        },
        "replace",
      );
      const nextArch = { ...archPropsMapRef.current };
      sources.forEach((src, i) => {
        const newId = baked.newIds[i];
        if (newId && newId !== src.id && nextArch[src.id]) nextArch[newId] = nextArch[src.id];
      });
      const nextLayers = layersRef.current.some((l) => l.name === layer)
        ? layersRef.current
        : [...layersRef.current, { name: layer, color: [170, 175, 182] as [number, number, number] }];
      commit({
        sceneMeshes: baked.sceneMeshes,
        hiddenMeshIds: baked.hiddenMeshIds,
        selectedMeshIds: baked.newIds,
        archPropsMap: nextArch,
        layers: nextLayers,
      });
      log("result", `Layer: ${sources.length} object(s) moved to “${layer}”.`);
    },
    [refuseRectangleLegacyEdit,allMeshesNow, bakeTransformed, commit, log],
  );

  /* ---------------- Wave L: live PBR edits + PointsOn deformation ---------------- */
  /**
   * Immutably patch PBR fields on the matching scene/eval mesh (same id, no
   * undo-history push — ArchInspector sliders fire continuously). Returns
   * whether any mesh was patched.
   */
  const handleUpdateMeshPbr = useCallback(
    (
      meshId: string,
      patch: {
        color?: [number, number, number];
        opacity?: number;
        roughness?: number;
        metalness?: number;
      },
    ): boolean => {
      if(refuseRectangleLegacyEdit("SetMaterial",[meshId,...selectedMeshIdsRef.current])) return false;
      if (exactRegistry.current) return false;
      const clamp01 = (v: number): number | undefined =>
        Number.isFinite(v) ? Math.min(1, Math.max(0, v)) : undefined;
      const clamp255 = (v: number): number => Math.round(Math.min(255, Math.max(0, v)));
      const color: [number, number, number] | undefined =
        patch.color && patch.color.every((v) => Number.isFinite(v))
          ? [clamp255(patch.color[0]), clamp255(patch.color[1]), clamp255(patch.color[2])]
          : undefined;
      const opacity = patch.opacity !== undefined ? clamp01(patch.opacity) : undefined;
      const roughness = patch.roughness !== undefined ? clamp01(patch.roughness) : undefined;
      const metalness = patch.metalness !== undefined ? clamp01(patch.metalness) : undefined;
      const apply = (m: TriMeshData): TriMeshData => ({
        ...m,
        ...(color ? { color } : {}),
        ...(opacity !== undefined ? { opacity } : {}),
        ...(roughness !== undefined ? { roughness } : {}),
        ...(metalness !== undefined ? { metalness } : {}),
      });
      let found = false;
      if (sceneMeshesRef.current.some((m) => m.id === meshId)) {
        found = true;
        const nextScene = sceneMeshesRef.current.map((m) => (m.id === meshId ? apply(m) : m));
        documentStore.updateLegacy({sceneMeshes:nextScene}, takeSnapshot);
      }
      const currentResult = resultRef.current;
      if (currentResult && currentResult.meshes.some((m) => m.id === meshId)) {
        found = true;
        const nextResult: EvaluationResult = {
          ...currentResult,
          meshes: currentResult.meshes.map((m) => (m.id === meshId ? apply(m) : m)),
        };
        replaceResult(nextResult);
      }
      if (color) {
        const cage = subdCagesRef.current.get(meshId);
        if (cage) subdCagesRef.current.set(meshId, { ...cage, color: [...color] as [number, number, number] });
      }
      return found;
    },
    [refuseRectangleLegacyEdit,documentStore, takeSnapshot, replaceResult],
  );

  /**
   * Live control-point deformation (`PointsOn` grip drag): curve points are
   * patched in scene/eval curves; SubD cage vertices are cloned, re-meshed
   * via `subdCageToMesh` (cage.smooth/level carry the display mode) and the
   * scene mesh is replaced under the same id. A SubD grip drag records one
   * undo snapshot, before its first move.
   */
  const handleMoveControlPoint = useCallback(
    (
      targetKind: "curve" | "subd",
      targetId: string,
      pointIndex: number,
      pos: [number, number, number],
      firstMove?: boolean,
    ) => {
      if (exactRegistry.current || pointIndex < 0 || !pos.every((v) => Number.isFinite(v))) return;
      if (targetKind === "subd") {
        const cage = subdCagesRef.current.get(targetId);
        if (!cage || pointIndex >= cage.vertices.length) return;
        /* Q-25B: SubD engine is a lazy chunk; it is warmed on mount and by
           every SubD command, so the cache is populated before a cage can
           be dragged. If it somehow is not, kick off the load and skip. */
        const subdApi = subdModuleCache;
        if (!subdApi) {
          void loadSubdModule();
          return;
        }
        if (firstMove) pushHistory();
        const next = subdApi.cloneSubDCage(cage);
        next.vertices[pointIndex] = [pos[0], pos[1], pos[2]] as [number, number, number];
        subdCagesRef.current.set(targetId, next);
        const regenerated = subdApi.subdCageToMesh(next, targetId);
        const prev = sceneMeshesRef.current.find((m) => m.id === targetId);
        const mesh: TriMeshData = prev
          ? {
              ...regenerated,
              ...(prev.opacity !== undefined ? { opacity: prev.opacity } : {}),
              ...(prev.roughness !== undefined ? { roughness: prev.roughness } : {}),
              ...(prev.metalness !== undefined ? { metalness: prev.metalness } : {}),
            }
          : regenerated;
        const nextScene = prev
          ? sceneMeshesRef.current.map((m) => (m.id === targetId ? mesh : m))
          : [...sceneMeshesRef.current, mesh];
        documentStore.updateLegacy({sceneMeshes:nextScene}, takeSnapshot);
        return;
      }
      const moved = (c: CurveData): CurveData | null =>
        pointIndex < c.points.length
          ? {
              ...c,
              points: c.points.map((p, i) =>
                i === pointIndex ? { x: pos[0], y: pos[1], z: pos[2] } : p,
              ),
            }
          : null;
      const applyToSceneCurve = (sceneIndex: number): boolean => {
        const source = sceneCurvesRef.current[sceneIndex];
        if (!source) return false;
        const nextCurve = moved(source);
        if (!nextCurve) return false;
        const nextCurves = sceneCurvesRef.current.map((c, i) => (i === sceneIndex ? nextCurve : c));
        documentStore.updateLegacy({sceneCurves:nextCurves}, takeSnapshot);
        return true;
      };
      const sceneIndex = sceneCurvesRef.current.findIndex((c) => c.id === targetId);
      if (sceneIndex >= 0) {
        applyToSceneCurve(sceneIndex);
        return;
      }
      const resultCurves = resultRef.current?.curves ?? [];
      let resultIndex = resultCurves.findIndex((c) => c.id === targetId);
      if (resultIndex < 0) {
        // Id-less curves get synthetic `curve_<filteredIndex>` grip ids in
        // Viewport3D — resolve against the same filtered combined list.
        const synthetic = /^curve_(\d+)$/.exec(targetId);
        if (!synthetic) return;
        const hidden = new Set(hiddenCurveIdsRef.current);
        const visible: Array<{ source: "result" | "scene"; index: number }> = [
          ...resultCurves.map((_, index) => ({ source: "result" as const, index })),
          ...sceneCurvesRef.current.map((_, index) => ({ source: "scene" as const, index })),
        ].filter((entry, idx) => {
          const curve =
            entry.source === "result" ? resultCurves[entry.index] : sceneCurvesRef.current[entry.index];
          return !hidden.has(curve?.id || `curve_${idx}`);
        });
        const hit = visible[Number.parseInt(synthetic[1] as string, 10)];
        if (!hit) return;
        if (hit.source === "scene") {
          applyToSceneCurve(hit.index);
          return;
        }
        resultIndex = hit.index;
      }
      const sourceCurve = resultCurves[resultIndex];
      const currentResult = resultRef.current;
      if (!sourceCurve || !currentResult) return;
      const nextCurve = moved(sourceCurve);
      if (!nextCurve) return;
      const nextResult: EvaluationResult = {
        ...currentResult,
        curves: currentResult.curves.map((c, i) => (i === resultIndex ? nextCurve : c)),
      };
      replaceResult(nextResult);
    },
    [documentStore, takeSnapshot, pushHistory, replaceResult],
  );

  /* ---------------- interactive Rhino viewport commands ---------------- */
  const cancelInteractiveSession = useCallback(
    (message = "Command canceled.", preserveSelection=false) => {
      const previous=interactiveSessionRef.current; previous?.exactDocumentCancel?.(); primitiveGate.reset(); lineStartGate.reset(); submitExactPick.current=null; exactContourCancel.current?.(); exactMoveCancel.current?.(); if(!previous)return;
      if (previous.cellPostSelect && !preserveSelection) {
        selectedMeshIdsRef.current = []; setSelectedMeshIds([]);
        selectedCurveIdsRef.current = []; setSelectedCurveIds([]);
      }
      localComponentPlacement.current?.lease.cancel();
      localComponentPlacement.current=null;
      interactiveSessionRef.current = null;
      setInteractiveSession(null);
      log("info", message);
    },
    [lineStartGate,primitiveGate,log],
  );

  const escapeInteractiveSession = useCallback(() => {
    if (viewportElevatorRef.current?.cancel()) return;
    const session=interactiveSessionRef.current;
    if (!session?.exactPencilReset?.()) cancelInteractiveSession();
  },[cancelInteractiveSession]);

  const commitArray = useCallback((result:ReturnType<typeof stageLegacyArray>,label="Array")=>{
    if (!result.ok) { log("error",label+": "+result.error); return; }
    const selectedMeshIds = result.addedMeshes.map(m=>m.id);
    const selectedCurveIds = result.addedCurves.map(c=>c.id!);
    commit({sceneMeshes:[...sceneMeshesRef.current,...result.addedMeshes],
      sceneCurves:[...sceneCurvesRef.current,...result.addedCurves],
      subdCages:result.subdCages, archPropsMap:result.archPropsMap, selectedMeshIds, selectedCurveIds, ...(result.groups ? { groups: result.groups } : {})});
    lastCreatedIdsRef.current = [...selectedMeshIds,...selectedCurveIds];
    setLastCommand(label);
    log("result",label+": "+result.count+" items per source, including originals.");
  },[commit,log]);

  // Every array entry must resolve the whole selection, never an editable subset.
  const arraySources = useCallback((label: string, targets?: string[]) => {
    const selected = [...selectedMeshIdsRef.current, ...selectedCurveIdsRef.current];
    const meshes = resolveSelected().filter(m => !hiddenMeshIdsRef.current.includes(m.id));
    const curves = resolveSelectedCurves();
    const editable = [...meshes.map(m => m.id), ...curves.map(c => c.id)];
    if (groupEditCtxRef.current || !standaloneTargets(targets ?? selected, selected, editable,
        blockObjectMapRef.current, historyLinksRef.current, resultRef.current?.meshes ?? [], groupsRef.current)) {
      log("error", label + ": reselect editable standalone objects without groups, blocks or history links.");
      return;
    }
    return {meshes, curves};
  }, [log, resolveSelected, resolveSelectedCurves]);

  const commitLinearArray = useCallback((targets: string[] | undefined, options: Record<string,string>, label = "ArrayLinear", requirePreview = false) => {
    const sources = arraySources(label, targets);
    if (!sources) return;
    const {meshes, curves} = sources;
    const existing = new Set([...allMeshesNow(), ...sceneCurvesRef.current].flatMap(o => o.id ? [o.id] : []));
    const result = stageLegacyArray(options, meshes, curves, subdCagesRef.current, archPropsMapRef.current, existing, requirePreview, groupsRef.current, groupEditCtxRef.current?.kind === "group" ? groupEditCtxRef.current.name : undefined);
    if (result.ok) lastInteractiveCommitAtRef.current = performance.now();
    commitArray(result, label);
  }, [allMeshesNow, arraySources, commitArray]);

  const prepareMove = useCallback((ids: readonly string[], delta: Pt, moveCurves = false) => {
    if (groupEditCtxRef.current?.kind === "block" || !blockInstancesRef.current.length) return;
    const scene = { blocks: blocksRef.current, blockInstances: blockInstancesRef.current, meshes: sceneMeshesRef.current };
    const unavailable = new Set([...hiddenMeshIdsRef.current, ...lockedMeshIdsRef.current,
      ...deletedMeshIdsRef.current, ...subdCagesRef.current.keys()]);
    const curves = sceneCurvesRef.current;
    const curveIds = new Set(curves.map(c => c.id));
    const meshStage = stageBlockMoves(scene, moveCurves ? ids.filter(id => !curveIds.has(id)) : ids, delta, unavailable);
    if (!meshStage.ok) return meshStage;
    if (!moveCurves) return { ...meshStage, movedCurves: new Map<string, CurveData>() };
    const curveStage = stageCurveBlockMoves({
      ...scene, blockInstances: meshStage.patch.blockInstances ?? scene.blockInstances, curves,
    }, ids, delta, new Set([...unavailable, ...hiddenCurveIdsRef.current, ...lockedCurveIdsRef.current]));
    if (!curveStage.ok) return curveStage;
    return { ...meshStage, movedCurves: curveStage.moved,
      patch: curveStage.moved.size ? { blockInstances: curveStage.instances } : meshStage.patch };
  }, []);

  const checkOrdinaryScale = useRef(createOrdinaryScaleGuard());
  const readOrdinaryScale = useCallback((ids:readonly string[]):OrdinaryScaleState => {
    const scene = documentStore.getSnapshot();
    if (!ids.length || viewportInteractionProfile() !== "rhino" || scene.exactRegistry || groupEditCtxRef.current ||
        subObjectRef.current || nativeSubDSelectionRef.current.length || physicalEdgeRef.current.length ||
        selectedLightIdRef.current || selectedAnnotationIdRef.current || selectedClippingSectionIdRef.current)
      return {kind:"legacy"};

    const target = new Set(ids);
    const sources = [...scene.sceneMeshes,...scene.sceneCurves].flatMap(owner=>
      owner.id && target.has(owner.id) ? [{id:owner.id,owner}] : []);
    const preview = resultRef.current;
    const previews = [...(preview?.meshes ?? []),...(preview?.curves ?? []).flatMap(curve=>curve.id ? [{id:curve.id}] : [])];
    if (ids.some(id=>subdCagesRef.current.has(id)) || scene.sketchRectangleOwners.some(owner=>target.has(owner.meshId)) ||
        !standaloneTargets(ids,ids,sources.map(source=>source.id),blockObjectMapRef.current,historyLinksRef.current,previews,groupsRef.current))
      return {kind:"legacy"};

    const selected = [...selectedMeshIdsRef.current,...selectedCurveIdsRef.current];
    const selectedSet = new Set(selected);
    const hidden = new Set([...scene.hiddenMeshIds,...scene.hiddenCurveIds,...scene.deletedMeshIds,
      ...lockedMeshIdsRef.current,...lockedCurveIdsRef.current]);
    if (selected.length !== target.size || selectedSet.size !== target.size || selected.some(id=>!target.has(id)) ||
        sources.some(({id,owner})=>{
          const layer = layersRef.current.find(row=>row.name === (owner.layer || "Default"));
          return hidden.has(id) || !layer || (("kind" in owner)
            ? layer.layerHidden?.curveIds.includes(id) || layer.layerLocked?.curveIds.includes(id)
            : layer.layerHidden?.meshIds.includes(id) || layer.layerLocked?.meshIds.includes(id));
        })) return {kind:"blocked"};
    return {kind:"ready",document:documentStore.session,revision:documentStore.revision,
      viewport:viewportInteractionGeneration(),sources};
  }, [documentStore]);

  const submitExactPick=useRef<((p:NonNullable<SessionStepOutcome["exactPrimitiveV2"]>)=>Promise<void>) | null>(null),exactContourCancel=useRef<()=>void>(),exactMoveCancel=useRef<()=>void>();
  const applyInteractiveOutcome = useCallback(
    (outcome: SessionStepOutcome) => {
      const lightOptions=interactiveSessionRef.current?.options??{};
      if (outcome.exactPrimitiveV2) {
        const submit=submitExactPick.current;submitExactPick.current=null;
        interactiveSessionRef.current=null;setInteractiveSession(null);
        if(submit)void submit(outcome.exactPrimitiveV2);return;
      }
      if (!checkOrdinaryScale.current(interactiveSessionRef.current,outcome,readOrdinaryScale)) {
        interactiveSessionRef.current = null;
        setInteractiveSession(null);
        log("info", rhinoOptionsRef.current.appearance.language === "zh-CN"
          ? "Scale 已取消：对象、选区或工程已改变。请重新选择对象和基点。未修改模型。"
          : "Scale cancelled: the selection or document changed. Reselect objects and a base point. No geometry changed.");
        return;
      }
      const plane = interactiveSessionRef.current?.facePlane;
      if (plane && !plane.current()) {
        outcome = {status:"cancel",session:null,logMessage:"Polyline OnFace: face or layer changed. Nothing added."};
      }
      if (outcome.acceptCellSelection && outcome.session?.cellPostSelect) {
        const sources = arraySources("Array", outcome.session.selectedTargetIds);
        if (!sources) return;
        const ready = beginCell(cplaneRef.current, sources.meshes, sources.curves);
        if (!ready.session) {
          log("info", ready.logMessage!);
          return;
        }
        outcome = {...ready,session:{...ready.session,cellPostSelect:true}};
      }
      const transform = outcome.transformAction;
      if (transform?.kind === "scale2d" && unsupportedScale2D(sceneCurvesRef.current,new Set(transform.targetIds))) {
        outcome = {status:"cancel",session:null,logMessage:"Scale2D: only Line and Polyline curves are supported. Nothing changed."};
      }
      let authoredRectangle:readonly Vec3[]|undefined;
      const rectangleFace = interactiveSessionRef.current?.sketchRectangleFace;
      const circleFace = interactiveSessionRef.current?.sketchCircleFace;
      const shapeFace = rectangleFace ?? circleFace;
      if (shapeFace && outcome.status === "commit") {
        const curve = outcome.newCurves?.length === 1 ? outcome.newCurves[0] : undefined;
        const valid = !exactRegistry.current && !groupEditCtxRef.current &&
          shapeFace.session === documentStore.session && shapeFace.revision === documentStore.revision &&
          viewportInteractionProfile() === "sketchup" && shapeFace.layer === activeLayerRef.current &&
          layersRef.current.some(layer => layer.name === shapeFace.layer && !layer.layerHidden && !layer.layerLocked);
        const face = valid && curve?.closed && (circleFace ? makeCircleSurface(curve) : makeRectangleSurface(curve.points));
        if(face && curve && rectangleFace) authoredRectangle=curve.points;
        const zh = rhinoOptionsRef.current.appearance.language === "zh-CN";
        const label=circleFace ? (zh ? "圆形" : "Circle") : (zh ? "矩形" : "Rectangle");
        outcome = face
          ? {...outcome, newCurves:undefined, newMeshes:[face],
            logMessage:zh ? `${label}面已建立。按 P 推拉。` : `${label} face created. Press P to Push/Pull.`}
          : {status:"cancel",session:null,
            logMessage:circleFace
              ? (zh ? "无法建立圆形面。请检查图层，再选择圆心和半径。" : "Could not create the circle face. Check the layer and choose a center and radius again.")
              : (zh ? "无法建立矩形面。请检查图层并重新拾取两个角点。" : "Could not create the rectangle face. Check the layer and pick two corners again.")};
      }
      const componentTransform = interactiveSessionRef.current?.componentTransform;
      const commandName = interactiveSessionRef.current?.commandName ?? "Command", exactArray=interactiveSessionRef.current?.exactArray;
      interactiveSessionRef.current = outcome.session;
      setInteractiveSession(outcome.session);
      if(outcome.createAction?.light){const light=lightFromPlacement(outcome.createAction.light,lightOptions,rhinoOptionsRef.current.units);if(!light)log("error","Invalid light parameters.");else void appendSceneLight(light).then(ok=>{if(ok)log("result",outcome.logMessage??light.kind+" created.");});return;}
      if (outcome.blockAction) { const b=outcome.blockAction; blockInstancesCommand({name:b.name,options:b.options,targetIds:b.ids,
        num:(names,fallback)=>Number(b.options[names[0]!] ?? fallback),vec:()=>b.point,applySelection:()=>{}});return; }
      if(exactArray){applyExactArrayOutcomeV2(exactArray,outcome);if(!outcome.session){if(outcome.logMessage)log("info",outcome.logMessage);return;}}
      if(transform?.kind==="move"&&transform.translate&&transform.targetIds.length===1&&sceneLightsRef.current.some(l=>l.id===transform.targetIds[0])){if(transform.copy)log("info","Move: Copy is not supported for scene lights.");else if(handleMoveLight(transform.targetIds[0]!,transform.translate))log("result",outcome.logMessage??"Moved light.");return;}
      if(outcome.transformAction && refuseRectangleLegacyEdit(commandName,outcome.transformAction.targetIds)) return;
      if (componentTransform && outcome.transformAction) {
        const action = outcome.transformAction;
        if (action.kind === "move" && action.translate) componentTransform.finish({ translate: action.translate });
        if (action.kind === "scale1d" && action.pivot && action.scaleAxis && action.scaleFactor !== undefined) {
          componentTransform.finish(componentScale1D(action.pivot, action.scaleAxis, action.scaleFactor, action.copy));
        }
        return;
      }
      if (transform?.kind === "array_linear") {
        commitLinearArray(transform.targetIds, { Count: String(transform.arrayCount), Step: transform.arrayVector?.join(",") ?? "" }, "ArrayLinear", true);
        return;
      }
      if (outcome.transformAction?.kind === "array_polar") {
        const action = outcome.transformAction;
        const sources = arraySources("ArrayPolar", action.targetIds);
        if (!sources) return;
        const {meshes, curves} = sources;
        const transforms = polarTransforms(action.pivot ?? [0,0,0],action.arrayCount ?? 6,action.rotateDegZ ?? 360,undefined,action.polarNormal);
        if (!transforms.length) { log("error","ArrayPolar: invalid center, count or angle."); return; }
        const existing = new Set([...allMeshesNow(),...sceneCurvesRef.current].flatMap(o=>o.id ? [o.id] : []));
        commitArray(stageArrayOffsets(transforms,meshes,curves,subdCagesRef.current,archPropsMapRef.current,existing),"ArrayPolar");
        return;
      }
      if (outcome.cellEdit) {
        const {cell,offsets} = outcome.cellEdit;
        const sources = arraySources("Array", [...cell.meshes,...cell.curves].map(o => o.id!));
        if (!sources) return;
        const meshes = new Set(sources.meshes), curves = new Set(sources.curves);
        if (cell.meshes.some(m=>!meshes.has(m)) || cell.curves.some(c=>!curves.has(c))) {
          log("error","Array: selection changed. Reselect the sources.");
          return;
        }
        const existing = new Set([...allMeshesNow(),...sceneCurvesRef.current].flatMap(o=>o.id ? [o.id] : []));
        commitArray(stageArrayOffsets(offsets,cell.meshes,cell.curves,subdCagesRef.current,archPropsMapRef.current,existing));
        return;
      }
      const move = outcome.transformAction;
      const owner = groupEditCtxRef.current;
      if (owner?.kind === "block" && move?.kind==="move" && move.translate) {
        const draft=stageBlockMemberMove({...documentStore.getSnapshot(),blocks:blocksRef.current,blockInstances:blockInstancesRef.current},owner.instanceId,move.targetIds,move.translate,
          new Set([...lockedMeshIdsRef.current,...lockedCurveIdsRef.current,...hiddenMeshIdsRef.current,...hiddenCurveIdsRef.current]));
        if (!draft) log("error","BlockEdit: the selected Move could not be applied to every instance.");
        else if (commit(draft.patch) && outcome.logMessage) log("result",outcome.logMessage);
        return;
      }
      const placement = (move?.kind === "move" || move?.kind === "copy") && move.translate
        ? prepareMove(move.targetIds, move.translate, move.kind === "move") : undefined;
      if (placement && !placement.ok) { log("error", (move?.kind === "copy" ? "Copy: " : "Move: ") + placement.error); return; }
      const edit = outcome.fillet ?? outcome.chamfer;
      if (edit) {
        const kind = "arc" in edit ? "Fillet" : "Chamfer";
        const addition = { ...("arc" in edit ? edit.arc : edit.line), id: uid("crv"), layer: activeLayerRef.current, name: uniqueCurveName(kind) };
        const curves = applyCornerEdit(sceneCurvesRef.current, edit, addition);
        const eligible = outcome.chamfer || outcome.fillet?.fromPicks
          ? !groupEditCtxRef.current && edit.original.every(c=>!c.bakeSource && !hiddenCurveIdsRef.current.includes(c.id!) &&
              !lockedCurveIdsRef.current.includes(c.id!) && !blockInstancesRef.current.some(b=>b.objectIds.includes(c.id!)))
          : edit.original.every(c => resolveSelectedCurves().includes(c));
        if (!curves || !eligible) {
          log("error", `${kind}: source lines changed. Reselect both lines.`);
          return;
        }
        commit({ sceneCurves: curves, selectedCurveIds: [addition.id], selectedMeshIds: [] });
        lastCurveRef.current = addition;
        lastInteractiveCommitAtRef.current = performance.now();
        log("result", outcome.logMessage!);
        return;
      }
      if (authoredRectangle && outcome.newMeshes?.length===1) {
        const rectangle=outcome.newMeshes[0];
        const fresh={...rectangle,id:uid("mesh"),name:uniqueMeshName(rectangle.name || "Rectangle"),layer:activeLayerRef.current};
        if(rectangleRegionStoreRef.current?.mint(authoredRectangle,fresh)) {
          lastCreatedIdsRef.current=[fresh.id];
          lastInteractiveCommitAtRef.current=performance.now();
          log("result",devRectangleRegions
            ? (lang==="zh-CN"?"矩形面已建立。按 F 内偏移或 P 推拉。":"Rectangle face created. Use F to offset or P to pull.")
            : (lang==="zh-CN"?"矩形面已建立。用 SuperLine 分面，或按 P 推拉。":"Rectangle face created. Use SuperLine to split, or P to pull."));
          return;
        }
        if(!rectangleRegionStoreRef.current) {
          endColdStart();
          // Leave the saved project ordinary while the feature is off. Only
          // this actual, validated SU R authoring outcome may issue a ticket.
          const authored=documentStore.createAuthoredRectangle(authoredRectangle,fresh,()=>uid("rect"),takeSnapshot,publishPatch);
          if(authored) {
            if(outcome.logMessage)log("result",outcome.logMessage);
            lastCreatedIdsRef.current=[authored.id];
            lastInteractiveCommitAtRef.current=performance.now();
            return;
          }
        }
      }
      if (outcome.logMessage) {
        log(outcome.status === "commit" ? "result" : "info", outcome.logMessage);
      }
      /* One Undo snapshot for the whole outcome, even when it carries both
         meshes and curves: record history once, then commit without recording. */
      const willCommitGeometry =
        (outcome.newMeshes !== undefined && outcome.newMeshes.length > 0) ||
        (outcome.newCurves !== undefined && outcome.newCurves.length > 0) ||
        outcome.transformAction !== undefined;
      if (willCommitGeometry) pushHistory();
      if (willCommitGeometry) {
        /* Remember when interactive geometry last landed so an accidental
           "right-click to finish" cannot relaunch the same command. */
        lastInteractiveCommitAtRef.current = performance.now();
      }
      if (outcome.newMeshes && outcome.newMeshes.length > 0) {
        const existingIds = new Set(allMeshesNow().map((x) => x.id));
        const fresh = outcome.newMeshes.map((m) => {
          const copy = clone(m);
          if (!copy.id || existingIds.has(copy.id)) copy.id = uid("mesh");
          copy.name = uniqueMeshName(copy.name || commandName);
          copy.layer = activeLayerRef.current;
          return copy;
        });
        /* The source curve has been consumed into a solid: drop it from the
           selection so a repeated ExtrudeCrv cannot stack a duplicate solid
           onto the same old profile. */
        const syncedMeshes = attachAndSyncNewBlockObjects(fresh, []);
        commit(
          {
            ...syncedMeshes.patch, sceneMeshes: [...sceneMeshesRef.current, ...fresh, ...syncedMeshes.extraMeshes],
            selectedMeshIds: fresh.map((m) => m.id),
            selectedCurveIds: [],
          },
          false,
        );
        lastCreatedIdsRef.current = fresh.map((m) => m.id);
        lastInteractiveCommitAtRef.current = performance.now();
      }
      if (outcome.newCurves && outcome.newCurves.length > 0) {
        const freshCurves = outcome.newCurves.map((c) => {
          const stored = clone(c);
          stored.id = uid("crv");
          stored.name = uniqueCurveName(stored.name || commandName);
          stored.layer = activeLayerRef.current;
          stored.color = stored.color || [61, 211, 245];
          return stored;
        });
        const syncedCurves = attachAndSyncNewBlockObjects([], freshCurves);
        commit(
          {
            ...syncedCurves.patch, sceneCurves: [...sceneCurvesRef.current, ...freshCurves, ...syncedCurves.extraCurves],
            selectedCurveIds: freshCurves.map((c) => c.id as string),
          },
          false,
        );
        lastCreatedIdsRef.current = [
          ...(outcome.newMeshes?.length ? lastCreatedIdsRef.current : []),
          ...freshCurves.map(c => c.id!),
        ];
        lastCurveRef.current = freshCurves[freshCurves.length - 1] ?? null;
      }
      if (
        outcome.transformAction &&
        outcome.transformAction.kind !== "array_rect"
      ) {
        const t = outcome.transformAction;
        const targetSet = new Set(t.targetIds);
        const sources = allMeshesNow().filter((m) => targetSet.has(m.id));
        if (t.kind === "scale1d") {
          const pivot: Pt = t.pivot ?? [0, 0, 0];
          const axis: Pt = t.scaleAxis ?? [1, 0, 0];
          const factor = t.scaleFactor ?? 1;
          const scale = (mesh: TriMeshData) => scaleMeshAlongAxis(mesh, pivot, axis, factor);
          const baked = bakeTransformed(sources, scale, t.copy ? "copy" : "replace");
          // Keep editable control points aligned with the preview, even after Tab or Undo.
          sources.forEach((source, i) => {
            const cage = subdCagesRef.current.get(source.id);
            const id = baked.newIds[i];
            if (!cage || !id) return;
            const next = clone(cage);
            next.vertices = cage.vertices.map(componentScale1D(pivot, axis, factor).scalePoint);
            if (factor < 0) next.faces.forEach(face => face.reverse());
            if (t.copy) next.name += "_Copy";
            subdCagesRef.current.set(id, next);
          });
          const curves = [...sceneCurvesRef.current];
          const ids: string[] = [];
          sceneCurvesRef.current.forEach((curve, i) => {
            if (!curve.id || !targetSet.has(curve.id)) return;
            const next = scaleCurveAlongAxis(curve, pivot, axis, factor);
            next.id = t.copy ? uid("crv") : curve.id;
            if (t.copy) {
              next.name = (curve.name || curve.kind) + "_Copy";
              curves.push(next);
            } else curves[i] = next;
            ids.push(next.id);
          });
          const scaleCopyMap = t.copy ? new Map<string, string>([...sources.map((s, i) => [s.id, baked.newIds[i]!] as const), ...ids.map((nid, i) => [sceneCurvesRef.current.filter(c => c.id && targetSet.has(c.id))[i]?.id ?? "", nid] as const)].filter(([k, v]) => k && v)) : undefined;
          const scaleGroups = scaleCopyMap ? cloneCopiedGroups(groupsRef.current, scaleCopyMap, groupEditCtxRef.current?.kind === "group" ? groupEditCtxRef.current.name : undefined) : undefined;
          const scaleBlocks = scaleCopyMap ? cloneCopiedBlockInstances(blockInstancesRef.current, scaleCopyMap, componentScale1D(pivot, axis, factor).scalePoint, () => uid("blk"), factor) : undefined;
          commit({ sceneMeshes: baked.sceneMeshes, hiddenMeshIds: baked.hiddenMeshIds,
            archPropsMap: t.copy ? copiedArchProps(archPropsMapRef.current, sources, baked.newIds) : undefined,
            ...(scaleGroups ? { groups: scaleGroups } : {}), ...(scaleBlocks ? { blockInstances: scaleBlocks } : {}),
            selectedMeshIds: baked.newIds, sceneCurves: curves, selectedCurveIds: ids }, false);
          lastCreatedIdsRef.current = [...baked.newIds, ...ids];
        } else {
          const plan = interactiveAffine(t);
          if (!plan) return;
          const { affine, copy, edit } = plan;
          const editable = sources.filter(m =>
            !lockedMeshIdsRef.current.includes(m.id) && !hiddenMeshIdsRef.current.includes(m.id));
          const curveEdit = editCurves(sceneCurvesRef.current, targetSet,
            c => placement?.movedCurves.get(c.id!) ?? edit(c),
            lockedCurveIdsRef.current, hiddenCurveIdsRef.current, copy ? () => uid("crv") : undefined);
          const baked = bakeTransformed(
            editable,
            (m) => placement?.moved.get(m.id) ?? transformMeshLocal(m, affine),
            copy ? "copy" : "replace",
          );
          const copyMap = copy ? new Map<string, string>([...editable.map((s, i) => [s.id, baked.newIds[i]!] as const), ...(curveEdit?.selectedCurveIds ?? []).map((nid, i) => [sceneCurvesRef.current.filter(c => c.id && targetSet.has(c.id) && !lockedCurveIdsRef.current.includes(c.id) && !hiddenCurveIdsRef.current.includes(c.id))[i]?.id ?? "", nid] as const)].filter(([k, v]) => k && v)) : undefined;
          const copyGroups = copyMap ? cloneCopiedGroups(groupsRef.current, copyMap, groupEditCtxRef.current?.kind === "group" ? groupEditCtxRef.current.name : undefined) : undefined;
          const copyBlocks = copyMap && !placement ? cloneCopiedBlockInstances(blockInstancesRef.current, copyMap, affinePointTransform(affine), () => uid("blk"), affine.scale ? (affine.scale[0] + affine.scale[1] + affine.scale[2]) / 3 : 1, affine.rotateDeg?.[2] ?? 0) : undefined;
          const committedCopy = commit(
            {
              ...(copy
                ? (copyBlocks ? { blockInstances: copyBlocks } : copiedBlockPatch(blockInstancesRef.current, placement, editable, baked.newIds, () => uid("blk")))
                : placement?.patch),
              ...(copyGroups ? { groups: copyGroups } : {}),
              archPropsMap: copy && (t.kind === "scale" || t.kind === "copy")
                ? copiedArchProps(archPropsMapRef.current, editable, baked.newIds) : undefined,
              subdCages: stageAffineSubDCages(subdCagesRef.current, editable, baked.newIds, affine),
              sceneMeshes: baked.sceneMeshes,
              hiddenMeshIds: baked.hiddenMeshIds,
              selectedMeshIds: baked.newIds,
              ...curveEdit,
            },
            false,
          );
          if (committedCopy && copy && (t.kind === "move" || t.kind === "copy" || t.kind === "rotate" || t.kind === "scale") &&
              baked.newIds.length + (curveEdit?.selectedCurveIds?.length ?? 0) > 0) {
            lastSketchCopyRef.current = {
              documentSession: documentStore.session, revision: documentStore.revision,
              sourceIds: [...t.targetIds], spawnedMeshIds: [...baked.newIds],
              spawnedCurveIds: [...(curveEdit?.selectedCurveIds ?? [])],
              kind: t.kind === "rotate" ? "rotate" : t.kind === "scale" ? "scale" : "move",
              translate: t.translate, pivot: t.pivot, rotateDegZ: t.rotateDegZ, rotateAxis: t.rotateAxis,
              scaleFactor: t.scaleFactor,
            };
          }
          lastCreatedIdsRef.current = [...baked.newIds, ...(curveEdit?.selectedCurveIds ?? [])];
        }
      }
      if (outcome.editDot) {
        const {id, text} = outcome.editDot, current = annotationsRef.current;
        if (!current.some(a => a.id === id && a.kind === "dot" && a.text !== text)) return;
        commit({annotations: current.map(a => a.id === id && a.kind === "dot" ? {...a, text} : a)});
      }
      const createAct = outcome.createAction;
      if (createAct) {
        const p = createAct.points[0] ?? [0, 0, 0];
        const toVec = (pt: [number, number, number]): Vec3 => ({ x: pt[0], y: pt[1], z: pt[2] });
        const appendAnnotation = (annotation: DraftingAnnotation) => {
          if (commit({annotations: [...annotationsRef.current, annotation]})) setSelectedAnnotationId(annotation.id);
        };
        if (createAct.kind === "dot") {
          appendAnnotation({ id: uid("anno"), kind: "dot", position: toVec(p), radius: 0.45, text: createAct.text });
        } else if (createAct.kind === "text") {
          appendAnnotation({
            id: uid("anno"),
            kind: "text",
            value: createAct.text ?? "Label",
            insertion: toVec(p),
            height: 1.2,
            ...createAct.textContent,
          });
        } else if (createAct.kind === "leader") {
          appendAnnotation({
            id: uid("anno"),
            kind: "leader",
            points: createAct.points.map(toVec),
            text: createAct.text ?? "Note",
          });
        } else if (createAct.kind === "dim" || createAct.kind === "dim_aligned" || createAct.kind === "dim_chain") {
          const dimension=createDimensionAnnotation(createAct,createAct.editDimensionId??uid("anno"),layoutSheetRef.current.dimensionStyle);if(dimension){if(createAct.editDimensionId)commit({annotations:annotationsRef.current.map(a=>a.id===dimension.id?dimension:a)});else appendAnnotation(dimension);}
        }
      }
      if (outcome.status === "commit" && !outcome.logMessage) {
        log("result", `${commandName} complete.`);
      }
    },
    [allMeshesNow, arraySources, refuseRectangleLegacyEdit, attachAndSyncNewBlockObjects, readOrdinaryScale, bakeTransformed, commit, commitArray, commitLinearArray, devRectangleRegions, documentStore, log, prepareMove, pushHistory, publishPatch, takeSnapshot, uniqueCurveName, uniqueMeshName,appendSceneLight,handleMoveLight],
  );
  const { beginInteractiveSession } = useCommandSessionStart({
    documentStore, setActivePrompt, setLastCommand, setInteractiveSession, setHoverPoint,
    activeLayerRef, interactiveSessionRef, hoverPointRef, viewportLayoutRef, cameraPresetRef,
    cplaneRef, log, submitExactPick,readPane:()=>viewportLayoutRef.current==="single"?cameraPresetRef.current:activeModelPaneRef.current,readDimensionStyle:()=>layoutSheetRef.current.dimensionStyle,
  });
  const exactEligible=useCallback((_intent?:"blueprint")=>{
    const d=documentStore.getSnapshot();
    return !documentStore.hasNonBlueprintHistory&&!documentStore.getKernelReadProjection()&&!defaultKernelCommand.current&&
      !d.sceneMeshes.length&&!d.sceneCurves.length&&!d.cadLineReferences.length&&!d.sketchRectangleOwners.length&&!d.exactRegistry&&!readExactGeometryExtras();
  },[documentStore,readExactGeometryExtras]);
  const bakePublication=graphRef.currentEvaluation, handleBakeBlueprintToScene=useCallback(async(target:ExactBlueprintBakeSelectionV2)=>{
    const published=bakePublication,ready=published?.result.exactBlueprint,session=documentStore.session,layerName=activeLayerRef.current,layerVersion=activeLayerVersion.current;
    if(!published||published.result!==result||graphRef.currentEvaluation!==published||!ready?.complete||!ready.pins.length){log("info","Bake: compile a current supported exact Blueprint output first.");return;}
    const current=()=>documentStore.session===session&&graphRef.currentEvaluation===published&&!interactiveSessionRef.current&&
      activeLayerVersion.current===layerVersion&&!groupEditCtxRef.current;
    const owner=exactV2.active()??await exactV2.ensure(()=>current()&&exactEligible("blueprint")),lease=exactV2.current(); if(!owner||!lease||!current()||owner!==exactV2.active()){log("info","Bake: use a writable exact document or an empty scene.");return;}
    const layer=resolveExactBlueprintLayerV2(documentStore.getKernelReadProjectionV2(),layerName,layersRef.current.find(row=>row.name===layerName)); if(layer.kind==="rejected"){log("info","Bake: "+layer.reason);return;}
    const receipt=Object.freeze({graph:published.graph,evaluationRevision:published.revision,complete:ready.complete,pins:ready.pins});
    const destination=target.kind==="all"?target:resolveExactBlueprintBakeSelectionV2(published.graph,receipt.pins,target.nodeIds); if(!destination){log("info","Bake: no unambiguous current exact outputs for this selection.");return;}
    const planned=prepareExactBlueprintBakeV2(receipt,receipt,destination,lease,()=>uid("body"),layer.layer); if(planned.kind!=="ready"){log("error","Bake: "+planned.reason+". No geometry changed.");return;}
    const baked=await owner.controller.bakeBlueprint(planned.lease,planned.request);
    if(baked.kind==="published")log("result","Bake: "+planned.request.outputs.length+" exact B-Rep bodies in one Rust edit."); else log("error","Bake: Rust returned "+baked.kind+". No mesh fallback was used.");
  },[bakePublication,documentStore,exactEligible,exactV2,graphRef,log,result]);
  const blueprintMove=useBlueprintPreviewMoveV2({graph:graphRef,result:()=>resultRef.current,workspace:documentStore,exact:exactV2,
    blankEligible:()=>exactEligible("blueprint"),grouped:()=>!!groupEditCtxRef.current,activeLayer:()=>({name:activeLayerRef.current,version:activeLayerVersion.current,shell:layersRef.current.find(row=>row.name===activeLayerRef.current)}),
    eligibleViewport:()=>!inRender&&layoutModeRef.current==="split"&&viewportInteractionProfile()!=="sketchup",ownsPreviewSelection:node=>blueprintFocusRef.current&&blueprintMoveOwner.current?.node===node&&blueprintMoveOwner.current.session===documentStore.session,
    session:()=>interactiveSessionRef.current,setSession(next){interactiveSessionRef.current=next;setInteractiveSession(next);if(next)setLastCommand(next.commandName);},
    generation:viewportInteractionGeneration,frame:()=>({plane:cplaneRef.current,anyPane:true,preset:viewportLayoutRef.current==="single"?cameraPresetRef.current:activeModelPaneRef.current}),
    frameCurrent:frame=>frame.plane===cplaneRef.current,units:()=>rhinoOptionsRef.current.units,cursor:()=>hoverPointRef.current,
    catalog,history:()=>blueprintMoveHistory.current,compile:()=>{void compileGraph();},
    selectNode(node,ownsMove){if(ownsMove){clearLegacySelection();clearExactSelectionV2();selectSceneLight(null);}blueprintMoveOwner.current=ownsMove?{node,session:documentStore.session}:undefined;setSelectedNodeId(node);blueprintFocusRef.current=true;},
    nativeSelected(body,lease){blueprintMoveOwner.current=undefined;blueprintFocusRef.current=false;setSelectedNodeId(null); const view=documentStore.getKernelReadProjectionV2(),version=exactPicks.version;
      if(view?.documentId===lease.documentId&&view.revision===lease.revision&&view.caches.some(cache=>cache.bodyId===body))
        if(selectExactLayer(view,[body])?.kind!=="selected")requestAnimationFrame(()=>{if(!blueprintFocusRef.current&&exactPicks.version===version)selectExactLayer(view,[body]);});
    },id:uid,log}); blueprintMoveTravel.current=blueprintMove.control.travel;

  const {exactContour, runExactPrimitiveV2, exactMove, exactLine, exactAngle, lineLayerReady, captureLayerCreation, exactOrganization} =
    useExactPointToolsV2({exactV2, viewV2, exactPicks, armExactSelectionRetention,
      subobjectAllowed:id=>!hiddenMeshIdsRef.current.includes(id)&&!lockedMeshIdsRef.current.includes(id)&&!deletedMeshIdsRef.current.includes(id), documentStore, primitiveGate, exactEligible, log,paintBoxPreview,hoverPoint,readPlaneVersion:()=>cplaneRef.version,
      units: rhinoOptions.units, zh: lang === "zh-CN", readUnits: () => rhinoOptionsRef.current.units,
      readPlane: () => cplaneRef.current, readSession: () => interactiveSessionRef.current,
      readLayer:()=>activeLayerRef.current,readLayerVersion:()=>activeLayerVersion.current,readShellLayer:()=>layersRef.current.find(row=>row.name===activeLayerRef.current),layerExists:name=>layersRef.current.some(l=>l.name.toLowerCase()===name.toLowerCase()),
      setSession(next) {interactiveSessionRef.current=next; setInteractiveSession(next); if(next)setLastCommand(next.exactPencilReset?SUPER_LINE:next.commandName);},
      isPerspective: () => layoutModeRef.current !== "blueprint" && viewportLayoutRef.current === "single" &&
        cameraPresetRef.current === "perspective" && !clippingPlaneRef.current.enabled && !clippingSectionsRef.current.some(s=>s.enabled), isModelView: () => layoutModeRef.current !== "blueprint", isClippingActive: () => clippingPlaneRef.current.enabled || clippingSectionsRef.current.some(s=>s.enabled), readActivePreset: () => viewportLayoutRef.current==="single"?cameraPresetRef.current:activeModelPaneRef.current, isSingleLayout: () => viewportLayoutRef.current === "single",
      isDefaultLayerWritable: () => activeLayerRef.current === "Default" &&
        layersRef.current.some(row => row.name === "Default" && !row.layerHidden && !row.layerLocked),
      isGrouped: () => !!groupEditCtxRef.current, contourBusy: () => !!activePrompt || wallToolBusy.current,
      exactEditSubmitting, focusCanvas: () => viewportPaneRef.current?.querySelector<HTMLCanvasElement>("canvas[data-model-viewport=true]")?.focus({preventScroll:true}),
      armPrimitive(name, submit, valid) {submitExactPick.current=submit; beginInteractiveSession(name,{},[],undefined,undefined,undefined,false,false,valid);},
      markCommit: () => {lastInteractiveCommitAtRef.current=performance.now();},
    });
  exactContourCancel.current = exactContour.cancel; exactBlockFromView.current=exactOrganization.startBlockEdit;
  exactMoveCancel.current = () => {exactMove.cancel(); exactLine.cancel(); exactAngle.cancel();};
  const readLocalComponentWorkspace=useCallback(():LocalComponentWorkspace=>{
    const layer=activeLayerRef.current;
    const eligible=viewportInteractionProfile()==="sketchup" &&
      (!interactiveSessionRef.current || interactiveSessionRef.current.commandName==="ComponentInsert") &&
      !activePrompt && !groupEditCtxRef.current && !exactRegistry.current && !subObjectRef.current &&
      !nativeSubDSelectionRef.current.length && !loft.active && !knifeUI.active && !matchUI.active && !revolveUI.active &&
      !clippingPlaneRef.current.enabled && !clippingSectionsRef.current.some(item=>item.enabled);
    return {session:documentStore.session,revision:documentStore.revision,layer,
      writable:eligible&&layersRef.current.some(item=>item.name===layer&&!item.layerLocked&&!item.layerHidden),
      definitions:blocksRef.current};
  },[activePrompt,documentStore,knifeUI.active,loft.active,matchUI.active,revolveUI.active]);

  const finishLocalComponent=useCallback((mode:InteractiveSessionState,point:Pt)=>{
    const placement=localComponentPlacement.current;
    localComponentPlacement.current=null;
    interactiveSessionRef.current=null;
    setInteractiveSession(null);
    if(!placement || placement.mode!==mode){
      log("info",lang==="zh-CN"?"组件放置已取消。没有写入。":"Component placement canceled. Nothing changed.");
      return;
    }
    const occupied=new Set([...allMeshesNow(),...sceneCurvesRef.current,...blockInstancesRef.current]
      .flatMap(item=>item.id?[item.id]:[]));
    const proposal=placement.lease.place(readLocalComponentWorkspace(),point,occupied,uid);
    if(!proposal.ok){
      log("error",lang==="zh-CN"?"无法放置此组件。请检查当前工程、图层和插入点。没有写入。":proposal.error);
      return;
    }
    const revision=documentStore.revision;
    commit({sceneMeshes:[...sceneMeshesRef.current,...proposal.meshes],
      blockInstances:[...blockInstancesRef.current,proposal.owner],
      selectedMeshIds:proposal.owner.objectIds,selectedCurveIds:[]});
    if(documentStore.revision===revision)return;
    lastCreatedIdsRef.current=[...proposal.owner.objectIds];
    log("result",lang==="zh-CN"?`已放置组件“${placement.lease.label}”，可一次撤销。`:
      `Placed local component “${placement.lease.label}”. One Undo restores the previous model.`);
  },[allMeshesNow,commit,documentStore,lang,log,readLocalComponentWorkspace]);

  const handleInteractivePoint = useCallback(
    (point: Pt, snap?:unknown, curveId?:string,source?:import("./types/blueprint").InteractiveViewportPointSource) => {
      const session = interactiveSessionRef.current;
      if (!session) return; if(session.exactDocumentPoint){session.exactDocumentPoint(point,source);return;} if(session.exactCurveConstruction){session.exactCurveConstruction.point(point,source);return;}
      if (dispatchWorkbenchPointV2(session, {line:exactLine, angle:exactAngle, move:exactMove, contour:exactContour}, point, snap, source)) return;
      if(session.commandName==="ComponentInsert"){finishLocalComponent(session,point);return;}
      if (session.chamferPick || session.filletPick) {
        const line = sceneCurvesRef.current.find(c=>c.id===curveId);
        const pick = session.chamferPick ? pickChamferLine : pickFilletLine;
        applyInteractiveOutcome(pick(session,line,point));
        return;
      }
      applyInteractiveOutcome(
        applyInteractivePoint(session, point, activeLayerRef.current, allMeshesNow(), rhinoOptionsRef.current.units),
      );
    },
    [allMeshesNow, applyInteractiveOutcome, exactContour.pick, exactAngle, exactLine, exactMove, finishLocalComponent],
  );
  const { handleInteractiveHover, handleInteractiveText, handleInteractiveOptionClick } = useInteractiveCommandInput({
    setCursorPos, documentStore, rhinoOptionsRef, setHoverPoint, activeLayerRef, interactiveSessionRef,
    sketchAxisLock, sketchMoveDirection, hoverPointRef, viewportElevatorRef, log, lang, allMeshesNow,
    applyInteractiveOutcome, exactTransformText:exactMove.text,
  });

  const finishInteractive = useCallback(() => {
    const session = interactiveSessionRef.current;
    if (session?.protectedObjectPick){session.protectedObjectPick.finish();return;}
    if (session?.exactDocumentFinish){session.exactDocumentFinish();return;}
    if (session?.exactCurveConstruction?.finish){session.exactCurveConstruction.finish();return;}
    if (!session || exactMove.text("",hoverPointRef.current) || workbenchOwnsPointSessionV2(session)) return;
    applyInteractiveOutcome(finishInteractiveSession(session, activeLayerRef.current));
  }, [applyInteractiveOutcome,exactMove]);

  const toggleOsnapFilter = useCallback((key: keyof OsnapFilters) => {
    setOsnapFilters((prev) => {
      const next = { ...prev, [key]: !(prev[key] ?? DEFAULT_OSNAP_FILTERS[key]) };
      osnapFiltersRef.current = next;
      return next;
    });
  }, []);

  const doExport=useMemo(()=>createExchangeExport({
    read:()=>({
      hasReferences:documentStore.getSnapshot().cadLineReferences.length>0,hasArchivedOwners:!!exactRegistry.current,
      zh:rhinoOptionsRef.current.appearance.language==="zh-CN",
      meshes:sceneMeshesRef.current,curves:sceneCurvesRef.current,previewCurves:resultRef.current?.curves,
      deletedMeshes:deletedMeshIdsRef.current,hiddenMeshes:hiddenMeshIdsRef.current,lockedMeshes:lockedMeshIdsRef.current,
      selectedMeshes:selectedMeshIdsRef.current,selectedCurves:selectedCurveIdsRef.current,
      hiddenCurves:hiddenCurveIdsRef.current,lockedCurves:lockedCurveIdsRef.current,
    }),
    stamp:()=>({session:documentStore.session,revision:documentStore.revision}),
    hasArchivedOwners:()=>!!exactRegistry.current,exactStepIssue,tomo3dmLabel,allMeshesNow,resolveSelected,log,
    exactFallback:()=>{const v=documentStore.getKernelReadProjectionV2();return v?exactLayoutGeometryV2(v,hiddenMeshIdsRef.current,hiddenCurveIdsRef.current):undefined;},
  }),[documentStore,allMeshesNow,resolveSelected,log]);

  // Pass live scene refs, not snapshots captured when a picker opens.
  const exchangeScene = {
    documentStore, commit, log, allMeshesNow, sceneMeshesRef, sceneCurvesRef, layersRef,
    selectedMeshIdsRef, selectedCurveIdsRef, deletedMeshIdsRef, annotationsRef,
    groupsRef, blocksRef, blockInstancesRef, exactRegistry, rhinoOptionsRef,
  };
  const exchangeVisibility = { hiddenMeshIdsRef, lockedMeshIdsRef, hiddenCurveIdsRef, lockedCurveIdsRef };
  const { finishImport, handleImportedGeometry } = useGeometryArrival({
    ...exchangeScene, activeLayerRef, uniqueCurveName, lastCurveRef, lastCreatedIdsRef, tomo3dmLabel,
    cadAnnotationPick, selectedAnnotationIdRef, setSelectedAnnotationId,
    selectedLightIdRef, setSelectedLightId, setLayoutMode, setImportFocus,
  });

  // Only generated import reports belong to the previous document.
  // Keep command history (including typed commands) and draft input intact.
  const clearGhReport = useCallback(() => {
    setLogs(prev => prev.filter(entry =>
      entry.warnings === undefined &&
      !(entry.kind === "error" && entry.text.startsWith("ImportGH warning: ")),
    ));
  }, []);

  const rustProjectLocked=useCallback(()=>exactV2.locked()||rustProjectProtected(
    documentStore.getKernelReadProjection(),defaultKernelCommand.current),[documentStore,exactV2]);
  const refuseRustReplacement=useCallback(()=>{
    if(!rustProjectLocked())return false;
    log("error",rhinoOptionsRef.current.appearance.language==="zh-CN"
      ?"当前 Rust 工程有未保存的模型、历史或待确认操作。请在新窗口打开文件；当前工程保持不变。"
      :"This Rust project has unsaved model history or a pending edit. Open the file in a new window; this project was kept.");
    return true;
  },[log,rustProjectLocked]);
  const readDocumentStamp = useCallback(() => {
    const rust=documentStore.getKernelReadProjection();
    return {session:documentStore.session,revision:documentStore.revision,graph:graphRef.current,
      rustRevision:documentStore.getKernelReadProjectionV2()??(rust?.revision ? rust : undefined),rustLocked:rustProjectLocked()};
  }, [documentStore,rustProjectLocked]);
  // Native Open/New and Grasshopper import compete for the same document.
  const [beginDocumentIntent] = useState(() => createOpenGate(readDocumentStamp));

  const { importGrasshopperFile, triggerImportGh } = useGrasshopperExchange({
    beginDocumentIntent, readDocumentStamp, commit, clearGhReport, projectNameRef,
    setSelectedNodeId, setActivePrompt, setLayoutMode, replaceResult, compileGraph, setFitSignal,
    log, rhinoOptionsRef, setStatus, ghFileInputRef,
  });
  const chooser = {
    drawingSheetFiles, aiCadBatch, cadRead, retainedCadClaim, setCadImportModalState,
    closeCadImport, mixedPackedDxfEnabled, retainedDxfEnabled,
  };
  const { openCadFile } = useCadFileRead({
    ...chooser, automaticSheetReadout, documentStore, graphRef, exactRegistry, isTauri, lang, log,
    captureExactDxfIntent:()=>{const g=beginDocumentIntent.observe(),v=exactPicks.version,plane=cplaneRef.version;
      return ()=>g.unchanged()&&v===exactPicks.version&&plane===cplaneRef.version&&!interactiveSessionRef.current&&!groupEditCtxRef.current;},
  });
  const { handleConfirmCadImport, handleConfirmMixedCadImport } = useCadImportPublication({
    ...exchangeScene, ...chooser, cadImportModalState, mixedDxfProof, packedDxfProofEnabled,
    packedDxfProofSession, finishImport,
  });
  const { handleExportCad } = useDxfExport({
    ...exchangeScene, ...exchangeVisibility, cadAnnotationPick, activeLayerRef,
  });
  const { openSkpFile, handleExportSkp } = useSketchUpExchange({
    ...exchangeScene, ...exchangeVisibility, skpAbortRef, isTauri, exactV2, exactEligible,
    loadSketchUp, finishImport,
  });

  const applyLayerIsolation = useCallback((targets: ReadonlySet<string>) => {
    const zh = rhinoOptionsRef.current.appearance.language === "zh-CN";
    if (isolateRestoreRef.current) {
      log("info", zh ? "请先用 Unisolate 退出对象隔离。" : "Exit object isolation with Unisolate first.");
      return;
    }
    const session=documentStore.session;
    const candidate=layerIsolationRef.current;
    const prev=candidate?.session === session ? candidate : undefined;
    const meshes=allMeshesNow(), curves=sceneCurvesRef.current;
    const current={meshIds:hiddenMeshIdsRef.current,curveIds:hiddenCurveIdsRef.current};
    const existing=prev ? releaseLayerIsolation(current,prev) : current;
    if (!meshes.some(m=>targets.has(m.layer || "Default") && !existing.meshIds.includes(m.id)) &&
        !curves.some(c=>c.id && targets.has(c.layer || "Default") && !existing.curveIds.includes(c.id))) {
      log("info", zh ? "所选图层没有可隔离的可见对象。请先显示所需对象。" : "No visible objects on those layers. Show objects before isolating.");
      return;
    }
    const {hidden,owned}=stageLayerIsolation(current,{
      meshIds:meshes.filter(m=>!targets.has(m.layer || "Default")).map(m=>m.id),
      curveIds:curves.filter(c=>c.id && !targets.has(c.layer || "Default")).map(c=>c.id!),
    },prev);
    const same = (a:readonly string[],b:readonly string[]) => a.length===b.length && a.every((id,i)=>id===b[i]);
    if (prev && same(prev.meshIds,owned.meshIds) && same(prev.curveIds,owned.curveIds) &&
        same(current.meshIds,hidden.meshIds) && same(current.curveIds,hidden.curveIds)) return;
    commit({hiddenMeshIds:hidden.meshIds,hiddenCurveIds:hidden.curveIds,layerIsolation:{session,...owned}});
    log("result",`LayIso: isolated layer(s) ${[...targets].join(", ")}.`);
  },[allMeshesNow,commit,documentStore,log]);

  const handleIsolateLayer = useCallback((layerName:string) => {
    applyLayerIsolation(new Set([layerName]));
  },[applyLayerIsolation]);

  const openReferenceImages = useCallback(() => {
    setLayoutMode(previous => previous === "blueprint" ? "split" : previous);
    setReferencesOpen(true);
  }, []);

  const focusReferenceInView = useCallback((image: ReferenceImage, updateCplane = true) => {
    if (updateCplane) {
      const cplane = cplaneForReference(image);
      cplaneRef.current = cplane;
      setCplane(cplane);
    }
    setViewportLayout("single");
    setCameraPreset(image.plane);
    setFocusReference(previous => ({ seq: (previous?.seq ?? 0) + 1, image }));
  }, []);

  const importReferenceImage = useCallback(async (file: File) => {
    const epoch = referenceEpochRef.current;
    try {
      const { loadReferenceImageFile, sanitizeReferenceImages } = await import("./core/referenceImage");
      const plane = cameraPreset === "front" || cameraPreset === "right" ? cameraPreset : "top";
      const image = { ...(await loadReferenceImageFile(file, plane)), opacity: 0.65 };
      if (epoch !== referenceEpochRef.current) return;
      const next = [...referenceImagesRef.current, image];
      const valid = sanitizeReferenceImages(next);
      if (valid?.length !== next.length) {
        throw new Error(lang === "zh-CN" ? "每个工程最多 32 张、总计 24 MiB。请移除旧图或缩小图片。" : "A project can hold up to 32 images and 24 MiB total. Remove or downsize images.");
      }
      commit({referenceImages:next});
      openReferenceImages();
      setActiveReferenceId(image.id);
      focusReferenceInView(image);
      log("result", lang === "zh-CN" ? `已导入底图：${image.name}` : `Reference added: ${image.name}`);
    } catch (error) {
      if (epoch === referenceEpochRef.current) log("error", error instanceof Error ? error.message : String(error));
    }
  }, [cameraPreset, commit, focusReferenceInView, lang, log, openReferenceImages]);

  const [beginOpen] = useState(() => {
    return () => {
      exactV2.cancelDeferredHistory();unionPreview.tool.cancel();primitiveGate.reset();
      if (interactiveSessionRef.current?.facePlane) cancelInteractiveSession();
      // An incoming file draft cannot outlive navigation or a fresh Open/New.
      drawingSheetFiles.invalidate();
      closeCadImport();
      return beginDocumentIntent();
    };
  });

  const refuseSaveDuringExplicitEdit = useCallback(() => {
    if(exactSaveBlockedByOwnerV2(exactV2,rustProjectLocked(),!!defaultKernelCommand.current?.ready(),!!interactiveSessionRef.current)){
      const zh=rhinoOptionsRef.current.appearance.language==="zh-CN";
      log(interactiveSessionRef.current?"info":"error",interactiveSessionRef.current
        ?(zh?"保存：请先完成或取消当前交互命令后再保存。":"Save: finish or cancel the active command before saving.")
        :(zh?"保存：此构建尚不支持 Rust 模型会话存档；未写入文件。":"Save: Rust session archives are not available in this build. No file was written."));
      return true;
    }
    if (exactEditSubmitting()) {
      log("info", rhinoOptionsRef.current.appearance.language === "zh-CN"
        ? "保存：精确推拉正在完成，请完成后再保存。"
        : "Save: Exact resize is still finishing. Try Save again after it completes.");
      return true;
    }
    const edit = [...pendingExplicitEdits.current].find(job => !job.cancelled && job.session === documentStore.session);
    if (!edit) return false;
    log("info", rhinoOptionsRef.current.appearance.language === "zh-CN"
      ? `保存：${edit.name} 正在完成，请完成后再保存。`
      : `Save: ${edit.name} is still finishing. Try Save again after it completes.`);
    return true;
  }, [documentStore, exactEditSubmitting, exactV2, log, rustProjectLocked]);

  const cancelPendingExplicitEdits = useCallback(() => { lineStartGate.reset();
    for (const edit of pendingExplicitEdits.current)
      if (edit.session === documentStore.session) edit.cancelled = true;
  }, [documentStore,lineStartGate]);

  const readCurrentSaveProject = (snapshot:ReturnType<typeof documentStore.getSnapshot>,projectName:string) =>
    readProjectSnapshot(snapshot,projectName,{
      layers:layersRef,activeLayer:activeLayerRef,blueprint:graphRef,commentGroups:pendingCommentGroupsRef,
      annotations:annotationsRef,layoutSheet:layoutSheetRef,namedViews:namedViewsRef,cplane:cplaneRef,
      lights:sceneLightsRef,displayMode:displayModeRef,referenceImages:referenceImagesRef,
      hiddenMeshIds:hiddenMeshIdsRef,hiddenCurveIds:hiddenCurveIdsRef,lockedMeshIds:lockedMeshIdsRef,lockedCurveIds:lockedCurveIdsRef,
      archPropsMap:archPropsMapRef,groups:groupsRef,blocks:blocksRef,blockInstances:blockInstancesRef,
      sunStudy:sunStudyStateRef,layerStates:savedLayerStatesRef,environment:{current:projectEnvironment().weather?projectEnvironment():undefined},
    },{options:optionsWithModelUnits(rhinoOptionsRef.current,snapshot.modelUnits),
      subdCages:Array.from(subdCagesRef.current,([meshId,cage])=>({meshId,cage})),historyLinks:[...historyLinksRef.current]});

  const assetProjectName=()=>assets.projectName(graphRef.current.name,EMPTY_GRAPH.name,projectNameRef.current);
  const saveTomo3DProject=useMemo(()=>createProjectSave({
    store:documentStore,refuseSaveDuringExplicitEdit,readCurrentSaveProject,rustProjectLocked,log,
    activeV2:()=>!!exactV2.active(),checkpointV2:exactV2.checkpoint,legacyKernel:()=>defaultKernelCommand.current,
    interactive:()=>!!interactiveSessionRef.current,chinese:()=>rhinoOptionsRef.current.appearance.language==="zh-CN",
    ...assetFiles(assets,assetProjectName),
    didDownload(projectName,filename,inventory,delivery) {
        projectNameRef.current = projectName;
        const action=delivery==="savedVerified"?"Saved":delivery==="downloadConfirmed"?"Download confirmed":"Download started for";
        log(
          "result",
          `${action} “${projectName}” (${filename}) — ` + (inventory ??
            `${sceneMeshesRef.current.length} scene meshes, ${sceneCurvesRef.current.length} curves, ${graphRef.current.nodes.length} blueprint nodes.`),
        );
        setStatus(`${action} “${projectName}” (${filename}).`);
    },
  }),[documentStore, exactV2, log, refuseSaveDuringExplicitEdit, rustProjectLocked]);

  /** Restore only the latest validated file or built-in example. */
  // Some durable project metadata does not create an undo entry. A browser
  // download is not proof that the user kept the file either, so guard
  // replacement conservatively rather than claiming to detect dirty state.
  const hasProjectWork = useCallback(() => Boolean(
    assets.instances.length || rustProjectLocked() || graphRef.current !== EMPTY_GRAPH || !isWorkspaceTemplateLayers(layersRef.current) ||
    documentStore.hasHistory || exactRegistry.current || documentStore.getSnapshot().cadLineReferences.length ||
    sceneMeshesRef.current.length || sceneCurvesRef.current.length || groupsRef.current.length ||
    layoutSheetRef.current !== blankLayoutSheet || annotationsRef.current.length || blocksRef.current.length || sceneLightsRef.current.length ||
    referenceImagesRef.current.length || interactiveSessionRef.current || cplaneRef.current !== WORLD_TOP_CPLANE ||
    historyLinksRef.current.size || (pendingCommentGroupsRef.current?.length ?? 0) ||
    // Browser preferences present at boot are not authored work in this tab.
    (namedViewsRef.current!==inheritedNamedViewsRef.current && namedViewsRef.current.length) ||
    savedLayerStatesRef.current.length || clippingSectionsRef.current.length
  ), [blankLayoutSheet, documentStore, exactRegistry, rustProjectLocked, sceneCurvesRef, sceneMeshesRef]);

  const captureExactReplacement=()=>{
    const view=documentStore.getKernelReadProjectionV2(),owner=exactV2.active(),projectName=projectNameRef.current;
    const snapshot=()=>JSON.stringify(readCurrentSaveProject(documentStore.getSnapshot(),projectName));
    const prior=view?snapshot():undefined,assetRevision=assets.editNumber;
    const ready=()=>documentStore.getKernelReadProjectionV2()===view && assets.editNumber===assetRevision &&
      !exactEditSubmitting() && ![...pendingExplicitEdits.current].some(e=>!e.cancelled&&e.session===documentStore.session) &&
      (!view||!!owner&&owner===exactV2.active()&&owner.controller.canSave()&&snapshot()===prior);
    return {view,ready};
  };
  const applyTomo3DProject=useMemo(()=>createProjectReplace({
    store:documentStore,legacyKernel:()=>defaultKernelCommand.current,interactive:()=>!!interactiveSessionRef.current,
    currentProjectName:()=>projectNameRef.current,readCurrentSaveProject,rustProjectLocked,refuseRustReplacement,hasProjectWork,
    blankLayoutSheet,confirm:message=>window.confirm(message),lang,log,setStatus,
    captureExactPrior:captureExactReplacement,
    approveFileReplacement:(current,ticket)=>approvePortableProjectReplacement({
      lang,current,intent:ticket.current,save:deliver=>saveTomo3DProject(undefined,deliver),
      blob:text=>assets.resources(text)??new Blob([text],{type:"application/json"}),log,
    }),
    publish:(patch,cold,confirmedNew)=>commit(patch,"replace","full",cold,confirmedNew),adoptV2:exactV2.adopt,
    setPendingCold:opened=>{pendingColdKernel.current=opened;},
    resetBeforeLegacyPublish(p) {
      assets.restore();
      // An open menu belongs to the old viewport selection, even if the user
      // opened it while the incoming project was still being read.
      setViewportMenu(null);
      endColdStart();
      exactPreviewCancel();
      interactiveSessionRef.current = null;
      setInteractiveSession(null);
      previousSelectionRef.current = {meshes:[],curves:[]};
      isolateRestoreRef.current = null;
      lastExecutedRef.current = null;
      lastNonEnterCommandRef.current = null;
      clipboardBlockLinksRef.current = [];
      softCreaseAbort.current?.abort();
      closeCadImport();
      referenceEpochRef.current += 1;
      replaceReferenceImages(p.referenceImages ?? []);
      subdCagesRef.current = new Map((p.subdCages ?? []).map(({ meshId, cage }) => [meshId, cage]));
      syncNativeSubDSelection([]);
      stopSubDPostSelect();
      setActiveReferenceId(p.referenceImages?.[0]?.id ?? null);
      setFocusReference(undefined);
      setReferencesOpen(false);
    },
    async afterPublish(p,{ticket,creating,example,sourceName,focusImage,standaloneBlueprint}) {
      const clip: ClippingPlaneConfig = { enabled: false, axis: "z", position: 18, flip: false };
      clippingPlaneRef.current = clip;
      setClippingPlane(clip);
      clippingSectionsRef.current = [];
      setClippingSections([]);
      selectedClippingSectionIdRef.current = null;
      setSelectedClippingSectionId(null);
      setClippingViewSession(documentStore.session);
      const visibilityOnOpen=sourceName && !creating ? openVisibilityHint(openVisibilityCounts(
        sceneMeshesRef.current,sceneCurvesRef.current,hiddenMeshIdsRef.current,hiddenCurveIdsRef.current),
        p.layerStates?.length ?? 0,lang==="zh-CN") : null;
      const cleanOverlays = { curvatureGraph: false, dir: false, dirFlip: false, nakedEdges: false };
      analysisOverlaysRef.current = cleanOverlays;
      setAnalysisOverlays(cleanOverlays);
      if (focusImage) focusReferenceInView(focusImage, false);
      const nextNamedViews = p.namedViews ?? [];
      setNamedViews(nextNamedViews);
      namedViewsRef.current = nextNamedViews;
      if (!example && p.namedViews) {
        try {
          window.localStorage.setItem(NAMED_VIEWS_STORAGE_KEY, JSON.stringify(p.namedViews));
        } catch {
          /* bookmarks stay in memory */
        }
      }
      selectSceneLight(null);
      if (p.displayMode) {
        setDisplayMode(p.displayMode);
        displayModeRef.current = p.displayMode;
      }
      // The loaded model unit was published by the Store. Restore other
      // options as before without changing the device's stored unit setting.
      setRhinoOptions(prev => ({
        ...prev,...p.options,units:prev.units,
        render:{
          ...DEFAULT_RHINO_OPTIONS.render,...(p.options?.render ?? prev.render),
          sketchUpEnvironmentPreset:p.options?.render?.sketchUpEnvironmentPreset,
          sketchUpEnvironmentBackground:p.options?.render?.sketchUpEnvironmentBackground,
          sketchUpEnvironmentLightStyle:p.options?.render?.sketchUpEnvironmentLightStyle,
          sketchUpSunForShading:p.options?.render?.sketchUpSunForShading,
          sketchUpTimeOffsetMinutes:p.options?.render?.sketchUpTimeOffsetMinutes,
        },
      }));
      stopSketchUpMaterialPick();
      stopSketchUpObjectPaint();
      setSketchUpPickedMaterial(null);
      const canonicalSun = createSunStudyState(p.sunStudy ?? DEFAULT_SUN_STUDY_STATE);
      setSunStudyState(canonicalSun);
      sunStudyStateRef.current = canonicalSun;
      restoreEnvironment(p.environment??{sky:projectEnvironment().sky,visible:projectEnvironment().visible});
      const nextLayerStates = p.layerStates ?? [];
      savedLayerStatesRef.current = nextLayerStates;
      setSavedLayerStates(nextLayerStates);
      groupEditCtxRef.current = null;
      setGroupEditCtx(null);
      clearGhReport();
      projectNameRef.current = p.name;
      subObjectRef.current = null;
      setSubObjectSelection(null);
      lastCurveRef.current = null;
      lastCreatedIdsRef.current = [];
      setSelectedNodeId(null);
      setActivePrompt(null);
      if (creating) {
        // New starts a fresh editing session, not a sequence of Delete commands.
        // Reset viewport-only project state that the file reader does not store.
        setPointsOn(false);
        turntableRef.current = false;
        setTurntable(false);
        setMmbOpen(false);
        setLayoutOpen(false);
        uvMappingsRef.current = {};
        setUvMappings({});
        setLastCommand(null);
        setViewportLayout("single");
        setCameraPreset("perspective");
        const scale = 95 / Math.hypot(1, 1, 0.62);
        setRestoreCameraSignal({
          seq: ++namedViewSeqRef.current,
          position: [scale, -scale, 10 + 0.62 * scale],
          target: [0, 0, 10],
        });
      }
      const view = example && nextNamedViews[0]; let ready = Boolean(view);
      if (view) {
        setLayoutMode("viewport");
        setViewportLayout("single");
        setCameraPreset("perspective");
        setAids(prev => ({ ...prev, showGrid: false }));
        setRestoreCameraSignal({ seq: ++namedViewSeqRef.current, position: view.position, target: view.target });
        setRightDockOpen(true);
        setDockTab("layers");
      } else {
        const compileRes = await graphRef.buildAfterOpen(standaloneBlueprint);
        if (!ticket.current() || compileRes.state === "superseded") return {ready:false,superseded:true,visibilityOnOpen};
        if (compileRes.state === "deferred") { setLayoutMode(layout => layout === "viewport" ? "split" : layout); return {ready:true,visibilityOnOpen,previewDeferred:true}; }
        ready = compileRes.state === "ready";
        if (ready) setFitSignal((s) => s + 1);
      }
      return {ready,visibilityOnOpen};
    },
  }),[blankLayoutSheet, clearGhReport, closeCadImport, commit, exactV2, focusReferenceInView, graphRef, hasProjectWork, lang, log, refuseRustReplacement, replaceReferenceImages, rustProjectLocked, saveTomo3DProject, setRhinoOptions]);

  const {restore:restoreAutosave,status:autosaveStatus}=useLocalProjectAutosave({assets,
    pencilStarted:!!interactiveSession?.exactPencilReset && interactiveSession.pickedPoints.length===1,
    enabled:true,desktop:isTauri,chinese:lang==="zh-CN",store:documentStore,exactV2,rustProjectLocked,hasProjectWork,beginOpen,applyTomo3DProject,log,
    readName:assetProjectName,readProject:snapshot=>readCurrentSaveProject(snapshot,assetProjectName()),
    busy:()=>!!interactiveSessionRef.current||exactEditSubmitting()||[...pendingExplicitEdits.current].some(e=>!e.cancelled&&e.session===documentStore.session),
    draftStamp:()=>[graphRef.current,blueprintCommentGroups,savedLayerStatesRef.current,referenceImagesRef.current,namedViewsRef.current,
      rhinoOptionsRef.current,sunStudyStateRef.current,displayModeRef.current,JSON.stringify(projectEnvironment())],
  });

  // Keep open work intact. A web example opens in a new tab when needed.
  const loadingExample = useRef(false);
  const openIceHall = useCallback(async (allowNewTab = true) => {
    if (loadingExample.current) return;
    const occupied = () => rustProjectLocked() || graphRef.current !== EMPTY_GRAPH || !isWorkspaceTemplateLayers(layersRef.current) ||
      sceneMeshesRef.current.length || sceneCurvesRef.current.length || documentStore.hasHistory || annotationsRef.current.length || sceneLightsRef.current.length ||
      blocksRef.current.length || referenceImagesRef.current.length || interactiveSessionRef.current;
    if (occupied()) {
      if (!isTauri && allowNewTab) {
        const url = new URL(window.location.href);
        url.hash = "songhua";
        window.open(url.href, "_blank", "noopener");
      } else {
        log("info", lang === "zh-CN" ? "已保留当前工程，请在空白窗口打开案例。" : "Open the example in a blank window. Your project has been kept.");
      }
      return;
    }
    const ticket = beginOpen();
    loadingExample.current = true;
    try {
      const { createIceHall } = await import("./examples/songhuaIceHall");
      if (!ticket.current()) return;
      // Recheck after loading so edits made while the chunk was in flight are preserved.
      if (occupied()) {
        log("info", lang === "zh-CN" ? "已保留当前工程，请在空白窗口打开案例。" : "Open the example in a blank window. Your project has been kept.");
        return;
      }
      if (!(await applyTomo3DProject(ticket,{kind:"legacy",project:createIceHall()})) || !ticket.current()) return;
      log("info", lang === "zh-CN"
        ? "雪汀冰场 · Full 全馆，Frame 结构，Coord + 命名视图 06 查风管碰撞。视图 04 改导向板。"
        : "Ice Hall · Full for envelope, Frame for structure. Coord + named view 06 for duct clash, view 04 for signs.");
    } catch (error) {
      if (ticket.current()) log("error", error instanceof Error ? error.message : (lang === "zh-CN" ? "无法打开工程案例。" : "Could not open the example."));
    } finally {
      loadingExample.current = false;
    }
  }, [beginOpen, applyTomo3DProject, isTauri, lang, log, rustProjectLocked]);

  const initialExample = useRef(window.location.hash);
  useEffect(() => {
    const hash = initialExample.current;
    initialExample.current = "";
    if (hash === "#songhua") void openIceHall(false);
  }, [openIceHall]);

  const triggerOpenProject = useCallback(() => {
    unionPreview.tool.cancel();
    if(rustProjectLocked()&&!defaultKernelCommand.current?.ready()&&refuseRustReplacement())return;
    projectFileInputRef.current?.click();
    log("info", "Open: choose a .tomo3d.json or .blueprint.json project file.");
  }, [log,refuseRustReplacement,rustProjectLocked,unionPreview.tool]);
  const bim=useBim(exactV2,readV2,exactPicks,{plane:clippingPlane,setPlane:setClippingPlane,camera:cameraPreset,setCamera:setCameraPreset,binding:exactGroupEdit||interactiveSession?undefined:viewV2,marquee:onExactMarquee});
  const {onImportFile,onImportDroppedFiles,onOpenProjectFile}=useMemo(()=>createProjectIngress({
    restoreAssets:p=>assets.restore(p),
    beginOpen,beginDocumentIntent,applyTomo3DProject,importGrasshopperFile,importReferenceImage,openCadFile,openSkpFile,
    handleImportedGeometry,tomo3dmLabel,log,setStatus,
    importStep:(file,current)=>importIndustrialFileB3(exactV2,"step",file,exactEligible,current??(()=>true),log,undefined,undefined,()=>{setLayoutMode(m=>m==="blueprint"?"split":m);setFitSignal(s=>s+1);}),
    importIfc:(file,current)=>importIndustrialFileB3(exactV2,"ifc",file,exactEligible,current??(()=>true),log,(owner,bytes,lint)=>{bim.imported(owner,bytes,lint);setDockTab("properties");setRightDockOpen(true);},bim.prepareIfc,()=>{setLayoutMode(m=>m==="blueprint"?"split":m);setFitSignal(s=>s+1);}),
    importNativeRhino:(file,current)=>(exactV2.current()?.revision??0)>0?importIndustrialFileB3(exactV2,"3dm",file,exactEligible,current,log,undefined,undefined,()=>{setLayoutMode(m=>m==="blueprint"?"split":m);setFitSignal(s=>s+1);}):importExactNative3dmV2(exactV2,file,exactEligible,current,log,()=>{setLayoutMode(m=>m==="blueprint"?"split":m);setFitSignal(s=>s+1);}),
    captureNativeRhino:()=>{const {session,revision}=documentStore; return ()=>documentStore.session===session&&
        documentStore.revision===revision&&!interactiveSessionRef.current&&!groupEditCtxRef.current;},
  }),[bim.imported,beginDocumentIntent, beginOpen, applyTomo3DProject, documentStore, exactEligible, exactV2, handleImportedGeometry, importGrasshopperFile, importReferenceImage, log, openCadFile, openSkpFile]);
  const planLayerMove = useCallback((target:string, blocked = false, create = false) =>
    stageCurrentLayerMove({
      newLayer:create ? {name:target,color:LAYER_PALETTE[layersRef.current.length % LAYER_PALETTE.length]} : undefined,
      target, layers:layersRef.current, meshes:sceneMeshesRef.current, curves:sceneCurvesRef.current,
      meshIds:selectedMeshIdsRef.current, curveIds:selectedCurveIdsRef.current,
      blockedMeshes:new Set([...hiddenMeshIdsRef.current,...lockedMeshIdsRef.current,...deletedMeshIdsRef.current,
        ...documentStore.getSnapshot().sketchRectangleOwners.map(owner=>owner.meshId),
        ...selectedMeshIdsRef.current.filter(id=>blockObjectMapRef.current.has(id) || subdCagesRef.current.has(id))]),
      blockedCurves:new Set([...hiddenCurveIdsRef.current,...lockedCurveIdsRef.current,
        ...selectedCurveIdsRef.current.filter(id=>blockObjectMapRef.current.has(id))]),
      mixed:!!(blocked || exactRegistry.current || groupEditCtxRef.current ||
        interactiveSessionRef.current || subObjectRef.current || nativeSubDSelectionRef.current.length ||
        selectedLightIdRef.current || selectedAnnotationIdRef.current || selectedClippingSectionIdRef.current),
    }), [documentStore]);

  const angleCommand = (input: AngleInput) => routeAngle({
    rhinoOptionsRef, log, beginInteractiveSession,
  }, input);
  const measurementCommand = (input: MeasurementInput) => routeMeasurement({
    physicalEdgeRef, nativeSubDSelectionRef, groupEditCtxRef, rhinoOptionsRef, selectedMeshIdsRef,
    selectedCurveIdsRef, subObjectRef, selectedClippingSectionIdRef, selectedLightIdRef,
    selectedAnnotationIdRef, log, refuseRectangleLegacyEdit, resolveSelectedCurves,
  }, input);
  const canonicalDeleteCommand = (input: CanonicalDeleteInput) => routeCanonicalDelete({
    selectedNodeId, physicalEdgeRef, chainRef, subDPostSelectRef, documentStore, exactRegistry,
    sceneCurvesRef, selectedMeshIdsRef, pendingExplicitEdits, blueprintFocusRef, log, commit,
    exactEditSubmitting, exactPreviewCancel,
  }, input);
  const extrudeSurfaceCommand = (input: ExtrudeSurfaceInput) => routeExtrudeSurface({
    nativeSubDSelectionRef, subDPostSelectRef, documentStore, rhinoOptionsRef, exactRegistry,
    setActivePrompt, setHoverPoint, selectedMeshIdsRef, selectedCurveIdsRef, layersRef, activeLayerRef,
    interactiveSessionRef, hoverPointRef, subObjectRef, coldIntent, pendingExplicitEdits,
    lastNonEnterCommandRef, selectedClippingSectionIdRef, selectedLightIdRef, selectedAnnotationIdRef,
    log, finishCreatedMesh, readFaceDocument,
  }, input);
  const guardedSubdCommand = (input: GuardedSubdInput) => routeGuardedSubd({
    setSubDPostSelectKind, chainRef, subDPostSelectRef, syncNativeSubDSelection, rhinoOptionsRef,
    sceneMeshesRef, selectedMeshIdsRef, subdCagesRef, log, commit, lang, liveChainCage,
  }, input);
  const cutMeshesCommand = (input: CutMeshesInput) => routeCutMeshes({
    rhinoOptionsRef, selectedMeshIdsRef, coldIntent, lastNonEnterCommandRef, lastCreatedIdsRef, log,
    commit,
  }, input);
  const selectComponentsCommand = (input: SelectComponentsInput) => routeSelectComponents({
    setSubDPostSelectKind, nativeSubDSelectionRef, chainRef, subDPostSelectRef,
    syncNativeSubDSelection, interactiveSession, selectedMeshIdsRef, selectedCurveIdsRef, subObjectRef,
    subdCagesRef, log, liveChainCage, beginEdgeFilter,
  }, input);
  const nativeSubdEditsCommand = (input: NativeSubdEditsInput) => routeNativeSubdEdits({
    resultRef, subDSelectionMode, setSubDSelectionMode, setSubDPostSelectKind, nativeSubDSelectionRef,
    setSoftCreasePreview, softCreaseAbort, subDPostSelectRef, syncNativeSubDSelection,
    stopSubDPostSelect, groupEditCtxRef, rhinoOptionsRef, sceneMeshesRef, hiddenMeshIdsRef,
    deletedMeshIdsRef, lockedMeshIdsRef, selectedMeshIdsRef, selectedCurveIdsRef, archPropsMapRef,
    subObjectRef, lastCreatedIdsRef, subdCagesRef, groupsRef, blockInstancesRef, historyLinksRef,
    lastInteractiveCommitAtRef, log, pushHistory, commit, allMeshesNow, resolveSelected,
    uniqueMeshName, liveChainCage, beginInteractiveSession,
  }, input);
  const interactiveEntryCommand = (input: InteractiveEntryInput) => routeInteractiveEntry({
    groupEditCtxRef, rhinoOptionsRef, exactRegistry, layersRef, activeLayerRef, interactiveSessionRef,
    subObjectRef, clippingPlaneRef, cplaneRef, log, resolveSelected, resolveSelectedCurves, pickedFace,
    readFaceDocument, beginInteractiveSession,
  }, input);
  const primitivesCommand = (input: PrimitivesInput) => routePrimitives({
    log, lang, finishCreatedMesh, finishCreatedCurve, beginInteractiveSession,
  }, input);
  const curveSolidsCommand = (input: CurveSolidsInput) => routeCurveSolids({
    syncNativeSubDSelection, stopSubDPostSelect, groupEditCtxRef, rhinoOptionsRef, sceneCurvesRef,
    sceneMeshesRef, hiddenCurveIdsRef, selectedMeshIdsRef, selectedCurveIdsRef, lockedCurveIdsRef,
    activeLayerRef, cplaneRef, groupsRef, blockInstancesRef, repeatingRef, log, commit, lang,
    beginRevolve, resolveSelectedCurves, resolveSelectedCurve, uniqueCurveName, finishCreatedMesh,
    cancelInteractiveSession,
  }, input);
  const transformsCommand = (input: TransformsInput) => routeTransforms({
    rhinoOptionsRef, hiddenMeshIdsRef, sceneCurvesRef, lockedMeshIdsRef, selectedMeshIdsRef,
    selectedCurveIdsRef, activeLayerRef, aidsRef, archPropsMapRef, lastCreatedIdsRef, subdCagesRef,
    blockInstancesRef, groupsRef, groupEditCtxRef, historyLinksRef, log, commit, refuseRectangleLegacyEdit, allMeshesNow,
    resolveSelected, resolveSelectedCurves, curveTransform, curveOptsFromCommand, bakeTransformed,
    commitLinearArray, prepareMove, applyInteractiveOutcome,
  }, input);
  const documentEditsCommand = (input: DocumentEditsInput) => routeDocumentEdits({
    setSceneLights, setSelectedLightId, groupEditCtxRef, rhinoOptionsRef, sceneCurvesRef,
    hiddenMeshIdsRef, hiddenCurveIdsRef, sceneMeshesRef, deletedMeshIdsRef, setAnnotations,
    setSelectedAnnotationId, lockedMeshIdsRef, selectedMeshIdsRef, selectedCurveIdsRef,
    lockedCurveIdsRef, layersRef, annotationsRef, sceneLightsRef, selectedLightIdRef,
    selectedAnnotationIdRef, groupsRef, blocksRef, blockInstancesRef, historyLinksRef, log, pushHistory, commit,
    refuseRectangleLegacyEdit, doUndo, doRedo, resolveSelectedCurves,
    clipboardCut: stageCutClipboard,
    canCutSceneObjects:ids=>![...ids].some(id=>{
      const props=archPropsMapRef.current[id], mesh=sceneMeshesRef.current.find(m=>m.id===id);
      return subdCagesRef.current.has(id) || blockObjectMapRef.current.has(id) ||
        (!!props && (!mesh || JSON.stringify(props)!==JSON.stringify(defaultArchProps(mesh))));
    }),
  }, input);
  const fileExchangeCommand = (input: FileExchangeInput) => routeFileExchange({
    fileInputRef, log, doExport,
  }, input);
  const selectionCommand = (input: SelectionInput) => routeSelection({
    nativeSubDSelectionRef, chainRef, subDPostSelectRef, sceneCurvesRef, hiddenMeshIdsRef,
    hiddenCurveIdsRef, setAnnotations, setSelectedAnnotationId, lockedMeshIdsRef, selectedMeshIdsRef,
    selectedCurveIdsRef, lockedCurveIdsRef, layersRef, annotationsRef, subObjectRef, lastCreatedIdsRef,
    selectedAnnotationIdRef, cadAnnotationPick, previousSelectionRef, log, commit, allMeshesNow,
  }, input);
  const selectionFiltersCommand = (input: SelectionFiltersInput) => routeSelectionFilters({
    setPhysicalEdgeSelection, physicalEdgeRef, nativeSubDSelectionRef, cadFileInputRef,
    skpFileInputRef, groupEditCtxRef, documentStore, rhinoOptionsRef, sceneCurvesRef, hiddenMeshIdsRef,
    hiddenCurveIdsRef, exactRegistry, deletedMeshIdsRef, setSelectedMeshIds, setSelectedCurveIds,
    lockedMeshIdsRef, selectedMeshIdsRef, selectedCurveIdsRef, lockedCurveIdsRef, layersRef,
    activeLayerRef, interactiveSessionRef, subObjectRef, previousSelectionRef, layerIsolationRef, log,
    commit, allMeshesNow, exactEditSubmitting, exactPreviewCancel, selectComponents, handleExportCad,
    handleExportSkp, applyLayerIsolation,
  }, input);
  const metadataCommand = (input: MetadataInput) => routeMetadata({
    setGroups, documentStore, rhinoOptionsRef, hiddenMeshIdsRef, hiddenCurveIdsRef, sceneCurvesRef,
    lockedMeshIdsRef, selectedMeshIdsRef, selectedCurveIdsRef, lockedCurveIdsRef, layersRef, groupsRef,
    layerIsolationRef, isolateRestoreRef, log, pushHistory, commit, refuseRectangleLegacyEdit, lang,
    allMeshesNow,
  }, input);
  const blockInstancesCommand = (input: BlockInstancesInput) => routeBlockInstances({
    enterBlockEdit: (id) => enterInspector(undefined, id), groupEditCtxRef, sceneMeshesRef, sceneCurvesRef, selectedMeshIdsRef,
    selectedCurveIdsRef, hiddenMeshIdsRef, hiddenCurveIdsRef, lockedMeshIdsRef, lockedCurveIdsRef, layersRef, activeLayerRef, blocksRef, groupsRef, blockInstancesRef, blockObjectMapRef, log,
    pushHistory, commit, refuseRectangleLegacyEdit, allMeshesNow, resolveSelected,
    resolveSelectedCurves, curveTransform, uniqueMeshName,
  }, input);
  const constructionPlanesCommand = (input: ConstructionPlanesInput) => routeConstructionPlanes({
    setCplane, setNamedCplanes, documentStore, rhinoOptionsRef, exactRegistry, aidsRef,
    pendingExplicitEdits, cplaneRef, cplaneStackRef, namedCplanesRef, historyLinksRef, log,
    pushHistory, allMeshesNow, resolveSelected, exactEditSubmitting, exactPreviewCancel, toggleAid,
  }, input);
  const analysisCommand = (input: AnalysisInput) => routeAnalysis({
    setAnalysisOverlays, analysisOverlaysRef, rhinoOptionsRef, sceneCurvesRef, hiddenMeshIdsRef,
    deletedMeshIdsRef, hiddenCurveIdsRef, exactRegistry, lockedMeshIdsRef, selectedMeshIdsRef,
    selectedCurveIdsRef, lockedCurveIdsRef, activeLayerRef, subdCagesRef, log, allMeshesNow,
  }, input);
  const meshRepairCommand = (input: MeshRepairInput) => routeMeshRepair({
    resultRef, sceneMeshesRef, hiddenMeshIdsRef, selectedMeshIdsRef, log, commit, allMeshesNow,
    resolveSelected,
  }, input);
  const viewToolsCommand = (input: ViewToolsInput) => routeViewTools({
    setCameraPreset, setViewportLayout, setFitSignal, setFitSelectedSignal, setOptionsOpen,
    setOptionsSection, setCaptureSignal, viewportCameraAction: (a) => cameraActionRef.current?.(a) ?? false,
    rhinoOptionsRef, exactRegistry, setActivePrompt,
    pendingPushPull, setLastCommand, setNamedViewsOpen, namedViewsOpenRef, namedViewsRef,
    setShortcutsOpen, setRightDockOpen, setDockTab, interactiveSessionRef, subObjectRef,
    lastExecutedRef, coldIntent, log, pickedFace, handleSubObjectPushPull, handleSubObjectInset,
  }, input);
  const displayAidsCommand = (input: DisplayAidsInput) => routeDisplayAids({
    setDisplayMode, clearCurvatureGraph: () => setAnalysisOverlays(o => o.curvatureGraph ? { ...o, curvatureGraph: false } : o), aids, setRhinoOptions, log, toggleAid,
  }, input);
  const blueprintCommand = (input: BlueprintInput) => routeBlueprint({
    setLayoutMode, graphRef, compileGraph, log,
  }, input);

  /* ---------------- command execution ---------------- */
  const runGapBudgetR6Pack = createGapBudgetR6Pack(({ parsed, commandLayout, selectCommandMeshes, selectCommandCurves, validR610 }) => ({
    actionsRef, activeLayerRef, aidsRef, allMeshesNow, analysisOverlaysRef, annotationsRef,
    applyInteractiveOutcome, archPropsMapRef, arraySources, bakeTransformed, beginInteractiveSession,
    cameraPresetRef, clipboardBlockLinksRef, clipboardRef, clippingPlaneRef, commandLayout, commit,
    commitLinearArray, cplaneRef, deletedMeshIdsRef, displayModeRef, doRedo, doUndo, documentStore,
    executeParsed, finishCreatedCurve, finishCreatedMesh, hiddenCurveIdsRef, hiddenMeshIdsRef,
    historyLinksRef, hoverPointRef, lastCreatedIdsRef, lastCurveRef, lastExecutedRef,
    lastNonEnterCommandRef, layersRef, layoutSheetRef, lockedCurveIdsRef, lockedMeshIdsRef, log,
    mappingWidgetVisibleRef, parsed, planLayerMove, pushHistory, resolveSelected,
    resolveSelectedCurve, resolveSelectedCurves, rhinoOptionsRef, sceneCurvesRef, sceneLightsRef,
    sceneMeshesRef, selectCommandCurves, selectCommandMeshes, selectedCurveIdsRef,
    selectedLightIdRef, selectedMeshIdsRef, setAids, setAnalysisOverlays, setAnnotations,
    setCameraPreset, setCaptureSignal, setClippingPlane, setCplane, setDisplayMode,
    setFitSelectedSignal, setFitSignal, setLastCommand, setMappingWidgetVisible, setOptionsOpen,
    setOptionsSection, setOsnapFilters, setPointsOn, setRhinoOptions, setSceneLights:commitLightRows,
    setSelectedLightId:selectSceneLight, setStatus, setTurntable, setUvMappings, setViewportLayout,
    startInteractiveSession, turntableRef, uniqueCurveName, uniqueMeshName,
    updateInteractiveSelection, uvMappingsRef, validR610, viewportLayoutRef,
  }));
  const runGapR9Pack = createGapR9Pack(({ commandLayout, selectCommandMeshes, selectCommandCurves, capturePackValidity, num, centerVec, createSubDBoxCage, createSubDConeCage, createSubDCylinderCage, createSubDPlaneCage, createSubDSphereCage, createSubDTorusCage, commitSubDEntries, createSubDObject }) => ({
    actionsRef, activeLayerRef, allMeshesNow, annotationsRef, archPropsMapRef, bakeTransformed,
    cameraPresetRef, capturePackValidity, centerVec, clipboardBlockLinksRef, clipboardRef,
    clippingPlaneRef, commandLayout, commit, commitSubDEntries, createSubDBoxCage,
    createSubDConeCage, createSubDCylinderCage, createSubDObject, createSubDPlaneCage,
    createSubDSphereCage, createSubDTorusCage, deletedMeshIdsRef, doRedo, doUndo,
    finishCreatedCurve, finishCreatedMesh, hiddenCurveIdsRef, hiddenMeshIdsRef, hoverPointRef,
    lastCreatedIdsRef, lastCurveRef, layersRef, layoutSheetRef, lockedCurveIdsRef, lockedMeshIdsRef,
    log, num, pushHistory, resolveSelected, resolveSelectedCurve, resolveSelectedCurves, resultRef,
    sceneCurvesRef, sceneMeshesRef, selectCommandCurves, selectCommandMeshes, selectedCurveIdsRef,
    selectedMeshIdsRef, setAnnotations, setCameraPreset, setCaptureSignal, setClippingPlane,
    setFitSelectedSignal, setFitSignal, setOptionsOpen, setOptionsSection, setPointsOn, setStatus,
    subdCagesRef, uniqueCurveName, uniqueMeshName,
  }));
  const runSubdR7Pack = createSubdR7Pack(({ spec, applyToSubD, commitSubDEntries, createSubDObject, resolveSubDEntries, selectedSubDEntries }) => ({
    activeLayerRef,
    archPropsMapRef,
    blockInstancesRef,
    deletedMeshIdsRef,
    groupEditCtxRef,
    hiddenMeshIdsRef,
    lastCreatedIdsRef,
    lockedMeshIdsRef,
    nativeSubDSelectionRef,
    resultRef,
    rhinoOptionsRef,
    sceneCurvesRef,
    sceneMeshesRef,
    selectedCurveIdsRef,
    selectedMeshIdsRef,
    subdCagesRef,
    spec,
    lang,
    commit,
    log,
    pushHistory,
    allMeshesNow,
    resolveSelected,
    resolveSelectedCurve,
    resolveSelectedCurves,
    uniqueMeshName,
    finishCreatedMesh,
    bakeTransformed,
    applyToSubD,
    commitSubDEntries,
    createSubDObject,
    liveChainCage,
    resolveSubDEntries,
    selectedSubDEntries,
    syncNativeSubDSelection,
    applyInteractiveOutcome,
    beginInteractiveSession,
    cancelInteractiveSession,
    setActivePrompt,
    setLastCommand,
    stopSubDPostSelect,
    beginLoft,
    beginKnife,
    beginMatch,
  }));
  const runWaveR8Pack = createWaveR8Pack(({ num, vec, setCPlaneLive }, engine) => ({
    ...engine, activeLayerRef, allMeshesNow, archPropsMapRef, boundsOfPoints, clippingPlaneRef,
    clippingSectionsRef, commit, finishCreatedMesh, hiddenCurveIdsRef,
    log, NAMED_VIEWS_STORAGE_KEY, namedCplanesRef, namedViewSeqRef, namedViewsRef, num,
    refuseRectangleLegacyEdit, replaceResult, resolveSelected, resultRef,
    saveNamedCPlanes, sceneCurvesRef, sceneMeshesRef, selectedClippingSectionIdRef,
    selectedCurveIdsRef, selectedMeshIdsRef, setClippingPlane, setClippingSections, setCPlaneLive,
    setNamedCplanes, setNamedViews, setPointsOn, setRestoreCameraSignal,
    setSelectedClippingSectionId, setSelectedCurveIds, setSelectedMeshIds, setTurntable,
    subdCagesRef, subObjectRef, turntableRef, vec,
  }), loadRhino8Module);
  const runLightsPack = createLightsPack(({ num, vec, slideSubDR7, softTransformR7, fillMeshHoles, applyToSubD, resolveSubDEntries }) => ({
    activeLayerRef, allMeshesNow, applyToSubD, commit, documentStore, fillMeshHoles,
    finishCreatedCurve, finishCreatedMesh, hiddenMeshIdsRef, lastCurveRef, lightNameSeqRef, log,
    mappingWidgetVisibleRef, namedViewSeqRef, namedViewsRef, num, pushHistory, resolveSelected,
    resolveSelectedCurve, resolveSelectedCurves, resolveSubDEntries, resultRef, rhinoOptionsRef,
    sceneCurvesRef, sceneLightsRef, sceneMeshesRef, selectedLightIdRef, selectedMeshIdsRef,
    setCaptureSignal, setMappingWidgetVisible, setRestoreCameraSignal, setSceneLights,
    setSelectedLightId, setTomoAIOpen, setTomoAISignal, setUvMappings, slideSubDR7, softTransformR7,
    tomoAISignalSeqRef, uniqueCurveName, uniqueMeshName, uvMappingsRef, vec,
  }));
  const runDraftingPack = createDraftingPack(({ parsed, commandLayout, num, vec, centerVec, computeContourCurves, computeMake2D, computeSectionCurves, computeSilhouetteCurves }) => ({
    annotationsRef,
    setAnnotations,
    selectedAnnotationIdRef,
    setSelectedAnnotationId,
    rememberAnnotationPick,
    commit,
    log,
    activeLayerRef,
    sceneCurvesRef,
    layersRef,
    allMeshesNow,
    resolveSelected,
    resolveSelectedCurve,
    resolveSelectedCurves,
    boundsOfPoints,
    hiddenMeshIdsRef,
    hiddenCurveIdsRef,
    cursorPos,
    vec,
    num,
    centerVec,
    rawArgs: parsed.rawArgs,
    fmt2,
    hatchSpacingRef,readDimensionStyle:()=>layoutSheetRef.current.dimensionStyle,showDimensionSettings:()=>setDimensionSettingsOpen(true),
    commandLayout,
    draftingVisibleGeometry,
    computeMake2D,
    computeContourCurves,
    computeSectionCurves,
    computeSilhouetteCurves,
  }));
  const captureCommandMeshScopeStep = (input: CaptureCommandMeshScopeInput) => captureCommandMeshScope({
    coldIntent,
    resultRef, setSubObjectSelection, nativeSubDSelectionRef, groupEditCtxRef, groupsRef,
    blockInstancesRef, historyLinksRef, documentStore, sceneMeshesRef, hiddenMeshIdsRef,
    deletedMeshIdsRef, setSelectedMeshIds, setSelectedCurveIds, lockedMeshIdsRef, selectedMeshIdsRef,
    selectedCurveIdsRef, layersRef, activeLayerRef, interactiveSessionRef, archPropsMapRef,
    subObjectRef, subdCagesRef, selectedClippingSectionIdRef, selectedLightIdRef,
    selectedAnnotationIdRef, pickedFace,
  }, input);
  const admitLegacyFaceRouteStep = (input: AdmitLegacyFaceRouteInput) => admitLegacyFaceRoute({
    exactStepIssue, rhinoOptionsRef, exactRegistry, subObjectRef, log,
  }, input);
  const captureCommandPackFenceStep = (input: CaptureCommandPackFenceInput) => captureCommandPackFence({
    graphRef, referenceEpochRef, groupEditCtxRef, groupsRef, blockInstancesRef, documentStore,
    rhinoOptionsRef, sceneMeshesRef, sceneCurvesRef, hiddenMeshIdsRef, hiddenCurveIdsRef,
    lockedMeshIdsRef, selectedMeshIdsRef, selectedCurveIdsRef, lockedCurveIdsRef, layersRef,
    activeLayerRef, coldIntent, lastNonEnterCommandRef, selectedAnnotationIdRef, log,
  }, input);
  const startChainCommandStep = (input: StartChainCommandInput) => startChainCommand({
    subDPostSelectKind, softCreaseAbort, chainRef, lastNonEnterCommandRef, advanceEdgeFilter,
    cancelEdgeFilter, finishChain,
  }, input);
  const routeWorkspaceCommandStep = (input: RouteWorkspaceCommandInput) => routeWorkspaceCommand({
    setSelectionFilter, setSelectionFilterOpen, selectionFilterRef, selectionFilterOpenRef,
    setSubDSelectionMode, setPointsOn, log, applySunStudyCommand, triggerImportGh, saveTomo3DProject,
    triggerOpenProject,
  }, input);
  const bindCommandConstructionPlaneStep = () => bindCommandConstructionPlane({
    setCplane, cplaneRef, cplaneStackRef, log, pushHistory, pristineRhino: () => viewportInteractionProfile() === "rhino" && !exactV2.active() && exactEligible(),
  });
  const executeParsedBody = useParsedCommandDispatcher({
    angleCommand, measurementCommand, canonicalDeleteCommand, extrudeSurfaceCommand,
    guardedSubdCommand, cutMeshesCommand, selectComponentsCommand, nativeSubdEditsCommand,
    interactiveEntryCommand, primitivesCommand, curveSolidsCommand, transformsCommand,
    documentEditsCommand, fileExchangeCommand, selectionCommand, selectionFiltersCommand,
    metadataCommand, blockInstancesCommand, constructionPlanesCommand, analysisCommand,
    meshRepairCommand, viewToolsCommand, displayAidsCommand, blueprintCommand,
  }, {
    runGapBudgetR6Pack, runGapR9Pack, runSubdR7Pack, runWaveR8Pack, runLightsPack, runDraftingPack,
    loadSubdModule, loadLazyViewportOps,
  }, {
    captureCommandMeshScopeStep, admitLegacyFaceRouteStep, captureCommandPackFenceStep,
    startChainCommandStep, routeWorkspaceCommandStep, bindCommandConstructionPlaneStep,
    handleLayerStateCommand, handlePluginCommand, log,
    readCommandLayout: () => bindDocumentLayout(documentStore.session),
    readPlane: () => cplaneRef.current, language: () => rhinoOptionsRef.current.appearance.language,
    makeSelectionOperations: () => createSelectionCommandOperations({
      hiddenMeshIdsRef, hiddenCurveIdsRef, sceneCurvesRef, lockedMeshIdsRef, selectedMeshIdsRef,
      selectedCurveIdsRef, lockedCurveIdsRef, previousSelectionRef, log, commit, allMeshesNow,
    }),
    makeSubdOperations: ({ cloneSubDCage, subdCageToMesh }) => createSubdCommandOperations({
      resultRef, sceneMeshesRef, hiddenMeshIdsRef, selectedMeshIdsRef, lastCreatedIdsRef, subdCagesRef,
      log, pushHistory, commit, allMeshesNow, finishCreatedMesh, cloneSubDCage, subdCageToMesh,
    }),
  });

  // Explicit primitive creation is already authorized; an interactive
  // point picker has not committed anything and does not block Save.
  const make2dDrawing=useMake2dWorkbenchB1({exactV2,exactPicks,documentStore,rhinoOptionsRef,renderCamera,clippingPlaneRef,clippingSectionsRef,selectedClippingSectionIdRef,selectedMeshIdsRef,selectedCurveIdsRef,projectNameRef,lang,log});
  const quantities=useExactQuantityWorkbenchV2({exactV2,exactPicks,documentStore,units:rhinoOptions.units,selectedMeshIdsRef,selectedCurveIdsRef,lang,log,exactAngle});
  const textEditor=useTextAnnotationDialog({document:documentStore,annotations:annotationsRef,busy:()=>!!(interactiveSessionRef.current||activePrompt),unit:rhinoOptions.units,lang,plane:()=>textEffectivePlane(cplaneRef.current,viewportLayoutRef.current==="single"?cameraPresetRef.current:activeModelPaneRef.current),place:options=>beginInteractiveSession("Text",options,[]),commit,log});
  const executeParsed = useCallback(async (parsed: ParsedCommand, ownsAiSession?: () => boolean): Promise<void> => {
    if(ownsAiSession?.()===false||blueprintMove.control.route(parsed,ownsAiSession))return;const lightRoute=routeSceneLightCommand(parsed,{rows:()=>sceneLightsRef.current,selected:()=>selectedLightIdRef.current,unit:()=>rhinoOptionsRef.current.units,editable:sceneLightEditable,select:selectSceneLight,append:appendSceneLight,commit:commitLightRows,begin:beginInteractiveSession,log});if(lightRoute){await lightRoute;return;}
    const drawing=make2dDrawing.route(parsed,ownsAiSession);if(drawing)return drawing; const quantity=quantities.route(parsed,ownsAiSession);if(quantity)return quantity;
    const industrial=routeIndustrialExportB3(parsed,{exactV2,exactPicks,view:documentStore.getKernelReadProjectionV2(),unit:rhinoOptionsRef.current.units,projectName:projectNameRef.current,lang,log},ownsAiSession);if(industrial)return industrial;
    if (routeRhinoZoom(parsed,viewportInteractionProfile(),cameraActionRef.current,log,ownsAiSession)) return;
    return runParsedCommandV2({
    documentStore, rhinoOptionsRef, setSelectedMeshIds, setSelectedCurveIds, selectedMeshIdsRef,
    selectedCurveIdsRef, interactiveSessionRef, pendingExplicitEdits, cplaneRef, projectNameRef, log,
    exactV2, exactSurface, lineStartGate, primitiveGate, exactPicks, clearExactSelectionV2,
    featurePicker, exactCurveEdit, viewV2, solidTool, exactArrayDraft:arrayPreview.tool, lang, handleClearSubObject, exactEligible,
    exactContour, runExactPrimitiveV2, lineLayerReady, captureLayerCreation, exactMove, exactAngle, exactLine, exactOrganization,exactSelectionCommand,
    deleteSelectedAnnotations:()=>{const rows=annotationsRef.current,next=rows.filter(a=>!a.selected&&a.id!==selectedAnnotationIdRef.current);if(next.length===rows.length)return false;if(commit({annotations:next})){selectedAnnotationIdRef.current=null;setSelectedAnnotationId(null);log("result","Deleted annotation(s). Undo restores them.");}return true;},
    startExactPushPull:raw=>{const options=parseExactPushPullOptionsV2(raw,rhinoOptionsRef.current.units);if(!options){log("info","PushPull: pick a face, enter a distance, or choose Mode=Extrude/Extend.");return true;}viewportPaneRef.current?.querySelector<HTMLCanvasElement>("canvas[data-model-viewport=true]")?.focus({preventScroll:true});return sketchPullViewport.current?.(options)??false;},
    readPane:()=>viewportLayoutRef.current==="single"?cameraPresetRef.current:activeModelPaneRef.current,repaintPreview:()=>setHoverPoint(p=>[...p] as Pt),paintNativePreview:paintBoxPreview, executeParsedBody, setArraySession:session=>{interactiveSessionRef.current=session;setInteractiveSession(session);},
    openTextDialog:textEditor.openCreate,
    startProtectedSelection:name=>{
      const session=documentStore.session, revision=documentStore.revision, generation=viewportInteractionGeneration();
      startProtectedObjectPick(name,{
        read:()=>({meshes:sceneMeshesRef.current,curves:sceneCurvesRef.current,layers:layersRef.current,
          hiddenMeshIds:hiddenMeshIdsRef.current,hiddenCurveIds:hiddenCurveIdsRef.current,
          lockedMeshIds:lockedMeshIdsRef.current,lockedCurveIds:lockedCurveIdsRef.current}),
        current:()=>documentStore.session===session&&documentStore.revision===revision&&
          isCurrentViewportGesture(generation)&&!groupEditCtxRef.current&&!clippingPlaneRef.current.enabled&&
          !clippingSectionsRef.current.some(section=>section.enabled)&&
          !documentStore.hasKernelHistoryAuthority()&&!exactRegistry.current,
        session:()=>interactiveSessionRef.current,
        present:next=>{interactiveSessionRef.current=next;setInteractiveSession(next);}, commit,report:log,
      });
    },
  }, parsed, ownsAiSession);
  }, [blueprintMove.control,sceneLightEditable,selectSceneLight,appendSceneLight,commitLightRows,beginInteractiveSession,textEditor.openCreate,arrayPreview.tool, commit, documentStore, featurePicker, exactContour.start, exactAngle, exactLine, exactMove, exactOrganization, exactSelectionCommand, exactEligible, exactV2, exactSurface, exactCurveEdit, solidTool.start, solidTool.cancel, exactPicks, clearExactSelectionV2, lang, executeParsedBody, handleClearSubObject, lineLayerReady, captureLayerCreation, lineStartGate, primitiveGate, log, runExactPrimitiveV2, viewV2]);
  /* Function declaration keeps aid toggles available to earlier command closures. */
  function toggleAid(key: AidKey): void {
    setAids((prev) => {
      switch (key) {
        case "gridSnap":
          return { ...prev, gridSnap: !prev.gridSnap };
        case "ortho":
          return { ...prev, ortho: !prev.ortho };
        case "planar":
          return { ...prev, planar: !prev.planar };
        case "osnap":
          return { ...prev, osnap: !prev.osnap };
        case "smartTrack":
          return { ...prev, smartTrack: !prev.smartTrack };
        case "gumball":
          return { ...prev, gumball: !prev.gumball };
        case "showGrid":
          return { ...prev, showGrid: !prev.showGrid };
        case "recordHistory":
          return { ...prev, recordHistory: !prev.recordHistory };
      }
    });
  }

  const repeatLast = useCallback(() => repeatCommand({
    finishFeature: () => { if (exactCurveEdit.active()) {void exactCurveEdit.finish();return true;}
      if (exactSurface.active()) {void exactSurface.finish();return true;}
      if (!featurePicker.active()) return false; void featurePicker.finish(); return true; },
    creasePending: () => !!softCreaseAbort.current && !softCreaseAbort.current.signal.aborted,
    finishSubd: () => advanceEdgeFilter() || finishChain("accept"),
    pendingCommand: () => subDPostSelectRef.current,
    interactive: () => interactiveSession,
    finishInteractive, promptOpen: () => !!activePrompt, last: () => lastExecutedRef.current,
    markRepeating: value => { repeatingRef.current = value; }, issue: executeParsed, log,
  }), [advanceEdgeFilter, activePrompt, featurePicker, exactCurveEdit, exactSurface, executeParsed, finishChain, finishInteractive, interactiveSession, log]);

  /* RMB-click repeat is deliberately deaf for 400 ms after an interactive
     command committed — the finishing right-click must never relaunch it
     (e.g. a second ExtrudeCrv solid on the same curve). */
  const handleRepeatLastFromViewport = useCallback(() => {
    if (performance.now() - lastInteractiveCommitAtRef.current < 400) return;
    actionsRef.current.repeatLast();
  }, []);

  /* ---------------- raw command entry / interactive prompt ---------------- */
  /* Single-command core: `executeRaw` below owns macro splitting. */
  const wallToolBusy = useRef(false);
  wallToolBusy.current = !!(revolveUI.active || loft.active || knifeUI.active || matchUI.active || softCreasePreview || activePrompt);
  const openEngineeringStage = async (source:import("./engineering/stageBridge").EngineeringStageSource) => {
    const ticket=beginDocumentIntent(),{view,ready}=captureExactReplacement();
    return applyTomo3DProject.fromLibrary(ticket,source.managedProject,view,ready,(current,install)=>exactV2.adopt(source,current,install));
  };
  const saveEngineeringStage = async (expected?:{documentId:string;revision:number}) => {
    const owner=exactV2.active(),lease=exactV2.current();if(!owner?.engineering||!lease||expected&&(lease.documentId!==expected.documentId||lease.revision!==expected.revision))throw Error("Native document changed. Select the current engineering stage.");if(refuseSaveDuringExplicitEdit())throw Error("Finish or cancel the active edit before saving.");if(assets.instances.length)throw Error("Use SaveAs to retain furniture in a portable project.");
    return exactV2.saveManaged(()=>readCurrentSaveProject(documentStore.getSnapshot(),graphRef.current.name?.trim()||projectNameRef.current||"Untitled"));
  };
  const executeRawSingle = useCallback((raw: string, inMacro = false, ownsAiSession?: () => boolean) =>
    dispatchRawCommand({
      repeat: repeatLast,
      guard(text, commandToken, inMacro) {
        if(!inMacro&&!ownsAiSession&&/^_?(?:save|savetolibrary)$/i.test(text.trim())&&exactV2.active()?.engineering){const bridge=exactV2.active()!.engineering!.bridge,scope=exactV2.current();return saveEngineeringStage(scope).then(()=>log("result",bridge.mode==="releaseCheckout"?"Historical copy saved; original release is unchanged.":bridge.getStage()?.branchOnly?"Private branch saved; issue a discipline commit before closing.":"Profession saved.")).catch(e=>log("error",String(e)));}
        if(/^(?:SaveToLibrary|OpenFromLibrary)$/i.test(commandToken)){
          return import("./app/managedProjectCommand").then(({runManagedProjectCommand})=>runManagedProjectCommand(text,{
            desktop:isTauri,manual:!inMacro&&!ownsAiSession,log,
            save:async()=>{
              if(refuseSaveDuringExplicitEdit())throw Error("Finish the current edit before saving.");
              if(assets.instances.length)throw Error(lang==="zh-CN"?"请使用「保存」将家具与工程一起存为 .tomo3d。":"Use Save to include furniture in a .tomo3d project.");
              return exactV2.saveManaged(()=>readCurrentSaveProject(documentStore.getSnapshot(),graphRef.current.name?.trim()||projectNameRef.current||"Untitled"));
            },
            open:async id=>{
              const ticket=beginDocumentIntent(),{view,ready}=captureExactReplacement();
              return applyTomo3DProject.fromLibrary(ticket,id,view,ready,(current,install)=>exactV2.adopt({managedProject:id},current,install));
            }
          }));
        }
        if(/^_?restoreautosave$/i.test(commandToken)){
          if(!inMacro&&!ownsAiSession&&/^_?restoreautosave$/i.test(text))return restoreAutosave();
          log("info","RestoreAutosave: run the standalone command without arguments.");
          return;
        }
        const retiredExact=legacyExactAuthoringNotice(commandToken);
        if(retiredExact){log("info",retiredExact);return;}
        if(documentStore.hasKernelReadBinding()&&/^exact/i.test(commandToken.replace(/^[_!-]+/,""))){
          log("info",rhinoOptionsRef.current.appearance.language==="zh-CN"?"此构建尚未接入此 Rust 精确命令；未修改模型。":"This exact command is not connected to the Rust session. Nothing changed.");
          return;
        }
        if (!/^(?:save|saveas)$/i.test(commandToken.replace(/^[_!-]+/,""))) softCreaseAbort.current?.abort();
        if (!/^(?:save|saveas|enter)$/i.test(commandToken.replace(/^[_!-]+/,""))) cancelEdgeFilter();
        if (!inMacro && lastSketchCopyRef.current && lastSketchCopyRef.current.documentSession === documentStore.session &&
            lastSketchCopyRef.current.revision === documentStore.revision) {
          const parsedArr = parseSketchCopyArrayInput(text);
          if (parsedArr) {
            if ("error" in parsedArr) { log("error", parsedArr.error); return; }
            const staged = stageSketchCopyArray(lastSketchCopyRef.current, parsedArr, {
              sceneMeshes: sceneMeshesRef.current, sceneCurves: sceneCurvesRef.current,
              subdCages: subdCagesRef.current, archPropsMap: archPropsMapRef.current,
              blockInstances: blockInstancesRef.current, groups: groupsRef.current, activeEditGroupName: groupEditCtxRef.current?.kind === "group" ? groupEditCtxRef.current.name : undefined, lockedMeshIds: lockedMeshIdsRef.current,
              hiddenMeshIds: hiddenMeshIdsRef.current, lockedCurveIds: lockedCurveIdsRef.current,
              hiddenCurveIds: hiddenCurveIdsRef.current,
            });
            if (!staged.ok) { log("error", staged.error); return; }
            pushHistory();
            if (commit(staged.patch, false)) {
              lastSketchCopyRef.current = { ...lastSketchCopyRef.current, revision: documentStore.revision,
                spawnedMeshIds: staged.spawnedMeshIds, spawnedCurveIds: staged.spawnedCurveIds };
              lastCreatedIdsRef.current = [...staged.spawnedMeshIds, ...staged.spawnedCurveIds];
              log("result", rhinoOptionsRef.current.appearance.language === "zh-CN"
                ? `阵列复制（${text.trim()}）：共 ${staged.count} 个副本。`
                : `Copy array (${text.trim()}): ${staged.count} copies.`);
            }
            return;
          }
        }
        const wall = !inMacro && /^_?makehole$/i.test(text);
        if (wall) {
          lastExecutedRef.current = null;
          log("command", text);
        }
        const exact = dispatchExact(text, {
          wall: wall ? {read:readWall, busy:()=>wallToolBusy.current, commit, zh:rhinoOptionsRef.current.appearance.language==="zh-CN"} : undefined,
          log,
        });
        if (exact) return exact;
        return NEXT_COMMAND;
      },
      project: (text, token) => runRawProjectCommand({
        rhinoOptionsRef, sceneMeshesRef, archPropsMapRef, subdCagesRef, blockObjectMapRef,
        log, saveTomo3DProject, triggerOpenProject, onExactTakeoff:quantities.open,
      }, text, token.toLowerCase()),
      extension: (text, token) => runRawExtensionCommand({
        graphRef, documentStore, rhinoOptionsRef, setLastCommand, log, applySunStudyCommand,
        handleLayerStateCommand, handlePluginCommand, triggerImportGh,
      }, token, token.toLowerCase(), text),
      catalog: (text, macro, owns) => resolveRawCatalogCommand({
        rhinoOptionsRef, setActivePrompt, setLastCommand, lastExecutedRef, log, exactV2, exactEligible, currentExactProjection:documentStore.getKernelReadProjectionV2,canRouteBlueprintMove:blueprintMove.control.canRoute,hasSelectedAnnotation:()=>!!selectedAnnotationIdRef.current||annotationsRef.current.some(a=>a.selected),
      }, text, macro, executeParsed, owns),
    }, raw, inMacro, ownsAiSession),
    [blueprintMove.control, commit, dispatchExact, readWall, cancelEdgeFilter, applySunStudyCommand, exactEligible, exactV2,
      executeParsed, handleLayerStateCommand, handlePluginCommand, log, repeatLast, saveTomo3DProject,
      applyTomo3DProject,beginDocumentIntent,exactEditSubmitting,isTauri,refuseSaveDuringExplicitEdit,
      triggerOpenProject, triggerImportGh, documentStore, restoreAutosave, rhinoOptionsRef, quantities.open],
  );

  const executeRaw = useCommandDispatch({
    resetLine: lineStartGate.reset,
    consumeToolText:exactCurveEdit.text,
    finishEmpty: async () => {
      const session=interactiveSessionRef.current, finish=session?.exactDocumentFinish??session?.protectedObjectPick?.finish;
      if(finish){finish();return true;}
      return (await exactSurface.finish()) || await featurePicker.finish() || await exactCurveEdit.finish();
    },
    settings: () => ({ aliases: rhinoOptionsRef.current.customAliases,
      zh: rhinoOptionsRef.current.appearance.language === "zh-CN",
      contourActive: interactiveSessionRef.current?.commandName === "ExtrudeContour" }),
    refuseSave: refuseSaveDuringExplicitEdit,
    newDocument: async segments => {
      exactV2.cancelDeferredHistory();if(unionPreview.tool.active()){
        const session=documentStore.session,projection=documentStore.getKernelReadProjectionV2(),intent=coldIntent.current,stopped=intent.stopped,sv=exactPicks.version,pv=cplaneRef.version,epoch=viewportInteractionGeneration();
        unionPreview.tool.cancel();await unionPreview.tool.settled();
        if(session!==documentStore.session||projection!==documentStore.getKernelReadProjectionV2()||intent!==coldIntent.current||intent.stopped!==stopped||sv!==exactPicks.version||pv!==cplaneRef.version||!isCurrentViewportGesture(epoch))return;
      }
      return runNewDocumentCommand({
    skpAbortRef, documentStore, rhinoOptionsRef, blankLayoutSheet, interactiveSessionRef, coldIntent,
    log, exactV2, primitiveGate, solidTool, cancelLoft, cancelRevolve, cancelKnife, cancelMatch,
    refuseRustReplacement, beginOpen, hasProjectWork, applyTomo3DProject,
  }, segments);},
    resetPrimitive: primitiveGate.reset,
    beginLine: raw => {
      const intent = beginCommandLineLease(coldIntent, () => documentStore.session);
      if (interactiveSessionRef.current?.facePlane && !/^\s*_*save(?:as)?\b/i.test(raw)) cancelInteractiveSession();
      return intent;
    },
    batch: (raw, manual) => runBoxBatchCommand({
    resultRef, nativeSubDSelectionRef, chainRef, subDPostSelectRef, groupEditCtxRef, documentStore,
    sceneMeshesRef, sceneCurvesRef, deletedMeshIdsRef, layersRef, activeLayerRef,
    interactiveSessionRef, archPropsMapRef, subObjectRef, lastCreatedIdsRef, log, commit,
  }, raw, manual),
    cancelPreviewTools: () => { cancelKnife(); cancelLoft(); cancelMatch(); cancelRevolve(); },
    repeat: repeatLast, issue: executeRawSingle, log,
  });

  const acceptPrompt = useCallback((text = "") => {
    if (!activePrompt) return;
    if (activePrompt.isCurrent && !activePrompt.isCurrent()) {
      if (activePrompt.spec.name==="PushPull") pendingPushPull.current=null;
      setActivePrompt(null);
      log("error", activePrompt.staleMessage ?? "ExtrudeSrf: selection or document changed. Select the surface again.");
      return;
    }
    if (activePrompt.submitText) { activePrompt.submitText(text);return; }
    if (activePrompt.spec.name === "ExtrudeSrf" && !surfaceExtrusionArgs(text, rhinoOptionsRef.current.units)) {
      log("error", activePrompt.spec.prompt);
      return;
    }
    const parsed: ParsedCommand = {
      spec: activePrompt.spec,
      rawArgs: text,
      options: { ...activePrompt.values },
      hasExplicitArgs: true,
    };
    setActivePrompt(null);
    lastExecutedRef.current = parsed;
    setLastCommand(parsed.spec.name);
    log("command", `${parsed.spec.name} ${text || formatCommandOptions(parsed.spec, parsed.options)}`.trim());
    void executeParsed(parsed);
  }, [activePrompt, executeParsed, log]);

  const cancelPrompt = useCallback(() => {
    exactV2.cancelDeferredHistory();primitiveGate.reset();
    if(featurePicker.cancel()||exactSurface.cancel()||exactCurveEdit.cancel())return; cancelPendingExplicitEdits();
    coldIntent.current = { stopped: false };
    pendingPushPull.current=null;
    if(exactPreviewCancel()) return;
    if (finishChain("cancel")) return;
    if (subDPostSelectRef.current) {
      stopSubDPostSelect();syncNativeSubDSelection([]);return;
    }
    if (!activePrompt) {
      if (exactPicks.get().view || subObjectRef.current || nativeSubDSelectionRef.current.length || physicalEdgeRef.current.length) handleClearSubObject();
      return;
    }
    log("info", `${activePrompt.spec.name}: cancelled.`);
    setActivePrompt(null);
  }, [activePrompt, cancelPendingExplicitEdits, primitiveGate, exactPicks, exactV2, featurePicker, exactSurface, exactCurveEdit, log, finishChain, stopSubDPostSelect, syncNativeSubDSelection, handleClearSubObject]);

  const updatePromptOption = useCallback(
    (key: string, value: string) => {
      setActivePrompt((prev) => {
        if (!prev) return prev;
        const canonical =
          prev.spec.options?.find((o) => o.key.toLowerCase() === key.toLowerCase())?.key ?? key;
        return { ...prev, values: { ...prev.values, [canonical]: value } };
      });
    },
    [],
  );

  const runCommand = useCallback(
    (cmd: string) => {
      if(!assets.command(cmd))void executeRaw(cmd);
    },
    [executeRaw],
  );

  const runPrimaryBox=useCallback(()=>{void runCommand("Box");},[runCommand]);

  const prepareLocalComponentMenu=useCallback(():LocalComponentMenu|null=>{
    const saved=readLocalComponentWorkspace();
    const stale=()=>log("info",lang==="zh-CN"
      ?"当前工程或图层已改变。请重新打开组件列表；没有写入。"
      :"The document or layer changed. Open Local components again; nothing changed.");
    if(!saved.writable||interactiveSessionRef.current){
      log("info",lang==="zh-CN"?"请先结束编辑并选择可写图层，再打开组件列表。":
        "Finish the current edit and choose a writable layer before opening Local components.");
      return null;
    }
    stopSketchUpMaterialPick();
    stopSketchUpObjectPaint();
    const same=()=>{
      const now=readLocalComponentWorkspace();
      return !interactiveSessionRef.current && now.writable && now.session===saved.session &&
        now.revision===saved.revision && now.layer===saved.layer && now.definitions===saved.definitions;
    };
    function creationScope(workspace:LocalComponentWorkspace):LocalComponentCreationScope{
      const blocked=new Set([...hiddenMeshIdsRef.current,...lockedMeshIdsRef.current,...deletedMeshIdsRef.current,
        ...groupsRef.current.flatMap(group=>group.ids),...blockObjectMapRef.current.keys(),
        ...subdCagesRef.current.keys(),...historyLinksRef.current.keys(),...historyLinksRef.current.values(),
        ...documentStore.getSnapshot().sketchRectangleOwners.map(owner=>owner.meshId)]);
      const layerCounts=new Map<string,number>();
      for(const row of layersRef.current)layerCounts.set(row.name,(layerCounts.get(row.name)??0)+1);
      const writableLayers=new Set(layersRef.current.filter(row=>!row.layerLocked&&!row.layerHidden &&
        layerCounts.get(row.name)===1).map(row=>row.name));
      for(const curve of sceneCurvesRef.current)if(curve.id)blocked.add(curve.id);
      return {...workspace,meshes:sceneMeshesRef.current,meshIds:selectedMeshIdsRef.current,blocked,writableLayers,
        mixed:!!(selectedCurveIdsRef.current.length || selectedLightIdRef.current || selectedAnnotationIdRef.current ||
          selectedClippingSectionIdRef.current || interactiveSessionRef.current)};
    }
    const creation=armLocalComponentCreation(creationScope(saved));
    const entries=saved.definitions.slice(0,128);
    return {
      entries:entries.map(def=>({label:def.name,members:def.meshes.length,available:localComponentChoice(saved.definitions,def)})),
      canCreate:creation!==null,
      create(){
        if(!creation||!same()){stale();return;}
        const occupied=new Set([...allMeshesNow(),...sceneCurvesRef.current,...blockInstancesRef.current]
          .flatMap(item=>item.id?[item.id]:[]));
        const proposal=creation.create(creationScope(readLocalComponentWorkspace()),occupied,()=>uid("blk"));
        if(!proposal.ok){
          log("error",lang==="zh-CN"?"无法创建组件；没有改动当前模型。":proposal.error);
          return;
        }
        const revision=documentStore.revision;
        commit({blocks:[...blocksRef.current,proposal.def],blockInstances:[...blockInstancesRef.current,proposal.owner],
          selectedMeshIds:proposal.owner.objectIds,selectedCurveIds:[]});
        if(documentStore.revision!==revision)log("result",lang==="zh-CN"
          ?`已从 ${proposal.def.meshes.length} 个对象原地创建组件“${proposal.def.name}”，可一次撤销。`
          :`Created local component “${proposal.def.name}” in place from ${proposal.def.meshes.length} object(s). One Undo restores the original selection.`);
      },
      choose(index){
        const def=entries[index];
        if(!def||!same()){stale();return;}
        const lease=armLocalComponent(readLocalComponentWorkspace(),def);
        if(!lease){
          log("info",lang==="zh-CN"?"只能放置已验证的普通网格定义。没有写入。":"This definition is not a verified mesh-only component. Nothing changed.");
          return;
        }
        const mode=beginInteractiveSession("ComponentInsert",{},[]);
        localComponentPlacement.current={mode,lease};
        viewportPaneRef.current?.querySelector<HTMLCanvasElement>("canvas[data-model-viewport=true]")?.focus({preventScroll:true});
      },
    };
  },[allMeshesNow,beginInteractiveSession,commit,documentStore,lang,log,readLocalComponentWorkspace,stopSketchUpMaterialPick,stopSketchUpObjectPaint]);

  /** CommandBar empty-line `Tab` handoff (reuses the SubDTab command path). */
  const handleToggleSubDSmooth = useCallback(() => {
    runCommand("SubDTab");
  }, [runCommand]);

  /* ---------------- viewport callbacks ---------------- */
  const { sketchupGroupEdit, handleExitGroupEdit, handleDoubleClickMesh, enterInspector } =
    useGroupEditAppBindings(groupBlock, {allMeshesNow, sceneCurvesRef, hiddenMeshIdsRef, lockedMeshIdsRef,
      deletedMeshIdsRef, hiddenCurveIdsRef, lockedCurveIdsRef, selectedMeshIdsRef, selectedCurveIdsRef,
      setSelectedMeshIds, setSelectedCurveIds}, handleClearSubObject, log);

  const releaseComponentPick = useCallback((replaceExact=true) => {
    if (chainRef.current || subDPostSelectRef.current) {
      if(replaceExact) clearExactSelectionV2();
      return;
    }
    if (replaceExact && exactPicks.get().view) {handleClearSubObject();return;}
    if (subObjectRef.current || nativeSubDSelectionRef.current.length || physicalEdgeRef.current.length) {
      subObjectRef.current=null;setSubObjectSelection(null);syncNativeSubDSelection([]);
    }
  }, [clearExactSelectionV2,exactPicks,handleClearSubObject,syncNativeSubDSelection]);

  const handleSelectMeshes = useCallback(
    (ids: string[], mode: "replace" | "add" | "toggle" | "remove") => {
      blueprintFocusRef.current = false;
      if(ids.length&&mode!=="remove")selectSceneLight(null);
      if (mode === "replace" || (mode !== "remove" && ids.length)) releaseComponentPick(mode === "replace");
      const locked = new Set(lockedMeshIdsRef.current);
      const deleted = new Set(deletedMeshIdsRef.current);
      const expanded = expandSelectionForGroupsAndBlocks(
        ids,
        groupsRef.current,
        blockInstancesRef.current,
        groupEditCtxRef.current,
      );
      const knownCurveIds = new Set(sceneCurvesRef.current.map((c) => c.id ?? ""));
      const nextSelected = updateMeshIds(selectedMeshIdsRef.current, expanded, mode,
        locked, new Set(hiddenMeshIdsRef.current), deleted, knownCurveIds);
      selectedMeshIdsRef.current = nextSelected;
      setSelectedMeshIds(nextSelected);
      /* Rhino verb-noun post-selection: keep the active session's targets in sync. */
      const curSess = interactiveSessionRef.current;
      if (curSess && curSess.options.__selecting === "Yes") {
        const updated = updateInteractiveSelection(curSess, (curSess.cellPostSelect || curSess.commandName==="Block" || includesCurveTargets(curSess.commandName)) ? [...nextSelected, ...selectedCurveIdsRef.current] : nextSelected);
        interactiveSessionRef.current = updated;
        setInteractiveSession(updated);
      }
    },
    [releaseComponentPick,selectSceneLight],
  );

  /* P-4J: movable lights & annotations (gizmo drag / nudge). */
  const editDotLabel = (id: string) => {
    if(textEditor.openEdit(id))return true;
    const ann=annotationsRef.current.find(a=>a.id===id);if(!ann||(ann.kind!=="dot"&&ann.kind!=="dim_chain"))return false;
    const next=ann.kind==="dim_chain"?startDimensionBaselineEdit(id,ann,layoutSheetRef.current.dimensionStyle??ann.style):startDotLabelEdit(id);
    interactiveSessionRef.current = next; setInteractiveSession(next); setActivePrompt(null);
    return true;
  };
  const handleMoveAnnotation = useCallback((id: string, delta: Pt) => {
    if (!annotationsRef.current.some(a => a.id === id)) return;
    commit({annotations: annotationsRef.current.map(a => a.id === id ? translateAnnotation(a, delta) : a)});
  }, [commit]);

  const handleSelectCurves = useCallback(
    (ids: string[], mode: "replace" | "add" | "toggle" | "remove") => {
      blueprintFocusRef.current = false;
      if(ids.length&&mode!=="remove")selectSceneLight(null);
      if (mode === "replace" || (mode !== "remove" && ids.length)) releaseComponentPick(mode === "replace");
      const hidden = new Set(hiddenCurveIdsRef.current);
      const locked = new Set(lockedCurveIdsRef.current);
      const expanded = expandSelectionForGroupsAndBlocks(
        ids,
        groupsRef.current,
        blockInstancesRef.current,
        groupEditCtxRef.current,
      );
      const knownMeshIds = new Set([
        ...(resultRef.current?.meshes ?? []).map((m) => m.id),
        ...sceneMeshesRef.current.map((m) => m.id),
      ]);
      const valid = expanded.filter(
        (id) => !knownMeshIds.has(id) && !hidden.has(id) && !locked.has(id),
      );
      const next = new Set(mode === "replace" ? [] : selectedCurveIdsRef.current);
      for (const id of valid) {
        if (mode === "remove" || (mode === "toggle" && next.has(id))) next.delete(id);
        else next.add(id);
      }
      selectedCurveIdsRef.current = [...next];
      setSelectedCurveIds(selectedCurveIdsRef.current);
      const session = interactiveSessionRef.current;
      if (session && (session.cellPostSelect || session.commandName==="Block" || includesCurveTargets(session.commandName)) && session.options.__selecting === "Yes") {
        const updated = updateInteractiveSelection(session, [...selectedMeshIdsRef.current, ...next]);
        interactiveSessionRef.current = updated;
        setInteractiveSession(updated);
      }
    },
    [releaseComponentPick,selectSceneLight],
  );

  // Selection changes retire the panel's confirmation capability. Only
  // this App-local closure can read the session, IDs or geometry.
  const readAiMove = useCallback(() => {
    const meshIds = selectedMeshIdsRef.current;
    if (exactRegistry.current || groupEditCtxRef.current || interactiveSessionRef.current || subObjectRef.current ||
        nativeSubDSelectionRef.current.length || chainRef.current || subDPostSelectRef.current ||
        selectedLightIdRef.current || selectedAnnotationIdRef.current || selectedClippingSectionIdRef.current ||
        blueprintFocusRef.current ||
        groupsRef.current.some(group=>meshIds.some(id=>group.ids.includes(id)))) return null;
    return {
      session:documentStore.session, revision:documentStore.revision, meshIds,
      curveIds:selectedCurveIdsRef.current, historyLinks:historyLinksRef.current,
      scene:{blocks:blocksRef.current, blockInstances:blockInstancesRef.current,
        sceneMeshes:sceneMeshesRef.current, sceneCurves:sceneCurvesRef.current},
      loose:{layers:layersRef.current,groups:groupsRef.current,previews:resultRef.current?.meshes ?? []},
      unavailable:new Set([...lockedMeshIdsRef.current,...hiddenMeshIdsRef.current,
        ...deletedMeshIdsRef.current,...subdCagesRef.current.keys(),
        ...documentStore.getSnapshot().sketchRectangleOwners.map(owner=>owner.meshId)]),
    };
  }, [selectedMeshIds,selectedCurveIds,sceneMeshes,sceneCurves,hiddenMeshIds,lockedMeshIds,
    deletedMeshIds,groupEditCtx,subObjectSelection,nativeSubDSelection,layers,groups,result,
    selectedLightId,selectedAnnotationId,selectedClippingSectionId]);
  const prepareAiMove = useCallback((prompt:string)=>
    prepareSelectedMove(prompt,readAiMove,patch=>commit(patch)),
    [commit,readAiMove]);
  const readAiDrawing = useCallback(() => {
    const curveIds=selectedCurveIdsRef.current;
    if (exactRegistry.current || selectedMeshIdsRef.current.length || groupEditCtxRef.current ||
        interactiveSessionRef.current || subObjectRef.current || nativeSubDSelectionRef.current.length ||
        chainRef.current || subDPostSelectRef.current || blueprintFocusRef.current || selectedLightIdRef.current ||
        selectedAnnotationIdRef.current || selectedClippingSectionIdRef.current) return null;
    const blockedLayers=new Set(layersRef.current.filter(l=>l.layerHidden || l.layerLocked).map(l=>l.name.toLowerCase()));
    const history=historyLinksRef.current;
    return {
      session:documentStore.session,revision:documentStore.revision,batch:aiCadBatch.current,curveIds,
      sceneCurves:sceneCurvesRef.current,
      unavailable:new Set([...hiddenCurveIdsRef.current,...lockedCurveIdsRef.current,
        ...groupsRef.current.flatMap(g=>g.ids),...blockInstancesRef.current.flatMap(b=>b.objectIds),
        ...history.keys(),...history.values(),
        ...sceneCurvesRef.current.flatMap(c=>c.id && (!c.layer || blockedLayers.has(c.layer.toLowerCase())) ? [c.id] : [])]),
    };
  }, [documentStore,documentStore.revision,selectedCurveIds,selectedMeshIds,sceneCurves,layers,groups,
    hiddenCurveIds,lockedCurveIds,groupEditCtx,subObjectSelection,nativeSubDSelection,
    selectedLightId,selectedAnnotationId,selectedClippingSectionId]);
  const prepareAiDrawing = useCallback((height:string)=>prepareDrawingExtrusion(height,readAiDrawing,mesh=>{
    const id=uid("mesh");
    const changed=commit({sceneMeshes:[...sceneMeshesRef.current,{...mesh,id}],
      selectedMeshIds:[id],selectedCurveIds:[]});
    if(changed) lastCreatedIdsRef.current=[id];
    return changed;
  }),[commit,readAiDrawing]);
  const eligibleAiBlock = useMemo(() => tomoAIOpen ? selectedMoveLabel(readAiMove()) : null,
    [tomoAIOpen,readAiMove]);
  const aiDocumentSession = documentStore.session;
  const ensureAiBlank=useCallback(async()=>{const session=documentStore.session;await exactV2.ensure(()=>documentStore.session===session&&exactEligible()&&!interactiveSessionRef.current);if(documentStore.session!==session)throw Error("Project changed");},[documentStore,exactV2,exactEligible]);
  const applyNativeAi=useCallback(async(id:string,source:{documentId:string;revision:number;selectionIds:string[];selectionVersion?:number;planeVersion?:number})=>{const owner=exactV2.active();if(!owner)throw Error("Native owner unavailable");const result=await owner.controller.applyTomoAi(source,id,source.selectionIds);if(result.kind!=="published")throw Error("Native edit not published");},[exactV2]);
  const readAiPlaneVersion=useCallback(()=>cplaneRef.version,[cplaneRef]);
  const nativeAiHost=useNativeTomoAIHost(isTauri,documentStore.getKernelReadProjectionV2,exactPicks,ensureAiBlank,applyNativeAi,readAiPlaneVersion);
  const floorUnderlays=useDwgFloorUnderlays(aiDocumentSession,referenceImages,()=>referenceImagesRef.current,next=>commit({referenceImages:next},false),image=>focusReferenceInView(image,false),image=>{openReferenceImages();setActiveReferenceId(image.id);});
  const nativeAiConversation=useNativeTomoAI(aiDocumentSession,nativeAiHost.host,nativeAiHost.selectedCount,nativeAiHost.message,exactV2),[lintView,setLintView]=useState<string>(),lintKey=readV2?JSON.stringify([readV2.documentId,readV2.revision]):undefined,inspectDxf=()=>{setLintView(lintKey);setSketchUpTrayOpen(false);setRightDockOpen(true);setDockTab("properties");};
  const tomoAiViewport=useMemo(()=>viewV2&&!viewV2.nativePreview&&nativeAiConversation.viewportGhost?{...viewV2,nativePreview:nativeAiConversation.viewportGhost}:viewV2,[viewV2,nativeAiConversation.viewportGhost]);
  const aiPanelGeneration = useRef({ session: aiDocumentSession, key: 0 });
  if (aiPanelGeneration.current.session !== aiDocumentSession) {
    aiPanelGeneration.current = { session: aiDocumentSession, key: aiPanelGeneration.current.key + 1 };
  }
  const aiDocumentIsCurrent = () => documentStore.session === aiDocumentSession;
  const aiExactProjectLocked = () => !!exactV2.active() || rustProjectLocked();
  const runAiCommand = (cmd: string) => {
    const allowed=()=>aiDocumentIsCurrent()&&(!aiExactProjectLocked()||cmd==="Undo");
    if (!allowed()) return false;
    void executeRaw(cmd, false, allowed);
    return true;
  };

  const startBlockGumball = useCallback((ids:string[])=>{
    // Loose-object transforms resolve IDs at release. A reopened file can
    // contain those same IDs; never authorize a drag against its new owners.
    const {session,revision}=documentStore;
    const controls=viewportInteractionGeneration();
    const sameControls=()=>isCurrentViewportGesture(controls);
    const loose=():false|undefined=>{
      if(sameControls() && documentStore.session===session && documentStore.revision===revision) return;
      log("error",lang==="zh-CN" ? "文档或操作习惯已变更，已取消操作轴变换。" : "Gumball cancelled: document or controls changed.");
      return false; // restore preview; undefined alone continues ordinary dispatch
    };
    if(!blockInstancesRef.current.length) return loose;
    const context=()=>({
      session:documentStore.session, revision:documentStore.revision,
      scene:{blocks:blocksRef.current, blockInstances:blockInstancesRef.current,
        sceneMeshes:sceneMeshesRef.current, sceneCurves:sceneCurvesRef.current},
      unavailable:new Set([...lockedMeshIdsRef.current,...hiddenMeshIdsRef.current,
        ...deletedMeshIdsRef.current,...subdCagesRef.current.keys()]),
    });
    const selection=()=>[...selectedMeshIdsRef.current,...selectedCurveIdsRef.current];
    if (![...ids,...selection()].some(id=>blockObjectMapRef.current.has(id))) return loose;
    const start=context();
    const guard=(finish?: (delta:GumballTransformDelta)=>boolean|undefined)=>{
      const guarded=guardBlockCopy(ids,start,()=>groupEditCtxRef.current?.kind==="block" ? null : {...context(),ids:selection()},finish,
        ()=>log("error",lang==="zh-CN"
          ? "关联图块只支持完整实例的平移复制。未生成副本。"
          : "Linked blocks: only complete unlocked instances can be copied here. Nothing copied."));
      return (delta:GumballTransformDelta)=>sameControls()?guarded(delta):false;
    };
    if (groupEditCtxRef.current?.kind === "block") return guard();
    // A single picked member of a split block must not fall through to the loose mesh path.
    const owners=new Set(ids.map(id=>blockObjectMapRef.current.get(id)));
    const split=start.scene.blockInstances.some(b=>owners.has(b.id) && b.objectIds.length>1);
    if (!owners.has(undefined) && !selectedCurveIdsRef.current.length && (owners.size === 1 ? split : !split) && (split || ids.length>1 || selection().length>1)) {
      return guard(beginBlockBatch(ids,start,()=>groupEditCtxRef.current?.kind==="block" ? null : { ...context(), ids:selection() },patch=>{
        commit(patch);
        lastCreatedIdsRef.current=ids;
        log("result",split ? `Gumball: transformed one block instance (${ids.length} members; Ctrl+Z to undo).`
          : `Gumball: transformed ${ids.length} block instances (Ctrl+Z to undo).`);
      },error=>log("error","Gumball: "+error)));
    }
    const id=ids[0];
    if (!id || selectedCurveIdsRef.current.length || owners.has(undefined) || (split || ids.length>1 || selection().length>1)) return guard();
    return guard(beginBlockGumball(id,start,()=>groupEditCtxRef.current?.kind==="block" ||
      selectedMeshIdsRef.current.length!==1 || selectedMeshIdsRef.current[0]!==id ||
      selectedCurveIdsRef.current.length ? null : context(),patch=>{
        commit(patch);
        lastCreatedIdsRef.current=[id];
        log("result","Gumball: transformed one block instance (Ctrl+Z to undo).");
      },error=>log("error","Gumball: "+error)));
  },[commit,log,lang,documentStore]);

  const applyGumballTransform = useCallback(
    (ids: string[], delta: GumballTransformDelta) => {
      if (exactRegistry.current) { log("error","Legacy exact solids are read-only. Use PushPull in a v2 exact document."); return; }
      const locked = new Set(lockedMeshIdsRef.current);
      const lockedCurves = new Set(lockedCurveIdsRef.current);
      const hiddenCurves = new Set(hiddenCurveIdsRef.current);
      const sources = allMeshesNow().filter((m) => ids.includes(m.id) && !locked.has(m.id) && !hiddenMeshIdsRef.current.includes(m.id));
      const curves = sceneCurvesRef.current.filter(
        (c) => ids.includes(c.id ?? "") && !lockedCurves.has(c.id ?? "") && !hiddenCurves.has(c.id ?? ""),
      );
      if (sources.length === 0 && curves.length === 0) return;
      const copy = delta.copy === true;
      const meshTransform = (m: TriMeshData) =>
        transformMeshLocal(m, {
          translate: delta.translate,
          rotateDeg: delta.rotateDeg,
          scale: delta.scale,
          scaleMatrix: delta.scaleMatrix,
          pivot: delta.pivot,
        });
      const curveOpts: CurveTransformOptions = {
        translate: delta.translate,
        rotateDeg: delta.rotateDeg,
        scale: delta.scale,
        scaleMatrix: delta.scaleMatrix,
        pivot: delta.pivot,
      };
      const baked = bakeTransformed(sources, meshTransform, copy ? "copy" : "replace");
      let nextCurves = [...sceneCurvesRef.current];
      const newCurveIds: string[] = [];
      for (const curve of curves) {
        const transformed = curveTransform(curve, curveOpts);
        transformed.layer = curve.layer || activeLayerRef.current;
        if (copy) {
          transformed.id = uid("crv");
          transformed.name = `${curve.name || "Curve"}_Copy`;
          nextCurves.push(transformed);
        } else {
          transformed.id = curve.id;
          transformed.name = curve.name;
          nextCurves = nextCurves.map((c) => (c.id === curve.id ? transformed : c));
        }
        newCurveIds.push(transformed.id as string);
      }
      const relations = stageGroupGumballRelations(groupBlock, delta, ids, sources, baked.newIds,
        curves, newCurveIds, () => uid("blk"));
      const edit = groupEditCtxRef.current;
      const geometry = {sceneMeshes: baked.sceneMeshes, sceneCurves: nextCurves};
      const blockEdit = !copy && edit?.kind === "block" ? stageBlockDefinitionEdit(
        {sceneMeshes:sceneMeshesRef.current,sceneCurves:sceneCurvesRef.current,
          blocks:blocksRef.current,blockInstances:blockInstancesRef.current},edit.instanceId,geometry,
        new Set([...locked,...lockedCurves,...hiddenCurves,...hiddenMeshIdsRef.current])) : null;
      if (!copy && edit?.kind === "block" && !blockEdit) {log("error","BlockEdit: this member edit cannot be applied to every instance.");return;}
      if (!commit({
        ...relations,...(blockEdit?.patch ?? geometry),
        subdCages: stageAffineSubDCages(subdCagesRef.current, sources, baked.newIds, curveOpts),
        hiddenMeshIds: baked.hiddenMeshIds,
        selectedMeshIds: baked.newIds, selectedCurveIds: newCurveIds,
      })) return;
      const total = sources.length + curves.length;
      lastCreatedIdsRef.current = [...baked.newIds, ...newCurveIds];
      log(
        "result",
        copy
          ? `Copied ${total} object(s) via Alt+Gumball.`
          : `Gumball ${delta.mode}: transformed ${total} object(s) (Ctrl+Z to undo).`,
      );
    },
    [allMeshesNow, bakeTransformed, commit, groupBlock, log],
  );

  const handleGumballTransform = useCallback(
    (ids: string[], delta: GumballTransformDelta) => applyGumballTransform(ids, delta),
    [applyGumballTransform],
  );

  const handleGumballTransformCurves = useCallback(
    (ids: string[], delta: GumballTransformDelta) => applyGumballTransform(ids, delta),
    [applyGumballTransform],
  );

  const handleGumballModeChange = useCallback((mode: GumballMode) => {
    setAids((prev) => ({ ...prev, gumballMode: mode, gumball: true }));
  }, []);

  /**
   * Rhino Gumball extrude dot commit. Precedence mirrors the viewport:
   * a Ctrl+Shift face sub-object pushes/pulls its face, and an explicitly
   * selected curves in Rhino create open sidewalls. Standalone surfaces use a
   * separate axis-directed lease below.
   */
  const onBeginExactExtrudeV2=useCallback((source:import("./app/exactGumballInteractionV2").ExactGumballSelectionV2,axis:[number,number,number])=>{
    const owner=exactV2.active(),lease=exactV2.current(),view=documentStore.getKernelReadProjectionV2(),snapshot=source.snapshot;
    if(!owner||!lease||!view||snapshot.view!==view||exactPicks.get()!==snapshot)return;
    const active= captureLayerCreation();
    if(active.kind==="rejected"){log("info","Extrude: "+active.reason);return;}
    const graph=view.documentGraph,layer=graph?.status==="ready"?findNativeLayerV2(graph,activeLayerRef.current)?.id:null;
    if(layer===undefined){log("info","Extrude: choose an editable native layer.");return;}
    const current=()=>active.current()&&exactPicks.get()===snapshot&&exactV2.active()===owner&&documentStore.getKernelReadProjectionV2()===view;
    const previewOwner=uid("extrude-preview");
    let peekErr:string|undefined,lastStatus:string|null=null;
    return beginExactGumballExtrudeV2({selection:source.selection,view,lease,layer,current,
      lastPeekError:()=>peekErr,onPeekStatus:m=>{if(m!==lastStatus){lastStatus=m;if(m)log("info","Extrude preview: "+m);}},
      async peek(l,command,outputs){const result=await owner.controller.peekExtrudeOutputs(l,previewOwner,outputs,command,current);
        if(result.kind!=="projection"||!current()){peekErr=result.kind==="rejected"?(result.message??result.code):result.kind==="quarantined"?"kernel quarantined":undefined;return;}
        peekErr=undefined;
        return {lease:l,bodies:result.projection.caches,curves:result.projection.curveCaches??[],points:result.projection.pointCaches??[]};},
      async execute(l,command){const retire=armExactSelectionRetention(snapshot);try{const result=await owner.controller.execute(l,command);if(result.kind!=="published")retire();return result;}catch(error){retire();throw error;}},
      mintId:()=>uid("feature"),mintObjectId:()=>crypto.randomUUID(),paint:paintBoxPreview,log},axis);
  },[exactV2,documentStore,exactPicks,captureLayerCreation,armExactSelectionRetention,paintBoxPreview,log]);

  const handleGumballExtrude = useCallback(
    (distance: number, axis: [number, number, number] = [0, 0, 1]) => {
      if (!Number.isFinite(distance) || Math.abs(distance) < 1e-4) return;
      if(exactV2.locked()){log("info","Extrude: select an editable exact curve or open planar surface.");return;}
      const sub = subObjectRef.current;
      if (sub && sub.kind === "face") {
        handleSubObjectPushPull(sub, distance, true);
        return;
      }
      const curve = singleExtrudeProfile(
        selectedCurveIdsRef.current, selectedMeshIdsRef.current, resolveSelectedCurves(),
      );
      if (curve) {
        const cap = viewportInteractionProfile() !== "rhino";
        const mesh = extrudeCurveLocal(curve, distance, cap);
        if (!mesh.positions.length) {
          log("error", rhinoOptionsRef.current.appearance.language === "zh-CN"
            ? "ExtrudeCrv：轮廓含重复点或拉伸后退化，请检查轮廓和拉伸方向。"
            : "ExtrudeCrv: repeated points or degenerate extrusion. Check the profile and direction.");
          return;
        }
        mesh.layer = curve.layer || activeLayerRef.current;
        mesh.color = MESH_COLORS["ExtrudeCrv"] ?? mesh.color;
        finishCreatedMesh(mesh, "ExtrudeCrv", undefined, undefined, "mesh-only");
        return;
      }
      log(
        "info",
        "Gumball extrude: select a curve or Ctrl+Shift+Click a face first.",
      );
    },
    [finishCreatedMesh, handleSubObjectPushPull, log, resolveSelectedCurves,exactV2],
  );

  const mmbBusyOutsidePicker = !!(activePrompt || exactPreviewActive || edgeFilter.session ||
    revolveUI.active || knifeUI.active || loft.active || matchUI.active || subDPostSelectKind || chainRef.current);
  const mmbBusy = !!interactiveSession || mmbBusyOutsidePicker;
  const contextBusyOutsideSketchFace = mmbBusyOutsidePicker || !!(pointsOn || groupEditCtx || softCreasePreview ||
    nativeSubDSelection.length || selectedAnnotationId || selectedLightId || selectedClippingSectionId ||
    layoutMode === "blueprint");
  const contextBusyOutsidePicker=contextBusyOutsideSketchFace||!!subObjectSelection;
  const contextBusy = !!interactiveSession || contextBusyOutsidePicker;
  useEffect(() => { if (contextBusy) closeViewportMenu(); }, [contextBusy, closeViewportMenu]);

  const surfaceExtrudeBusy=useRef(false);
  surfaceExtrudeBusy.current=contextBusy || !aids.gumball || clippingPlane.enabled;
  const readGumballSurface=useCallback(() => {
    if (surfaceExtrudeBusy.current || exactRegistry.current || interactiveSessionRef.current ||
        nativeSubDSelectionRef.current.length || subObjectRef.current || selectedCurveIdsRef.current.length ||
        selectedMeshIdsRef.current.length!==1 || clippingPlaneRef.current.enabled) return;
    const id=selectedMeshIdsRef.current[0]!;
    const layer=layersRef.current.find(layer=>layer.name===activeLayerRef.current);
    if (!layer || layer.layerHidden || layer.layerLocked ||
        !standaloneTargets([id],selectedMeshIdsRef.current,[id],blockObjectMapRef.current,
          historyLinksRef.current,resultRef.current?.meshes ?? [],groupsRef.current)) return;
    const source=editableFaceSource(id,readFaceDocument(id));
    if (!source || source.heatmapMeta || source.vertexColors) return;
    return source;
  }, [readFaceDocument]);
  const surfaceCandidate=readGumballSurface();
  const [certifiedSurface,setCertifiedSurface]=useState<{
    source:TriMeshData;
    normal:Pt;
    extrude:typeof extrudePlanarSurface;
  }>();
  useEffect(()=>{
    if (!surfaceCandidate) return;
    let live=true;
    void Promise.resolve().then(()=>{
      if (!live || readGumballSurface()!==surfaceCandidate) return;
      try {
        validatePlanarExtrusionSource(surfaceCandidate);
        const normal=planarMeshNormal(surfaceCandidate);
        if (normal) setCertifiedSurface({source:surfaceCandidate,normal:[normal.x,normal.y,normal.z],extrude:extrudePlanarSurface});
      } catch { /* Unverified surfaces do not get extrusion dots. */ }
    }).catch(()=>{ /* A failed ownership check exposes no authoring action. */ });
    return ()=>{live=false;};
  },[surfaceCandidate,readGumballSurface]);

  const surfaceExtrudeTicket=useRef<object | null>(null);
  const surfaceExtrude=useMemo<SurfaceExtrudeHost | null>(()=>certifiedSurface && certifiedSurface.source===surfaceCandidate ? {
    sourceId:certifiedSurface.source.id,
    normal:certifiedSurface.normal,
    begin(axis) {
      const {source,normal,extrude}=certifiedSurface;
      const magnitude=Math.hypot(...axis);
      if (readGumballSurface()!==source || !(magnitude>0 && Number.isFinite(magnitude))) return null;
      const direction:Pt=[axis[0]/magnitude,axis[1]/magnitude,axis[2]/magnitude];
      if (Math.abs(direction[0]*normal[0]+direction[1]*normal[1]+direction[2]*normal[2])<=1e-10) return null;
      const ticket=surfaceExtrudeTicket.current={};
      const {session,revision,marker}=documentStore;
      const layer=activeLayerRef.current;
      const isCurrent=()=>surfaceExtrudeTicket.current===ticket && documentStore.session===session &&
        documentStore.revision===revision && documentStore.marker===marker && activeLayerRef.current===layer &&
        readGumballSurface()===source;
      const cancel=()=>{if (surfaceExtrudeTicket.current===ticket) surfaceExtrudeTicket.current=null;};
      return {
        isCurrent,cancel,
        commit(distance) {
          if (!isCurrent() || !Number.isFinite(distance) || distance===0) {cancel();return;}
          try {
            const solid=extrude(source,distance,direction);
            if (!isCurrent()) return;
            finishCreatedMesh(solid,"ExtrudeSrf");
          } catch (error) {
            log("error","ExtrudeSrf: "+(error instanceof Error ? error.message : String(error)));
          } finally {cancel();}
        },
      };
    },
  } : null,[certifiedSurface,surfaceCandidate,documentStore,finishCreatedMesh,log,readGumballSurface]);

  // A mixed group is one click, not two selection gestures. Never commit
  // half a group when one member is unavailable.
  const handleMixedGroupPick = useCallback((id: string, mode: "replace" | "add" | "remove" | "toggle") => {
    if ((!groupsRef.current.length && !blockInstancesRef.current.length) || exactRegistry.current || interactiveSessionRef.current ||
        chainRef.current || subDPostSelectRef.current) return false;
    const next = mixedGroupPick({
      id, mode, groups: groupsRef.current, instances: blockInstancesRef.current, edit: groupEditCtxRef.current,
      meshes: allMeshesNow(), curves: sceneCurvesRef.current, layers: layersRef.current,
      blocked: [...hiddenMeshIdsRef.current, ...lockedMeshIdsRef.current, ...deletedMeshIdsRef.current,
        ...hiddenCurveIdsRef.current, ...lockedCurveIdsRef.current],
      selectedMeshIds: selectedMeshIdsRef.current, selectedCurveIds: selectedCurveIdsRef.current,
    });
    if (!next) return false;
    if (next.blocked) return true;
    blueprintFocusRef.current = false;
    if (mode !== "remove") releaseComponentPick();
    selectedMeshIdsRef.current = next.selectedMeshIds;
    selectedCurveIdsRef.current = next.selectedCurveIds;
    setSelectedMeshIds(next.selectedMeshIds);
    setSelectedCurveIds(next.selectedCurveIds);
    return true;
  }, [allMeshesNow, releaseComponentPick]);

  const handleOpenMmb = useCallback((pos: { x: number; y: number }) => {
    if (mmbBusy || interactiveSessionRef.current || chainRef.current || subDPostSelectRef.current) return;
    setMmbPosition(pos);
    setMmbOpen(true);
  }, [mmbBusy]);

  const closeMmb = useCallback(() => {
    setMmbOpen(false);
    setMmbPinned(false);
  }, []);

  /* ---------------- Rhino 9 `NamedView` camera bookmarks ---------------- */
  const persistNamedViews = useCallback((next: NamedViewBookmark[]) => {
    namedViewsRef.current=next; setNamedViews(next);
    saveNamedViewsToStorage(NAMED_VIEWS_STORAGE_KEY, next);
  }, []);

  /* Keep the ref mirror in sync for the one-shot keyboard/command closures. */
  useEffect(() => {
    namedViewsOpenRef.current = namedViewsOpen;
  }, [namedViewsOpen]);
  useEffect(() => {
    namedViewsRef.current = namedViews;
  }, [namedViews]);

  const closeNamedViews = useCallback(() => {
    namedViewsOpenRef.current = false;
    setNamedViewsOpen(false);
  }, []);

  const exactClipPortsRef = useRef<ExactClipboardPortsV2>(null!); exactClipPortsRef.current = { exactPicks: exactPicks.get, viewV2: () => viewV2, readView: () => documentStore.getKernelReadProjectionV2(), lease: () => exactV2.current(), execute: (l, c) => exactV2.active()?.controller.execute(l, c) ?? Promise.resolve({ kind: "rejected", code: "ownerUnavailable" }), log }; const exactClipboardRef = useRef<ReturnType<typeof createExactClipboardV2> | null>(null); const exactClipboard = (exactClipboardRef.current ??= createExactClipboardV2(() => exactClipPortsRef.current)); const { offsetCopySelection, copySelectionToClipboard, stageCutClipboard, pasteClipboard,hasAnnotationClipboard } = useObjectClipboard({
    documentStore, isExactDocument: () => Boolean(exactV2.active() || documentStore.hasKernelReadBindingV2() || documentStore.hasKernelHistoryAuthority()), groupBlock, exactClipboard,annotationsRef,selectedAnnotationIdRef,selectAnnotation:setSelectedAnnotationId,sceneMeshesRef, sceneCurvesRef, archPropsMapRef, activeLayerRef, hiddenMeshIdsRef,
    selectedMeshIdsRef, lastCreatedIdsRef, subdCagesRef, resolveSelected, resolveSelectedCurves,
    refuseRectangleLegacyEdit, bakeTransformed, commit, uniqueCurveName, uniqueMeshName, log,
  });

  const focusCommandBar = useCallback((seed: string) => { lineStartGate.reset();
    // Complete the first-key handoff before the next physical key arrives.
    flushSync(() => setFocusRequest((prev) => ({ seq: (prev?.seq ?? 0) + 1, seedText: seed })));
  }, [lineStartGate]);
  const cancelInteractiveStep = useCallback(() => {
    const interactive=interactiveSessionRef.current;
    if (interactive?.exactPencilReset) {
      if (interactive.exactPencilReset()) return;
      cancelInteractiveSession(rhinoOptionsRef.current.appearance.language==="zh-CN"
        ? "SuperLine：已返回选择。" : "SuperLine: returned to Select.",true);
    } else escapeInteractiveSession();
  },[cancelInteractiveSession,escapeInteractiveSession]);

  const handleEscape = useCallback(() => {
    exactV2.cancelDeferredHistory();primitiveGate.reset();
    const hadExact=!!exactPicks.get().view;
    lineStartGate.reset(); if(solidTool.cancel()||featurePicker.cancel()||exactSurface.cancel()||exactCurveEdit.cancel())return;
    if(sketchUpObjectPaintLease.current){stopSketchUpObjectPaint();return;}
    if (sketchUpMaterialPickLease.current) {stopSketchUpMaterialPick();return;}
    cancelPendingExplicitEdits();
    coldIntent.current = { stopped: false };
    if(exactPreviewCancel()) return;
    if (finishChain("cancel")) return;
    if (interactiveSessionRef.current?.componentTransform) {
      cancelInteractiveSession();
      return;
    }
    if (subDPostSelectRef.current || nativeSubDSelectionRef.current.length) {
      stopSubDPostSelect();syncNativeSubDSelection([]);return;
    }
    if (interactiveSessionRef.current) {
      cancelInteractiveStep();
      return;
    }
    if (activePrompt) {
      cancelPrompt();
      return;
    }
    if (mmbOpen) {
      closeMmb();
      return;
    }
    if(dimensionSettingsOpen){setDimensionSettingsOpen(false);return;}
    if (layoutOpen) {
      setLayoutOpen(false);
      return;
    }
    if (shortcutsOpen) {
      setShortcutsOpen(false);
      return;
    }
    if (namedViewsOpen) {
      setNamedViewsOpen(false);
      return;
    }

    if (hadExact || subObjectRef.current || physicalEdgeRef.current.length) {
      clearExactSelectionV2();
      handleClearSubObject();
      return;
    }
    if (exitExactGroup()) return;
    if (groupEditCtxRef.current) {
      handleExitGroupEdit();
      return;
    }
    selectedMeshIdsRef.current = [];
    setSelectedMeshIds([]);
    selectedCurveIdsRef.current = [];
    setSelectedCurveIds([]);
    setSelectedLightId(null);
    setSelectedAnnotationId(null);
    setSelectedClippingSectionId(null);
  }, [activePrompt, solidTool.cancel, cancelPendingExplicitEdits, exitExactGroup,cancelInteractiveSession, cancelInteractiveStep, cancelPrompt, closeMmb, exactPicks, clearExactSelectionV2, exactV2, featurePicker, exactSurface, exactCurveEdit, lineStartGate, primitiveGate, layoutOpen, dimensionSettingsOpen,mmbOpen, namedViewsOpen, optionsOpen, shortcutsOpen, finishChain, stopSubDPostSelect, syncNativeSubDSelection, handleClearSubObject, handleExitGroupEdit, stopSketchUpMaterialPick, stopSketchUpObjectPaint]);

  const handleDeleteSmart = useCallback(() => {
    if(interactiveSessionRef.current?.commandName==="ComponentInsert"){
      cancelInteractiveSession();
      return;
    }
    const chain=chainRef.current;
    if(chain && "accept" in chain){
      if(chain.items!==nativeSubDSelectionRef.current || liveChainCage(chain.id)!==chain.cage) { finishChain("cancel"); return; }
      chain.back();
      syncNativeSubDSelection(chain.items);
      log("info",chain.prompt);
      return;
    }
    if (blueprintFocusRef.current && selectedNodeId) {
      pushHistory();
      const g = graphRef.current;
      const next: BlueprintGraph = {
        ...g,
        nodes: g.nodes.filter((n) => n.id !== selectedNodeId),
        wires: g.wires.filter((w) => w.from_node !== selectedNodeId && w.to_node !== selectedNodeId),
      };
      changeGraph(next);
      setSelectedNodeId(null);
      log("result", `Deleted Blueprint node ${selectedNodeId}.`);
      return;
    }
    void executeRaw("Delete");
  }, [changeGraph, executeRaw, log, pushHistory, selectedNodeId, syncNativeSubDSelection, liveChainCage, finishChain]);

  /* Keep the one-shot keyboard listener pointed at the latest closures. */
  actionsRef.current = {
    undo: doUndo,
    redo: doRedo,
    executeRaw,
    repeatLast: () => {
      if (interactiveSession) {
        if (interactiveSession.canFinishWithEnter || shouldCommitDefaultOnEmptyEnter(interactiveSession)) finishInteractive();
      } else if (activePrompt) acceptPrompt();
      else repeatLast();
    },
    acceptPrompt,
    cancelPrompt,
    escape: handleEscape,
    deleteSmart: handleDeleteSmart,
    focusCommand: focusCommandBar,
    copySelection: copySelectionToClipboard,
    pasteClipboard,
    duplicateSelection: () => offsetCopySelection([10, 0, 0], "Duplicate"),
  };

  const sketchKeysBusy = useRef(false);
  const sketchPanelsBusy = !!(cadImportModalState || viewportMenu || mmbOpen || optionsOpen || shortcutsOpen ||
    namedViewsOpen || layoutOpen || dimensionSettingsOpen || pluginManagerOpen || tomoAIOpen || kineticOpen || referencesOpen ||
    selectionFilterOpen || sunStudyOpen || transientMesh);
  sketchKeysBusy.current = contextBusy || sketchPanelsBusy;

  const sketchPullViewport = useRef<((options?:ExactPushPullOptionsV2) => boolean) | null>(null);
  const bindSketchPullViewport = useCallback((start: ((options?:ExactPushPullOptionsV2) => boolean) | null) => {
    sketchPullViewport.current = start;
  }, []);
  const startSketchPullFromToolbar = useCallback(() => { viewportPaneRef.current?.querySelector<HTMLCanvasElement>("canvas[data-model-viewport=true]")?.focus({preventScroll:true}); return sketchPullViewport.current?.(); }, []);

  const regionPilot=devRectangleRegions;
  // The same user gesture can enable the pilot and target an authored face.
  // Keep both adapters available on the first paint, without a chunk-readiness gap.
  const regionsStillEnabled=()=>devRectangleRegions;
  const sketchRectangleEditable=(source:TriMeshData)=>{
    const layer=layersRef.current.find(l=>l.name===source.layer);
    return Boolean(layer && !layer.layerHidden && !layer.layerLocked && !hiddenMeshIdsRef.current.includes(source.id) &&
      !lockedMeshIdsRef.current.includes(source.id) && !groupsRef.current.some(group=>group.ids.includes(source.id)) &&
      !blockObjectMapRef.current.has(source.id) && !subdCagesRef.current.has(source.id) && !groupEditCtxRef.current);
  };
  const rectangleProject=(sceneMeshes:TriMeshData[])=>readCurrentSaveProject({...documentStore.getSnapshot(),sceneMeshes},
    graphRef.current.name?.trim() || projectNameRef.current || "Untitled");
  makeDividerEditor.current=regionPilot ? lease=>createSketchRectangleDividerEditor({store:documentStore,
    viewLease:()=>regionsStillEnabled()&&viewportInteractionProfile()==="sketchup"&&viewportLayoutRef.current==="single"&&cameraPresetRef.current==="perspective"&&
      !clippingPlaneRef.current.enabled&&!clippingSectionsRef.current.some(s=>s.enabled) ? lease() : undefined,
    editable:sketchRectangleEditable,allocateId:()=>uid("rect"),project:rectangleProject,capture:takeSnapshot,publish:publishPatch,
  }) : undefined;
  rectangleRegionStoreRef.current=regionPilot ? createSketchRectangleRegionStore({
    store:documentStore,enabled:()=>regionsStillEnabled()&&viewportInteractionProfile()==="sketchup",
    editable:sketchRectangleEditable,allocateId:()=>uid("rect"),
    project:rectangleProject,
    capture:takeSnapshot,publish:publishPatch,
  }):null;
  // P and its toolbar button share one viewport picker.
  const sketchPull: SketchPullHost = {
    registryScope:()=>exactV2.locked()?"exclusive":exactRegistry.current?.scope, beginV2:ready=>ready&&!!readV2?.caches.length&&!sketchKeysBusy.current&&!interactiveSessionRef.current&&!groupEditCtxRef.current&&!exactGroupEdit&&!!exactV2.active()?.controller.canSave(),
    hitOwner:source=>sketchPullOwner(exactRegistry.current,sceneMeshesRef.current,source), exactV2Target:onBeginExactSketchPullV2,
    beginExact() {
      log("info",lang==="zh-CN"?"旧版精确实体只读。请在 v2 精确文档使用推拉。":"Legacy exact solids are read-only. Use Push/Pull in a v2 exact document.");
      return false;
    },
    ...(regionPilot ? {
      allowOffset:()=>Boolean(devRectangleRegions&&rectangleRegionStoreRef.current && !interactiveSessionRef.current &&
        !sketchKeysBusy.current && !exactRegistry.current && !documentStore.getSnapshot().cadLineReferences.length),
      rectangleRim(source:TriMeshData) {
        if(!regionsStillEnabled())return;
        const scene=documentStore.getSnapshot();
        if(!scene.sceneMeshes.includes(source)||!sketchRectangleEditable(source)||scene.exactRegistry||scene.cadLineReferences.length)return;
        const owner=scene.sketchRectangleOwners.find(o=>o.meshId===source.id);
        if(owner)return !owner.inset&&!owner.lift&&!owner.divider ? owner.outer.boundary : undefined;
        return documentStore.authoredRectangle(source)?.owner.outer.boundary;
      },
      rectangleRegion:createSketchRectanglePicker({
        supported:source=>regionsStillEnabled()&&(devRectangleRegions||!documentStore.getSnapshot().sketchRectangleOwners.find(o=>o.meshId===source.id)?.inset),
        adapter:()=>rectangleRegionStoreRef.current,divider:lease=>makeDividerEditor.current?.(lease),store:documentStore,profile:viewportInteractionProfile,
        busy:()=>Boolean(sketchKeysBusy.current||interactiveSessionRef.current||wallToolBusy.current),
        editable:sketchRectangleEditable,capture:takeSnapshot,publish:publishPatch,
      }),
    } : {}),
    begin(viewReady) {
      const active=interactiveSessionRef.current;
      const pencilReady=canSketchPullReplace(active);
      if (pencilReady ? contextBusyOutsidePicker || sketchPanelsBusy : sketchKeysBusy.current || active) return;
      if (!viewReady) {
        log("info", lang === "zh-CN" ? "推拉请切换至未裁切的单透视视图。" : "Use an unclipped single Perspective view for Push/Pull.");
        return;
      }
      if (exactRegistry.current && exactRegistry.current.scope!=="mixed") return;
      if (pencilReady) cancelInteractiveSession();
      return armSketchPushPull(() => ({
        profile: viewportInteractionProfile(), session: documentStore.session, revision: documentStore.revision,
        registry: exactRegistry.current, mode: rhinoOptionsRef.current.modelingAids.pushPullMode,
        isOrdinary:source=>sketchPullOwner(exactRegistry.current,sceneMeshesRef.current,source)==="ordinary",
        face: subObjectRef.current, pick: pickedFace.current,
        busy: !!(interactiveSessionRef.current || groupEditCtxRef.current || wallToolBusy.current),
      }), commitFaceEdit);
    },
    select(face, source) {
      if (sketchPullOwner(exactRegistry.current,sceneMeshesRef.current,source)!=="ordinary" ||
          groupsRef.current.some(g => g.ids.includes(source.id)) ||
          editableFaceSource(source.id, readFaceDocument(source.id)) !== source) return false;
      selectComponents([], face);
      return true;
    },
    clear(face) { if (subObjectRef.current === face) handleClearSubObject(); },
  };

  const [showRhinoCameraGuide,setShowRhinoCameraGuide]=useState(false),[focalLengthMm,setFocalLengthMm]=useState<number|null>(null);
  const [commandHistoryExpanded, setCommandHistoryExpanded]=useState(false);
  const toggleCommandHistory=useCallback(()=>setCommandHistoryExpanded(old=>!old),[]);
  const cameraActionRef=useRef<ViewportCameraActionPort|null>(null);
  const cameraShortcut:ViewportCameraActionPort=action=>cameraActionRef.current?.(action)??false;
  const viewportDirectionLockRef=useRef<(() => boolean)|null>(null);
  const viewportDirectionLock=useCallback(()=>viewportDirectionLockRef.current?.()??false,[]);
  const keyboardBlueprintPane=useCallback(()=>blueprintPaneRef.current,[]);
  useGlobalKeyboard({
    actionsRef, optionsOpen, blueprintPane:keyboardBlueprintPane, documentStore, layoutModeRef, rhinoOptionsRef, clipboardRef, hasExactClipboard: () => hasAnnotationClipboard()||exactClipboard.hasContent(), isExactDocument: () => Boolean(exactV2.active() || documentStore.hasKernelReadBindingV2() || documentStore.hasKernelHistoryAuthority()), hasExactSubD: () => !!readV2?.caches.some(c => c.bodyClass === "subd"),
    subdCagesRef, sketchKeysBusy, interactiveSessionRef, viewportProfile:viewportInteractionProfile,
    cancelInteractiveSession, exactPreviewCancel, log, nativeDesktop:isTauri,
    viewportCameraAction:cameraShortcut, viewportDirectionLock,
    openSketchUpMaterials:()=>showSketchUpTraySection("materials"),
    toggleSketchUpXRay:()=>{if(displayModeRef.current==="xray")setDisplayMode(lastNonXRayModeRef.current);else{lastNonXRayModeRef.current=displayModeRef.current;setDisplayMode("xray");}},
    rhinoDisplayShortcut:mode=>{setDisplayMode(mode);return true;},
    rhinoEditShortcut:command=>{runCommand(command);return true;},
    rhinoPlatformShortcut:id=>runRhinoPlatformShortcut(id,{
      history:toggleCommandHistory, properties:openPanel("properties"), hidePoints:()=>setPointsOn(false),
      pointsSelection:()=>{
        if(rustProjectLocked()||exactPicks.get().body||exactPicks.get().curve)return "exact";
        const curves=selectedCurveIdsRef.current, meshes=selectedMeshIdsRef.current;
        if(!curves.length&&!meshes.length)return "none";
        return curves.every(id=>!hiddenCurveIdsRef.current.includes(id)&&!lockedCurveIdsRef.current.includes(id)&&
          sceneCurvesRef.current.some(curve=>curve.id===id))&&
          meshes.every(id=>subdCagesRef.current.has(id)&&!hiddenMeshIdsRef.current.includes(id)&&
            !lockedMeshIdsRef.current.includes(id)&&!deletedMeshIdsRef.current.includes(id)) ? "eligible" : "none";
      },
      toggleAid:key=>{ if(key==="showGrid") void actionsRef.current.executeRaw("Grid"); else toggleAid(key); },
      execute:command=>void actionsRef.current.executeRaw(command),
      camera:cameraShortcut, cameraToggle:()=>{
        if(viewportLayoutRef.current!=="4view")return false;
        setShowRhinoCameraGuide(old=>!old);return true;
      }, notice:message=>log("info",message), zh:lang==="zh-CN",
    }),
  });

  /* ---------------- derived render data ---------------- */
  const publishedBlueprintPreview = graphRef.currentEvaluation?.result ?? null;
  const blueprintPreviewSources = useMemo(() => blueprintMovePreviewNodesV2(result,publishedBlueprintPreview), [result,publishedBlueprintPreview]);
  const viewportBlueprintResult = useMemo(() => accentBlueprintPreview(result,blueprintPreviewSources,selectedNodeId),
    [result,blueprintPreviewSources,selectedNodeId]);
  const allMeshesRender = useMemo(() => {
    const deleted = new Set(deletedMeshIds);
    return [...(result?.meshes ?? []), ...sceneMeshes].filter(m => !deleted.has(m.id));
  }, [result,sceneMeshes,deletedMeshIds]);

  /* Q-22B: meshes dimmed while a group/block edit is active. */
  const layoutGeometry = useMemo(() => {
    if (!layoutOpen) return null;
    if (readV2) {
      const projected = exactLayoutGeometryV2(readV2, hiddenMeshIds, hiddenCurveIds);
      return { meshes: projected.meshes, curves: projected.curves };
    }
    return draftingVisibleGeometry(result?.exactBlueprint?sceneMeshes:allMeshesRender, sceneCurves, layers, hiddenMeshIds, hiddenCurveIds);
  }, [layoutOpen, readV2, result, sceneMeshes, allMeshesRender, sceneCurves, layers, hiddenMeshIds, hiddenCurveIds]);

  const dimmedMeshIds = useMemo(
    () => exactGroupEdit ? allMeshesRender.map((m) => m.id) : computeDimmedIdsForEditMode(allMeshesRender.map((m) => m.id), groupEditCtx),
    [allMeshesRender, groupEditCtx, exactGroupEdit],
  );
  const dimmedCurveIds = useMemo(
    () => exactGroupEdit ? sceneCurves.flatMap((c) => c.id ? [c.id] : []) : computeDimmedIdsForEditMode(sceneCurves.flatMap((c) => c.id ? [c.id] : []), groupEditCtx),
    [sceneCurves, groupEditCtx, exactGroupEdit],
  );
  const exactEditIsolationV2 = useMemo(() => exactGroupEdit ? { entityIds: exactGroupEdit.activeEntityIds, instanceIds: exactGroupEdit.activeInstanceIds } : groupEditCtx ? { entityIds: new Set<string>(), instanceIds: new Set<string>() } : undefined, [exactGroupEdit, groupEditCtx]);
  const editingGroupLabel = labelForEditContext(groupEditCtx) ?? exactGroupEdit?.breadcrumb ?? null;
  const exitAnyGroupEdit = useCallback(() => { if (exactGroupEdit) exitExactGroup(); else handleExitGroupEdit(); }, [exactGroupEdit, exitExactGroup, handleExitGroupEdit]);

  /* Wave L: SubD cage vertices for the PointsOn overlay. Cage edits always
     replace the scene mesh, so `sceneMeshes` is the invalidation tick. */
  const subdControlPoints = useMemo<Record<string, [number, number, number][]>>(
    () =>
      Object.fromEntries(
        [...subdCagesRef.current.entries()].map(
          ([id, cage]): [string, [number, number, number][]] => [
            id,
            cage.vertices.map((v) => [v[0], v[1], v[2]] as [number, number, number]),
          ],
        ),
      ),
    [sceneMeshes],
  );

  /* Modeling aids with the live Osnap filter set merged in (single source of
     truth lives in `osnapFilters` state above). */
  const aidsWithOsnap = useMemo<ModelState>(
    () => ({ ...aids, osnapFilters }),
    [aids, osnapFilters],
  );

  const pickingGuard=!!chainRef.current && "accept" in chainRef.current;
  const viewportAids = useMemo(
    () => pickingGuard || sketchUpObjectPainting || edgeFilter.session || revolveUI.active || knifeUI.active || loft.active || matchUI.active ? { ...aidsWithOsnap, gumball: false } : aidsWithOsnap,
    [pickingGuard, sketchUpObjectPainting, edgeFilter.session, revolveUI.active, knifeUI.active, loft.active, matchUI.active, aidsWithOsnap],
  );

  // Only the ordinary scene may authorize a Cut. Never infer targets
  // from the viewport's post-filtered display meshes or another preview.
  const interactionProfile = useViewportInteractionProfile();
  const uiScale = useWorkspaceUiScale(interactionProfile);
  const rhinoChrome = interactionProfile !== "sketchup", dockWidths = useRhinoDockWidths(uiScale, rhinoChrome);
  const blueprintPreviewIds = useMemo(() => new Set(blueprintPreviewSources.keys()), [blueprintPreviewSources]);
  const blueprintPreviewPick = !inRender && rhinoChrome && layoutMode === "split" && blueprintPreviewIds.size
    ? {ids:blueprintPreviewIds,pick:blueprintMove.control.pick} : undefined;
  useLayoutEffect(()=>{
    const current=localComponentPlacement.current;
    if(!current)return;
    if(interactiveSessionRef.current!==current.mode){
      current.lease.cancel();
      localComponentPlacement.current=null;
    }else if(!current.lease.matches(readLocalComponentWorkspace())){
      cancelInteractiveSession(lang==="zh-CN"?"放置已取消：工程或图层发生变化。":"Placement canceled: project or layer changed.");
    }
  },[activeLayer,cancelInteractiveSession,clippingPlane,clippingSections,documentStore.session,documentStore.revision,groupEditCtx,interactionProfile,
    interactiveSession,lang,readLocalComponentWorkspace]);
  useLayoutEffect(()=>{
    if (interactionProfile!=="sketchup" || !sketchUpTrayOpen) stopSketchUpMaterialPick();
  },[interactionProfile,sketchUpTrayOpen,stopSketchUpMaterialPick]);
  const sketchUpTrayVisible=interactionProfile==="sketchup" && layoutMode!=="blueprint" && sketchUpTrayOpen;
  // Keep the real inspector slot (rail or dock) at its usual width under
  // an unpinned overlay. Visibility removes its controls, not its layout.
  const sketchUpTrayFloating=sketchUpTrayVisible && !sketchUpTrayPinned;
  useLayoutEffect(()=>{
    const lease=sketchUpObjectPaintLease.current;
    if(lease&&(!sketchUpTrayVisible || sketchUpTrayClosedSections.includes("materials") ||
        !sketchUpTrayOpenSections.materials || !canSketchUpObjectPaint() ||
        lease.session!==documentStore.session || lease.revision!==documentStore.revision))stopSketchUpObjectPaint();
  },[canSketchUpObjectPaint,displayMode,clippingPlane,clippingSections,groupEditCtx,interactiveSession,documentStore.session,
    documentStore.revision,sketchUpTrayVisible,sketchUpTrayClosedSections,sketchUpTrayOpenSections,stopSketchUpObjectPaint]);
  const openSketchUpLegacyDock=(tab:"properties")=>{
    setSketchUpTrayOpen(false);
    setDockTab(tab);
    setRightDockOpen(true);
  };
  const sketchUpMaterialPanelVisible=sketchUpTrayVisible && sketchUpTrayOpenSections.materials &&
    !sketchUpTrayClosedSections.includes("materials");
  const nativeMaterials=useNativeMaterials({view:documentStore.getKernelReadProjectionV2,
    owner:()=>exactV2.active()?.controller,session:()=>documentStore.session},exactPicks,
    sketchUpMaterialPanelVisible||dockTab==="materials",interactionProfile==="sketchup",lang==="zh-CN",m=>log("error",m));
  const nativePalette=!!readV2?.caches.length&&!selectedMeshIdsRef.current.length;
  const curveLayerPalette=dockTab==="materials"&&rhinoChrome&&!nativePalette?curveLayerMaterialRoute(readV2,documentStore.getKernelReadProjectionV2,
    exactV2.active,()=>!!(selectedMeshIdsRef.current.length||selectedCurveIdsRef.current.length)):undefined;
  const sketchUpMaterialView=useSketchUpMaterialView({
    visible:sketchUpMaterialPanelVisible,
    ids:sketchUpMaterialPanelVisible ? currentSketchUpMaterialIds() : NO_SKETCHUP_MATERIAL_IDS,
    zh:lang==="zh-CN",
    ordinaryOwners:!blockInstancesRef.current.length && !subdCagesRef.current.size && !historyLinksRef.current.size,
    session:documentStore.session,revision:documentStore.revision,
    scene:sceneMeshesRef.current,arch:archPropsMapRef.current,layers:layersRef.current,
    hidden:hiddenMeshIdsRef.current,locked:lockedMeshIdsRef.current,deleted:deletedMeshIdsRef.current,
    readScope:readSketchUpMaterialScope,
  });
  const sketchUpTrayLabel=lang==="zh-CN" ? "打开默认面板" : "Open Default Tray";
  useLayoutEffect(()=>subscribeViewportInteractionTransition(()=>{
    retireWorkspaceInteractionDraft({picker:interactiveSessionRef.current,painting:!!sketchUpObjectPaintLease.current,
      sampling:!!sketchUpMaterialPickLease.current},{
      picker:()=>cancelInteractiveSession(lang==="zh-CN"?"操作习惯已切换，待拾取工具已取消。":"Controls changed. Pending tool canceled.",true),
      painting:stopSketchUpObjectPaint,sampling:stopSketchUpMaterialPick,
    });
    if(chainRef.current) finishChain("cancel");
    if(subDPostSelectRef.current) stopSubDPostSelect();
    closeViewportMenu();
    // Keep existing contexts open. In particular, a child selected within an
    // edit may never become a loose selection because controls changed twice.
    if(groupEditCtxRef.current)sketchupGroupEdit.current=true;
  }),[cancelInteractiveSession,closeViewportMenu,finishChain,lang,stopSketchUpMaterialPick,stopSketchUpObjectPaint,stopSubDPostSelect]);
  useLayoutEffect(() => {
    // Changing navigation in Options does not end an edit or convert a
    // child pick into a top-level selection. Once a context uses SketchUp,
    // it keeps the same safe exit rule until closed.
    if (!groupEditCtx) sketchupGroupEdit.current = false;
    else if (interactionProfile === "sketchup") sketchupGroupEdit.current = true;
  }, [groupEditCtx, interactionProfile]);

  const contextSelection = () => ({ meshIds: selectedMeshIdsRef.current, curveIds: selectedCurveIdsRef.current });
  const hasExactSelection = () => {
    const ep = exactPicks.get();
    return !!(ep.body || ep.curve || ep.subObjects?.length ||
      (ep.group && (ep.group.bodies.length || ep.group.curves.length || (ep.group.points?.length ?? 0))));
  };
  function openViewportMenu(position: ViewportContextPosition, hit?: FrontHit) {
    if (contextBusy || interactiveSessionRef.current || chainRef.current || subDPostSelectRef.current) return;
    if (interactionProfile !== "sketchup") return setViewportMenu(position);
    if (!hit || hit.kind === "blocked") return;
    let plan: ContextPlan = { kind: "view" };
    if (hit.kind === "exact") {
      if (!hasExactSelection()) return;
      plan = { kind: "exact" };
    } else if (hit.kind === "picked") {
      const ids = expandSelectionForGroupsAndBlocks([hit.id], groupsRef.current, blockInstancesRef.current, null);
      const meshes = new Set(allMeshesNow().map(m => m.id));
      const curves = new Set(sceneCurvesRef.current.map(c => c.id));
      const meshIds: string[] = [], curveIds: string[] = [];
      for (const id of ids) {
        // Avoid partial group selection, duplicate namespaces and stale render IDs.
        if (meshes.has(id) === curves.has(id)) return;
        if (meshes.has(id)) {
          if (hiddenMeshIdsRef.current.includes(id) || lockedMeshIdsRef.current.includes(id)) return;
          meshIds.push(id);
        } else {
          if (hiddenCurveIdsRef.current.includes(id) || lockedCurveIdsRef.current.includes(id)) return;
          curveIds.push(id);
        }
      }
      plan = planContextTarget({ ...hit, owner: { meshIds, curveIds } }, contextSelection());
      if (plan.kind !== "picked") return;
      if (plan.action === "replace") {
        blueprintFocusRef.current = false;
        selectedMeshIdsRef.current = meshIds;
        selectedCurveIdsRef.current = curveIds;
        setSelectedMeshIds(meshIds);
        setSelectedCurveIds(curveIds);
      }
    }
    setViewportMenu({ ...position, context: { plan, session: documentStore.session, revision: documentStore.revision } });
  }
  const cutPreference = useWallCutPreference();
  const cutBusy = useRef(false);
  cutBusy.current = !!(wallToolBusy.current || transientMesh || edgeFilter.session || clippingPlane.enabled ||
    !viewportAids.gumball || cameraPreset !== "perspective" || viewportLayout !== "single" || turntable || pointsOn);
  const wallCut = useMemo(() => cutPreference.enabled && !exactPreviewActive &&
      !cutBusy.current && selectedCurveIds.length === 1 && !selectedMeshIds.length
    ? prepareCut({read:readWall, busy:()=>cutBusy.current || wallCutPreference() !== cutPreference,commit,zh:lang==="zh-CN"},log) : undefined,
    [cutPreference,prepareCut,readWall,commit,lang,log,exactPreviewActive,cutBusy.current,selectedCurveIds,selectedMeshIds,
      sceneCurves,sceneMeshes,layers,groups,blockInstancesRef.current,result,lockedMeshIds,hiddenMeshIds,lockedCurveIds,hiddenCurveIds,documentStore.revision,documentStore.marker]);

  /* Live rubber-band preview for the active interactive session. */
  const rawSurfaceDrawing=activePrompt?.surfaceDrawing;
  const surfaceDrawing=rawSurfaceDrawing?.current()?rawSurfaceDrawing:undefined;
  useLayoutEffect(()=>{
    const protectedPick=interactiveSessionRef.current?.protectedObjectPick;
    if(protectedPick&&!protectedPick.current())cancelInteractiveSession("Object selection expired. No state changed.",true);
  },[interactiveSession,documentStore.session,documentStore.revision,cancelInteractiveSession,groupEditCtx,clippingPlane]);
  const viewportSession=interactiveSession??surfaceDrawing?.session;
  const layerDraftCurrent=useSyncExternalStore(exactPicks.subscribe,()=>exactPointDraftPreviewCurrentV2(viewportSession));
  const cachedInteractivePreview=useMemo(()=>{
    if(!viewportSession)return null; if(viewportSession.protectedObjectPick)return viewportSession.protectedObjectPick.preview(); if(viewportSession.exactCurveConstruction)return viewportSession.exactCurveConstruction.preview(hoverPoint); if(viewportSession.commandName==="ExtrudeContour")return exactContour.preview;
    if(viewportSession.commandName==="ComponentInsert"){
      const pending=localComponentPlacement.current;
      if(pending?.mode!==viewportSession || !pending.lease.matches(readLocalComponentWorkspace()))return null;
      return {curves:[],meshes:[],markers:[hoverPoint],guideLines:pending.lease.guides(hoverPoint),
        dimensionLabel:pending.lease.label,dimensionAnchor:hoverPoint};
    }
    if(surfaceDrawing?.session!==viewportSession)
      return computeInteractivePreview(viewportSession,hoverPoint,allMeshesRender,sceneCurves,rhinoOptions.units);
    const constraint=viewportSession.pickConstraint;
    if(constraint.kind!=="surface-distance")return null;
    const distance=surfaceDrawing.height(hoverPoint);
    if(!Number.isFinite(distance)||Math.abs(distance)<1e-7)return null;
    const {rim}=surfaceDrawing, {axis,basePoint}=constraint;
    const top=rim.map(p=>p.map((x,i)=>x+distance*axis[i]!) as Pt);
    if(top.some(p=>!p.every(Number.isFinite)))return null;
    const guideLines=top.flatMap((p,i)=>[{from:rim[i]!,to:p},{from:p,to:top[(i+1)%top.length]!}]);
    return {curves:[],meshes:[],markers:[],guideLines,
      dimensionLabel:formatMeasurement(distance,1,rhinoOptions.units),dimensionAnchor:hoverPoint};
  },[viewportSession,surfaceDrawing,hoverPoint,allMeshesRender,sceneCurves,rhinoOptions.units,readLocalComponentWorkspace,exactContour.preview]);

  const interactivePreview=blueprintMove.preview??(layerDraftCurrent?cachedInteractivePreview:null);

  /* ---------------- draggable split pane (Rhino viewport | UE-GH) ---------------- */
  const viewportPaneRef = useRef<HTMLElement | null>(null);
  const blueprintPaneRef = useRef<HTMLElement | null>(null);
  const splitDragRef=useRef<(WorkspaceSplitterPress&{splitter:HTMLDivElement})|null>(null);
  const clearWorkspaceSplitter=useCallback(()=>{
    const drag=splitDragRef.current;
    if(!drag)return null;
    splitDragRef.current=null;
    drag.splitter.classList.remove("is-dragging");
    document.body.classList.remove("split-dragging");
    try{drag.splitter.releasePointerCapture(drag.pointerId);}catch{/* already released */}
    return drag;
  },[]);
  useLayoutEffect(()=>{
    if(!workspaceLayoutLink)return;
    const stop=subscribeViewportInteractionTransition(({after})=>{
      const current=readWorkspaceLayout();
      const drag=clearWorkspaceSplitter();
      const committed=drag?{...current,ratio:drag.initialRatio}:current;
      showWorkspaceLayout(workspaceLayoutLink.activate(after,committed));
    });
    return ()=>{stop();clearWorkspaceSplitter();};
  },[clearWorkspaceSplitter,readWorkspaceLayout,showWorkspaceLayout,workspaceLayoutLink]);
  useLayoutEffect(()=>{
    if(!workspaceLayoutLink||layoutMode==="split")return;
    // Automatic (Open/import/reference/etc.) layout changes can remove the
    // splitter. Discard its unfinished preview, but do not store either change.
    const drag=clearWorkspaceSplitter();
    if(drag)showWorkspaceLayout({...readWorkspaceLayout(),ratio:drag.initialRatio});
  },[clearWorkspaceSplitter,layoutMode,readWorkspaceLayout,showWorkspaceLayout,workspaceLayoutLink]);

  const handleSplitPointerDown = (e: ReactPointerEvent<HTMLDivElement>) => {
    if(workspaceLayoutLink&&(e.button!==0||splitDragRef.current))return;
    e.preventDefault();
    const viewportEl = viewportPaneRef.current;
    const blueprintEl = blueprintPaneRef.current;
    if (!viewportEl || !blueprintEl) return;
    const splitter = e.currentTarget;
    try {
      splitter.setPointerCapture(e.pointerId);
    } catch {
      /* pointer capture is a progressive enhancement */
    }
    const viewportRect = viewportEl.getBoundingClientRect();
    const blueprintRect = blueprintEl.getBoundingClientRect();
    splitDragRef.current = {
      startX: e.clientX,
      startViewportWidth: viewportRect.width,
      totalWidth: viewportRect.width + blueprintRect.width + 4,
      pointerId:e.pointerId,splitter,initialRatio:splitRatioRef.current,
    };
    splitter.classList.add("is-dragging");
    document.body.classList.add("split-dragging");
  };

  const handleSplitPointerMove = (e: ReactPointerEvent<HTMLDivElement>) => {
    const drag = splitDragRef.current;
    if (!drag) return;
    if(workspaceLayoutLink){
      if(drag.pointerId===e.pointerId)showWorkspaceLayout({...readWorkspaceLayout(),ratio:workspaceSplitterRatioAt(drag,e.clientX)});
      return;
    }
    const nextViewportWidth = Math.min(
      Math.max(drag.startViewportWidth + (e.clientX - drag.startX), 300),
      Math.max(360, drag.totalWidth - 360),
    );
    setSplitRatio(Math.min(0.82, Math.max(0.18, nextViewportWidth / drag.totalWidth)));
  };

  const endSplitDrag = (e: ReactPointerEvent<HTMLDivElement>) => {
    const drag=splitDragRef.current;
    if(!drag)return;
    if(workspaceLayoutLink){
      const current=readWorkspaceLayout();
      const release=finishWorkspaceSplitter(drag,e.pointerId,e.clientX,e.type!=="pointerup"||current.mode!=="split");
      if(!release)return;
      clearWorkspaceSplitter();
      const settled={...current,ratio:release.ratio};
      showWorkspaceLayout(release.save?workspaceLayoutLink.commitSplit(settled,release.ratio):settled);
      return;
    }
    splitDragRef.current = null;
    e.currentTarget.classList.remove("is-dragging");
    document.body.classList.remove("split-dragging");
    try {
      e.currentTarget.releasePointerCapture(e.pointerId);
    } catch {
      /* already released */
    }
  };

  const selectedRender = useMemo(
    () => selectedRenderMeshes(allMeshesRender, selectedMeshIds),
    [allMeshesRender, selectedMeshIds],
  );

  /* P-3D: Group/Block summaries for the ArchInspector cards. */
  const courtyardPair = useMemo(
    () =>
      findCourtyardCurvePair({
        tomoAIOpen,
        selectedMeshIds,
        selectedCurveIds,
        groupEditCtx,
        subObjectSelection,
        nativeSubDSelection,
        hiddenCurveIds,
        blockInstances: blockInstancesRef.current,
        sceneCurves,
      }),
    [tomoAIOpen, selectedMeshIds, selectedCurveIds, groupEditCtx, subObjectSelection,
      nativeSubDSelection, hiddenCurveIds, sceneCurves],
  );

  const { selectedGroupForInspector, selectedBlockForInspector } = useMemo(
    () => {const d=groupInspectorSummary(groupBlock,[...selectedMeshIds,...selectedCurveIds]);return {...d,selectedGroupForInspector:selectedExactGroup??d.selectedGroupForInspector};},
    [groupBlock, selectedMeshIds, selectedCurveIds, documentStore.revision,selectedExactGroup]);
  const handleEnterGroupEditFromInspector = () =>
    selectedExactGroup&&viewV2?.groupEdit?.doubleClick(viewV2.view) || enterInspector(selectedGroupForInspector?.name, selectedBlockForInspector?.instanceId);

  const layerInfos = useMemo(() => collectWorkspaceLayers(layers, sceneMeshes, sceneCurves, viewV2?.view, new Set(deletedMeshIds)),
    [layers, sceneMeshes, deletedMeshIds, sceneCurves, viewV2?.view]);

  const scenes=useScenes({views:namedViews,persist:persistNamedViews,zh:lang==="zh-CN",session:documentStore.session,
    camera:renderCamera,host:viewportPaneRef,preset:setCameraPreset,open:()=>showSketchUpTraySection("scenes"),
    graph:readV2?.documentGraph,layers:layerInfos,meshes:hiddenMeshIds,curves:hiddenCurveIds,
    capture:()=>({axes:cplane,style:displayMode,sun:{state:sunStudyState,lighting:rhinoOptions.render},lights:sceneLights,
      sections:{plane:clippingPlane,enabled:Object.fromEntries(clippingSections.map(s=>[s.id,s.enabled]))}}),
    apply:({mask,axes,style,sun,lights,sections})=>{
      if(mask.includes("axes")&&axes)setCplane(axes);
      if(mask.includes("style")&&style)setDisplayMode(style);
      if(mask.includes("sun")&&sun){setSunStudyState(sun.state);setRhinoOptions(prev=>({...prev,render:sun.lighting}));}
      if(mask.includes("lights")&&lights)commitLightRows(lights);
      if(mask.includes("sections")&&sections){
        setClippingPlane(sections.plane);
        setClippingSections(list=>list.map(s=>({...s,enabled:sections.enabled[s.id]??s.enabled})));
      }
    }});
  const dxfUnderlay=useDxfCaseOverlay(nativeAiConversation,!!viewV2,ensureAiBlank,bim.mount,lang==="zh-CN",bim.labels),bimVisibility=useMemo(()=>bim.visibility(scenes.visibility),[bim.visibility,scenes.visibility]),modelVisibility=useMemo(()=>dxfUnderlay.mount?{...bimVisibility,mountDisplay:dxfUnderlay.mount}:bimVisibility,[bimVisibility,dxfUnderlay.mount]);
  const viewportHiddenIds = useMemo(()=>Array.from(new Set([...scenes.hidden.meshes,...deletedMeshIds])),[scenes.hidden.meshes,deletedMeshIds]);
  const archPropsMapComplete = useMemo(() => {
    const next: Record<string, ArchObjectProps> = { ...archPropsMap };
    for (const m of allMeshesRender) {
      if (!next[m.id]) next[m.id] = defaultArchProps(m);
    }
    return next;
  }, [archPropsMap, allMeshesRender]);

  const sceneLightsForViewport=useMemo(()=>sceneLights.map(light=>effectiveSceneLight(light,layers,readV2?.documentGraph,name=>scenes.layerVisible(name,true))),[sceneLights,layers,readV2?.documentGraph,scenes.visibility]);
  const layersForInspector = useMemo(() => inspectWorkspaceLayers(layerInfos).map(l=>({...l,visible:scenes.layerVisible(l.name,l.visible)})), [layerInfos,scenes.visibility]);
  const blankNativeLayer=useMemo(()=>createBlankNativeLayerV2<NonNullable<ReturnType<typeof exactV2.active>>>(),[exactV2]);
  const { toggleLayerVisible, toggleLayerLock, changeLayerColor, addLayer, deleteLayer,
    showAllLayers, unlockAllLayers, selectLayerObjects, moveLayer } = createLayerPanelActions(
    { layers, activeLayer, sceneMeshes, sceneCurves, hiddenMeshIds, lockedMeshIds, hiddenCurveIds, lockedCurveIds },
    layerInfos, layersForInspector, lang,
    { commit, applyMasks: applyLayerStateEntries, log, selectExact:ids=>selectExactLayer(viewV2?.view,ids), tryExactLayer:action=>blankNativeLayer.tryAdd({session:()=>documentStore.session,workspaceRevision:()=>documentStore.revision,
        eligibleBlank:()=>viewportInteractionProfile()==="rhino"&&exactEligible()&&!hasProjectWork(),active:exactV2.active,epoch:exactV2.blankEpoch,
        ensure:exactV2.ensure,view:documentStore.getKernelReadProjectionV2,log,select:name=>selectActiveLayer(name)},action)||
        applyExactLayerPanelActionV2({view:()=>documentStore.getKernelReadProjectionV2(),owner:()=>exactV2.active()?.controller,session:()=>documentStore.session},action,log,name=>selectActiveLayer(name)),
      refuseLayerDeletion: name => refuseRectangleLegacyEdit("Delete layer",
        sceneMeshesRef.current.filter(mesh => mesh.layer === name).map(mesh => mesh.id)),
      onLayerAdded: () => setNewLayerName("") },
    newLayerName,
  );

  const layerObjectCounts = useMemo(() => workspaceLayerObjectCounts(layerInfos, viewV2?.view),
    [layerInfos, viewV2?.view]);

  const selectActiveLayer = (name: string) => {
    const previous = activeLayerRef.current;
    activeLayerRef.current = name;
    setActiveLayer(name);
    if (name === previous) return; activeLayerVersion.current++;
    // This panel change is not a document transaction. Retire the stroke
    // now so a second layer click cannot restore its original layer lease.
    if (interactiveSessionRef.current?.exactPencilReset) escapeInteractiveSession();
    const facePlane = interactiveSessionRef.current?.facePlane;
    if (facePlane && !facePlane.current()) {
      cancelInteractiveSession(lang === "zh-CN"
        ? "Polyline OnFace：当前图层已切换，未添加轮廓。请重新选中墙面再开始。"
        : "Polyline OnFace: current layer changed. No outline added. Reselect the wall face to restart.");
    }
  };
  useNativeCurrentLayerV2(documentStore.session,readV2,layers,activeLayer,selectActiveLayer);
  // Prepare only on right-click. Never retarget a menu to a later selection or document.
  const layerMoveBusy = contextBusy || !!(transientMesh || cadImportModalState || mmbOpen || pickingGuard);
  const layerMoveBusyRef = useRef(layerMoveBusy);
  layerMoveBusyRef.current = layerMoveBusy;
  const prepareLayerMove = useCallback((target:string) => {
    if (layerMoveBusy || chainRef.current || subDPostSelectRef.current) return;
    const {session,revision} = documentStore;
    const meshes = selectedMeshIdsRef.current, curves = selectedCurveIdsRef.current;
    const initial = planLayerMove(target);
    if (!initial.ok || !initial.patch) return;
    return () => {
      if (session !== documentStore.session || revision !== documentStore.revision ||
          selectedMeshIdsRef.current !== meshes || selectedCurveIdsRef.current !== curves ||
          layerMoveBusyRef.current || chainRef.current || subDPostSelectRef.current) return;
      const plan = planLayerMove(target);
      if (!plan.ok || !plan.patch) return;
      commit(plan.patch);
      log("result", lang === "zh-CN" ? `已将 ${plan.count} 个对象移至「${target}」，可一次撤销。`
        : `Moved ${plan.count} object(s) to “${target}”. Undo restores the batch.`);
    };
  }, [layerMoveBusy,documentStore,documentStore.session,documentStore.revision,
      selectedMeshIds,selectedCurveIds,planLayerMove,commit,log,lang]);

  // A visible preview may be retained after the graph is edited or a new build fails.
  // Its diagnostics are current only when the live evaluator owns this result.
  const hasCurrentBlueprintDiagnostics = result !== null && graphRef.currentEvaluation?.result === result;
  const blueprintDiagnosticsStatus = compiling
    ? (lang === "zh-CN" ? "正在编译…" : "Compiling…")
    : result && !hasCurrentBlueprintDiagnostics
      ? (lang === "zh-CN" ? "预览未更新 · 请编译" : "Preview out of date · Compile to refresh")
      : null;
  const showBlueprintDiagnosticDetails = hasCurrentBlueprintDiagnostics || (!result && !compiling);
  const sortedTimings = useMemo(
    () => [...(result?.timings ?? [])].sort((a, b) => b.duration_us - a.duration_us).slice(0, 7),
    [result],
  );
  const nodeKindById = useMemo(() => {
    const m = new Map<string, string>();
    graph.nodes.forEach((n) => m.set(n.id, n.kind));
    return m;
  }, [graph]);

  const dockTabBtn = (tab: DockTab): CSSProperties => ({
    flex: 1,
    padding: "6px 4px",
    border: "none",
    borderBottom: dockTab === tab ? "2px solid var(--accent)" : "2px solid transparent",
    background: dockTab === tab ? "#232b36" : "transparent",
    color: dockTab === tab ? "#bfe3ff" : "var(--text-2)",
    fontSize: 11.5,
    fontWeight: dockTab === tab ? 800 : 600,
  });

  const modelingStatus = (
    <ExactRhinoStatusBar selectionSource={exactPicks} readView={readV2}
        language={lang}
        cursorPos={cursorPos}
        units={rhinoOptions.units}
        activeLayer={activeLayer} layers={quickWorkspaceLayers(layersForInspector,viewV2?.view.documentGraph)} onSelectActiveLayer={selectActiveLayer} onOpenLayers={()=>openPanel("layers")()} focalLengthMm={focalLengthMm}
        aids={aidsWithOsnap}
        osnapFilters={osnapFilters}
        onToggleOsnapFilter={toggleOsnapFilter}
        osnapDockingEnabled={rhinoChrome}
        onToggleOsnapProject={rhinoChrome ? () => setAids(prev => ({...prev, osnapProject: !prev.osnapProject})) : undefined}
        selectedCount={selectedRender.length + selectedCurveIds.length}
        totalObjects={countStatusObjectsOutsideExactV2(!!result?.exactBlueprint, sceneMeshes, allMeshesRender.length, deletedMeshIds, sceneCurves.length)}
        lastCommand={lastCommand}
        isTauri={isTauri}
        autosaveStatus={autosaveStatus}
        onRestoreAutosave={()=>void restoreAutosave()}
        onToggleAid={toggleAid}
        onGumballModeChange={handleGumballModeChange}
        onToggleSelectionFilter={() => runCommand("SelectionFilter")}
        selectionFilterActive={selectionFilter.enabled}
        selectionFilterOpen={selectionFilterOpen}
        onToggleSunStudy={() => runCommand("Sun")}
        sunStudyActive={sunStudyState.shadows}
        sunStudyOpen={sunStudyOpen}
        onTogglePlugins={() => setPluginManagerOpen((v) => !v)}
        pluginsOpen={pluginManagerOpen}
        enabledPluginCount={enabledPluginCount}
        onRunCommand={runCommand}
        activeViewport={cameraPreset}
        onViewportTabSelect={(preset) => {
          setViewportLayout("single");
          setCameraPreset(preset);
        }}
        viewportLayout={viewportLayout}
        onToggle4View={() => setViewportLayout((v) => (v === "4view" ? "single" : "4view"))}
      />
  );

  const hierarchyRows=layerInfos.map(l=>({name:l.name,color:l.color,visible:!l.layerHidden,locked:!!l.layerLocked,count:layerObjectCounts[l.name]??0}));
  const hierarchyGraph=readV2?.documentGraph, hierarchy=hierarchyGraph?.status==="ready"&&exactV2.active()?nativeLayerHierarchyV2(hierarchyGraph,hierarchyRows):undefined;
  const layerPanel = (
    <RhinoLayerPanel
      layers={layersForInspector}
      activeLayer={activeLayer}
      objectCounts={layerObjectCounts}
      language={lang}
      onSelectActiveLayer={selectActiveLayer}
      onToggleVisible={name=>{if(!scenes.clearLayer(name))toggleLayerVisible(name);}}
      onToggleLocked={toggleLayerLock}
      onChangeColor={changeLayerColor}
      onAddLayer={addLayer}
      onDeleteLayer={deleteLayer}
      onShowAll={showAllLayers}
      onUnlockAll={unlockAllLayers}
      onSelectLayerObjects={selectLayerObjects}
      prepareLayerMove={prepareLayerMove}
      onIsolateLayer={handleIsolateLayer}
      onImportCad={() => cadFileInputRef.current?.click()}
      orderedLayers={layerInfos.map(layer => layer.name)}
      onMoveLayer={documentStore.hasKernelHistoryAuthority() ? undefined : moveLayer}
      hierarchy={hierarchy} onReparentLayer={(name,parent)=>void applyLayerHierarchyV2({view:documentStore.getKernelReadProjectionV2,owner:()=>exactV2.active()?.controller,session:()=>documentStore.session},hierarchyRows,{kind:"reparent",name,parent},log)}
      onCreateSublayer={(name,parent)=>void applyLayerHierarchyV2({view:documentStore.getKernelReadProjectionV2,owner:()=>exactV2.active()?.controller,session:()=>documentStore.session},hierarchyRows,{kind:"create",name,parent,color:LAYER_PALETTE[layers.length%LAYER_PALETTE.length]},log,selectActiveLayer)}
      documentSession={documentStore.session}
    />
  );
  const layerStatePanel = <RhinoLayerStatePanel language={lang} documentSession={documentStore.session} states={savedLayerStates}
    onSave={name => void handleLayerStateCommand("SaveLayerState", "", {Name:name})}
    onRestore={name => void handleLayerStateCommand("RestoreLayerState", "", {Name:name})}
    onDelete={name => void handleLayerStateCommand("LayerStateManager", "", {Action:"Delete",Name:name})} />;
  const runToolbarCommand=(name:string)=>name!=="Line"&&!exactPointDefinitionV2(name)&&!exactMove.accepts(name)&&(exactV2.locked()||exactEligible()&&isExactCurveV2(name))&&(needsFeatureArgsV2(name)||isExactToolbarArgumentCommandV2(name))?focusCommandBar(name+" "):runCommand(name);
  const assetContext=useMemo(()=>({w:assets,layer:activeLayer,gumball:aids.gumball,release:()=>{clearLegacySelection();clearExactSelectionV2()},unit:({mm:.001,cm:.01,m:1,in:.0254,ft:.3048})[modelUnits],
    hidden:new Set(layersForInspector.filter(l=>!l.visible).map(l=>l.name)),locked:new Set(layersForInspector.filter(l=>l.locked).map(l=>l.name))}),[assets,activeLayer,modelUnits,layersForInspector,aids.gumball,clearLegacySelection,clearExactSelectionV2]);
  const openPanel = (tab: DockTab) => () => { if (sunStudyOpen) applySunStudyCommand("SunOff"); setDockTab(tab); setRightDockOpen(true); };
  const {visibleDockTab,activeDockPanel,rightPanels,dockTitle}=dockPanels(dockTab,rhinoChrome,lang==="zh-CN",sunStudyOpen,rightDockOpen,openPanel,{
    Sun:() => { if (!sunStudyOpen) runCommand("Sun"); }, BlueprintParameters:() => chooseLayout("split"), KineticTimeline:() => setKineticOpen(v => !v)});
  const closeRailPanel = () => activeDockPanel === "Sun" ? applySunStudyCommand("SunOff") : setRightDockOpen(false);
  return (
    <div className={rhinoChrome ? "app" : "app app--sketchup-chrome"} style={{ "--tomo-ui-scale": uiScale, ...dockWidths.style } as CSSProperties}>
      {textEditor.dialog}
      {openingPreview}
      {/* ======================= Rhino 9 native top stack: Menu → Command → Ribbon ======================= */}
      {interactionProfile !== "sketchup" && ribbonTab === "Standard" && !interactiveSession && !activePrompt && <SkipToStandard lang={lang} />}
      <WorkspaceMenu
        onToggleBlueprint={() => chooseLayout(layoutMode === "viewport" ? "split" : "viewport")}
        onOpenOptions={() => {
          setOptionsSection(undefined);
          setOptionsOpen(true);
        }}
        onOpenShortcuts={() => setShortcutsOpen(true)}
        onOpenIceHall={openIceHall}
        onOpenReferenceImages={openReferenceImages}
        onRunCommand={runCommand} onPlannedCommand={message=>log("info",message)}
        workspaceActions={{clipboardCopy:copySelectionToClipboard,clipboardPaste:()=>pasteClipboard(),repeat:()=>actionsRef.current.repeatLast(),
          layers:()=>{setDockTab("layers");setRightDockOpen(true);},properties:()=>{setDockTab("properties");setRightDockOpen(true);},
          render:()=>dispatchRenderMenu("render"),renderPreview:()=>dispatchRenderMenu("preview"),renderWindow:()=>dispatchRenderMenu("window"),
          renderSafeFrame:()=>dispatchRenderMenu("safeFrame"),renderSafeFrameSettings:()=>dispatchRenderMenu("safeFrameSettings"),
          renderProperties:()=>{setOptionsSection("render");setOptionsOpen(true);},raytraced:()=>dispatchRenderMenu("raytraced")}}
        onImportCad={() => cadFileInputRef.current?.click()}
        onExportCad={() => exactV2.locked() ? void runCommand("ExportCAD") : handleExportCad(false)}
        onExportSelectedCad={() => exactV2.locked() ? void runCommand("ExportDXF SelectedOnly=Yes") : handleExportCad(true)}
        onImportSkp={() => skpFileInputRef.current?.click()}
        onExportSkp={() => exactV2.locked()?void runCommand("ExportSKP"):void handleExportSkp({ format: "vff" })}
        language={lang}
        layoutMode={layoutMode}
        runtime={{isTauri, status}}
        chooseWorkspaceLayout={chooseWorkspaceLayoutButton} renderActive={inRender} onRender={()=>chooseWorkspaceLayoutButton(inRender?"viewport":"split",!inRender)}
        stepExport={workbenchStepExportV2(exactV2.locked, () => {void runCommand("ExportSTEP");}, () => {void doExport("step");})}
        sunlight={displayMode === "rendered" || displayMode === "arctic" ? {
          elevation: rhinoOptions.render.sunElevationDeg,
          change: elevation => setRhinoOptions(prev => prev.render.sunElevationDeg === elevation
            ? prev : {...prev, render: {...prev.render, sunElevationDeg: elevation}}),
        } : undefined}
      />

      {/* ======================= Command line ======================= */}
      <ExactKernelLockBanner controller={exactV2.active()?.controller} zh={lang==="zh-CN"} onNewDocument={()=>void runCommand("New")} />
      <CommandBar
        historyDisclosure={{expanded:commandHistoryExpanded,toggle:toggleCommandHistory}}
        measurementMode={interactionProfile === "sketchup"} exactAuthority={exactV2.locked()||interactionProfile==="rhino"&&exactEligible()}
        logs={logs}
        language={lang}
        activePrompt={activePrompt}
        lastCommand={interactionProfile==="sketchup" && lastCommand==="Line" ? SUPER_LINE : lastCommand}
        focusRequest={focusRequest}
        onExecuteRaw={raw => executeRaw(raw, true)}
        onUpdatePromptOption={updatePromptOption}
        onAcceptPrompt={acceptPrompt}
        onCancelPrompt={cancelPrompt}
        onRepeatLast={() => actionsRef.current.repeatLast()}
        onClearLogs={() => setLogs([])}
        onSubDTabToggle={handleToggleSubDSmooth}
        customAliases={rhinoOptions.customAliases}
        interactiveSession={interactiveSession}
        onInteractiveText={handleInteractiveText}
        onInteractiveOptionClick={handleInteractiveOptionClick}
        onInteractiveCancel={revolveUI.active ? revolveUI.cancel : cancelInteractiveStep}
      />


      {solidTool.panel&&<div role="group" aria-label="Exact solid preview" className="command-bar__row">
        <span role="status">{solidTool.panel.name}: {solidTool.panel.painted?"preview ready":"building preview…"}</span>
        <button type="button" disabled={!solidTool.panel.painted||solidTool.panel.committing} onClick={()=>void solidTool.confirm()}>Apply</button>
        <button type="button" disabled={solidTool.panel.committing} onClick={()=>solidTool.cancel()}>Cancel</button>
      </div>}

      {/* ======================= Ribbon ======================= */}
      {interactionProfile === "sketchup" ? <Suspense fallback={null}><SketchupTopToolbar assetTools={<AssetTools w={assets}/>}
        language={lang}
        onRunCommand={cmd=>cmd==="NamedView"?showSketchUpTraySection("scenes"):runCommand(cmd)}
        osnap={aids.osnap}
        onToggleOsnap={() => toggleAid("osnap")}
        onToggleKinetic={() => setKineticOpen(open => !open)}
        kineticOpen={kineticOpen}
      /></Suspense> : <RhinoTopToolbar
        activeTab={ribbonTab} exactAuthority={exactV2.locked()||interactionProfile==="rhino"&&exactEligible()}
        language={lang}
        onTabChange={setRibbonTab} onPlannedCommand={message=>log("info",message)}
        displayMode={displayMode}
        viewportLayout={viewportLayout}
        gumballEnabled={aids.gumball}
        onRunCommand={runToolbarCommand}
        onOpenShortcuts={() => setShortcutsOpen(true)}
        onOpenOptions={() => {
          setOptionsSection(undefined);
          setOptionsOpen(true);
        }}
      />}

      {/* Rhino 9 3-bar chrome only (MenuBar → CommandBar → Ribbon above);
          the redundant 4th topbar row was consolidated into RhinoMenuBar's
          rightSlot — Undo/Redo live in the Ribbon + Ctrl+Z/Y, Build in the
          Blueprint header + Ctrl+B. Main body follows directly. */}
      {/* ======================= Main body ======================= */}
      <main data-kernel-session-revision={kernelRead?.revision}
        className={inRender&&layoutMode==="viewport"?"workspace render-only":"workspace"}
        style={{
          position:"relative",
          flex: "1 1 auto",
          minHeight: 0,
          display: "flex",
          flexDirection: "row",
          overflow: "hidden",
        }}
      >
        {interactionProfile === "sketchup" ? layoutMode !== "blueprint" && (
          <Suspense fallback={null}><SketchupToolStrip
            onProperties={() => openSketchUpLegacyDock("properties")}
            onMaterials={()=>showSketchUpTraySection("materials")}
            onPrepareComponents={prepareLocalComponentMenu}
            paintingObjects={sketchUpObjectPainting||nativeMaterials.armed}
            onEnvironment={()=>showSketchUpTraySection("environment")}
            onShadows={()=>showSketchUpTraySection("shadows")}
            onSketchPushPull={startSketchPullFromToolbar}
            onPan={()=>{if(!cameraShortcut("panTool"))log("info",lang==="zh-CN"?"请先结束当前操作，再平移视图。":"Finish the current action before panning.");}}
            onFov={()=>{if(!cameraShortcut("lensTool"))log("info",lang==="zh-CN"?"请切换到空闲的透视视口调整焦距。":"Use an idle perspective viewport to adjust focal length.");}}
            onLook={()=>{if(!cameraShortcut("lookTool"))log("info",lang==="zh-CN"?"请切换到空闲的透视视口进行环视。":"Use an idle perspective viewport to look around.");}}
            onZoomWindow={()=>cameraShortcut("zoomWindow")} onPreviousView={()=>cameraShortcut("undoView")} onFocusViewport={()=>viewportPaneRef.current?.querySelector<HTMLCanvasElement>("canvas[data-model-viewport=true]")?.focus({preventScroll:true})}
            language={lang}
            activeCommand={interactiveSession?.commandName ?? activePrompt?.spec.name}
            onRunCommand={runCommand}
            onSelect={() => {
              if(nativeMaterials.armed){nativeMaterials.stop();return;}
              if(sketchUpObjectPaintLease.current){stopSketchUpObjectPaint();return;}
              // Select leaves the Pencil tool; Esc only clears its pending stroke.
              if (interactiveSessionRef.current?.exactPencilReset) cancelInteractiveSession();
              else if (interactiveSession || activePrompt) handleEscape();
            }}
            onLayers={() => showSketchUpTraySection("layers")}
          /></Suspense>
        ) : (
          <RhinoLeftDockFrame><RhinoLeftSidebar
            onNotice={message => log("info", message)}
            onRunPrimaryBox={runPrimaryBox}
            activeCommand={interactiveSession?.exactPencilReset ? SUPER_LINE : interactiveSession?.commandName ?? activePrompt?.spec.name ?? lastCommand}
            language={lang}
            onRunCommand={runToolbarCommand}
          />
            <div id="rhino-osnap-left-dock" style={{flex:"none",minWidth:0}} />
            <RhinoDockResizeHandle side="left" controller={dockWidths.left} language={lang} />
          </RhinoLeftDockFrame>
        )}

        <div className="split-panes">
        {layoutMode !== "blueprint" && (
          <section
            ref={viewportPaneRef} onPointerDownCapture={()=>{scenes.lastRender.current=false;}}
            className="pane pane--viewport"
            style={{
              position: "relative",
              flex:
                layoutMode === "split"
                  ? `0 0 ${(splitRatio * 100).toFixed(2)}%`
                  : "1 1 0",
              minWidth: 0,
              minHeight: 0,
              display: "flex",
              flexDirection: "column",
            }}
            onMouseDownCapture={() => {
              if(!blueprintMove.control.ownsViewportGesture()){blueprintFocusRef.current=false;blueprintMoveOwner.current=undefined;}
            }}
          >
            <AssetPanels zh={lang==="zh-CN"} ctx={assetContext} strip={interactionProfile==="sketchup"} selection={()=>[selectedRender,exactPicks.get(),documentStore.getKernelReadProjectionV2()]}/>
            {interactionProfile==="sketchup"&&namedViews.length>0&&<SceneTabs api={scenes}/>}
            {exactPanel}{exactContour.ui}{make2dDrawing.panel}{quantities.panel}
            {loft.panel}
            {edgeFilter.panel}
            {revolveUI.panel}
            {knifeUI.panel}
            {matchUI.panel}{dxfUnderlay.bar}
            <Suspense fallback={<div style={{ flex: 1, minHeight: 0, display: "grid", placeItems: "center", color: "var(--text-2)" }}>Loading viewport…</div>}>
            <ExactViewport3D selectionSource={exactPicks} onActiveModelPaneChange={preset=>{activeModelPaneRef.current=preset;}}
              kernelViewportV2={tomoAiViewport} nativeDwgReference={nativeAiConversation.referenceOverlay} readExactRootSelectionRef={readExactRootSelectionRef}
              onBeginExactGumballV2={onBeginExactGumballV2} onBeginExactExtrudeV2={onBeginExactExtrudeV2} onBeginExactSubGripV2={onBeginExactSubGripV2} onExtractExactSubobjectV2={onExtractExactSubobjectV2} onTransformExactSubobjectV2={onTransformExactSubobjectV2} onBeginExactSubTransformV2={onBeginExactSubTransformV2} onCommandNotice={m=>log("info",m)} onExactMarquee={onExactMarquee} exactDrawingOccurrencesV2={exactDrawingOccurrencesV2} exactEditIsolationV2={exactEditIsolationV2} exactSolidPreviewV2={solidTool.view} exactOutputPreviewV2={arrayPreview.view} exactUnionPreviewV2={unionPreview.view}
              kernelRead={kernelRead?.caches.length ? {view:kernelRead,resolve:documentStore.pickKernelDisplay.bind(documentStore),
                picked:pick=>log("info",`${pick.kind==="face"?"Kernel face":"Kernel edge"}: ${pick.id}`)} : undefined}
              cadLineReferences={cadLineReferences.length ? cadLineReferences : undefined}
              interactionProfile={interactionProfile}
              sketchPull={sketchPull}
              bindSketchPullViewport={bindSketchPullViewport}
              documentRevision={documentStore.revision}
              readPackedDxfProofLease={packedDxfProofEnabled&&packedDxfProofSession.current===documentStore.session ? ()=>{
                const live=documentStore.session;
                if(packedDxfProofSession.current!==live)return null;
                return packedDxfProofLease(live,sceneCurvesRef.current,hiddenCurveIdsRef.current);
              }:undefined}
              packedMixedDxfSource={mixedPackedDxfEnabled&&mixedDxfProof.current?.session===documentStore.session&&
                mixedDxfProof.current.receipt.curves===sceneCurves ? {
                  receipt:mixedDxfProof.current.receipt,
                  read:()=>{
                    const live=documentStore.session,proof=mixedDxfProof.current,curves=sceneCurvesRef.current;
                    if(!proof||proof.session!==live||proof.receipt.curves!==curves||sceneMeshesRef.current.length||
                        documentStore.getSnapshot().cadLineReferences.length||exactRegistry.current)return null;
                    const ids=hiddenCurveIdsRef.current;
                    if(mixedDxfVisibility.current?.ids!==ids)mixedDxfVisibility.current={ids,hidden:new Set(ids)};
                    return {lease:packedDxfProofLease(live,curves,ids),curves,hiddenIds:mixedDxfVisibility.current.hidden};
                  },
              }:undefined}
              assetContext={assetContext} renderCamera={renderCamera} axisLock={sketchAxisLock} viewportDirectionLockRef={viewportDirectionLockRef} viewportElevatorRef={viewportElevatorRef} cameraActionRef={cameraActionRef} onFocalLengthChange={setFocalLengthMm}
              result={rhinoChrome && layoutMode === "split" ? viewportBlueprintResult : result} blueprintPreviewPick={blueprintPreviewPick}
              exactOrigins={renderRegistry?.origins}
              standaloneScene={!groupEditCtx && !groups.length && !blockInstancesRef.current.length &&
                !blockObjectMapRef.current.size && !historyLinksRef.current.size && !subdCagesRef.current.size
                ? sceneMeshes : undefined}
              extraMeshes={exactPreviewScene ?? knifeUI.preview ?? matchUI.preview ?? softCreasePreview ?? (transientMesh ? [...sceneMeshes, transientMesh] : sceneMeshes)}
              extraCurves={sceneCurves}
              referenceImages={referenceImages}
              focusReference={focusReference}
              annotations={annotations} dimensionStyle={layoutSheet.dimensionStyle}
              displayMode={displayMode}
              cameraPreset={cameraPreset}
              viewportLayout={viewportLayout} showRhinoCameraGuide={rhinoChrome&&showRhinoCameraGuide}
              hiddenMeshIds={viewportHiddenIds}
              sceneVisibility={modelVisibility} hiddenCurveIds={scenes.hidden.curves}
              lockedMeshIds={transientMesh||result?.exactBlueprint ? [...lockedMeshIds,...(transientMesh?[transientMesh.id]:[]),...(result?.exactBlueprint?result.meshes.map(m=>m.id):[])] : lockedMeshIds}
              lockedCurveIds={lockedCurveIds}
              selectedMeshIds={edgeFilter.session ? (edgeFilter.session.snapshot ? [] : [...edgeFilter.session.cages.keys()]) : selectedMeshIds}
              selectedCurveIds={loft.active ? loft.ids : selectedCurveIds}
              aids={viewportAids}
              wallCut={wallCut}
              cplane={cplane}
              fitSignal={fitSignal}
              importBounds={dxfUnderlay.bounds??(importFocus?.revision === documentStore.revision ? importFocus.bounds : undefined)}
              fitSelectedSignal={fitSelectedSignal}
              onDisplayModeChange={setDisplayMode}
              onCameraPresetChange={setCameraPreset}
              onViewportLayoutChange={setViewportLayout}
              onPickMixedGroup={mmbBusy || pointsOn || softCreasePreview || groupEditCtx ? undefined : handleMixedGroupPick}
              onSelectMeshes={edgeFilter.session ? edgeFilter.pick : revolveUI.active || loft.active ? () => {} : handleSelectMeshes}
              onSampleMeshAppearance={sketchUpTrayVisible
                ? nativePalette&&nativeMaterials.armed?nativeMaterials.click:sketchUpObjectPainting?paintSketchUpObject:sketchUpMaterialPicking?sampleSketchUpMaterial:undefined
                : undefined}
              onPaintNativeAppearance={sketchUpTrayVisible&&nativePalette&&nativeMaterials.tray.objectPainting?nativeMaterials.paintPicks:undefined}
              paintingWholeObject={sketchUpObjectPainting} paintingFace={nativeMaterials.tray.objectPainting}
              onSelectCurves={edgeFilter.session || revolveUI.active ? () => {} : loft.active ? (ids, mode) => loft.select(
                ids.filter(id => !hiddenCurveIds.includes(id) && !lockedCurveIds.includes(id)), mode,
              ) : handleSelectCurves}
              onRepeatLastCommand={edgeFilter.session ? () => advanceEdgeFilter() : revolveUI.active ? revolveUI.advance : knifeUI.active ? knifeUI.advance : matchUI.active ? matchUI.advance : handleRepeatLastFromViewport}
              onOpenViewportMenu={contextBusy ? undefined : openViewportMenu}
              onOpenMmbPopup={handleOpenMmb}
              onCursorMove={setCursorPos}
              onBeginDirectOrdinaryCopy={(id)=>beginDirectOrdinaryCopy(id,()=>({session:documentStore.session,
                revision:documentStore.revision,edit:groupEditCtxRef.current,scene:{...documentStore.getSnapshot(),
                  groups:groupsRef.current,blocks:blocksRef.current,blockInstances:blockInstancesRef.current,subdCages:[...subdCagesRef.current],
                  layers:layersRef.current,lockedMeshIds:lockedMeshIdsRef.current,lockedCurveIds:lockedCurveIdsRef.current},
                exact:!!exactRegistry.current||documentStore.hasKernelHistoryAuthority()}),applyGumballTransform)}
              onBeginBlockGumball={startBlockGumball} selectedOrganization={selectedGroupForInspector ? "Group · "+selectedGroupForInspector.name : selectedBlockForInspector ? "Block · "+selectedBlockForInspector.name : undefined}
              blockAxisDeg={groupEditCtx || edgeFilter.session ? undefined : blockObjectAxis(blockInstancesRef.current, selectedMeshIds, selectedCurveIds)}
              onGumballTransform={handleGumballTransform}
              onGumballTransformCurves={handleGumballTransformCurves}
              onGumballModeChange={handleGumballModeChange}
              onGumballExtrude={handleGumballExtrude}
              surfaceExtrude={surfaceExtrude}
              language={lang}
              interactiveSession={revolveUI.session ?? viewportSession}
              interactivePreview={revolveUI.session ? {
                markers: revolveUI.session.pickedPoints, curves: [], meshes: [],
                guideLines: revolveUI.session.pickedPoints.map(from => ({ from, to: hoverPoint, dashed: true })),
              } : interactivePreview}
              onViewportPickPoint={revolveUI.session ? revolveUI.pick : surfaceDrawing?.pick ?? handleInteractivePoint}
              onViewportHoverPoint={point=>{handleInteractiveHover(point);blueprintMove.control.hover(point);}}
              onInteractiveFinish={revolveUI.active ? revolveUI.advance : finishInteractive}
              onInteractiveCancel={revolveUI.active ? revolveUI.cancel : surfaceDrawing ? cancelPrompt : () => cancelInteractiveSession()}
              archPropsMap={archPropsMapComplete}
              options={rhinoOptions}
              subObjectSelection={exactPreviewActive ? null : subObjectSelection}
              subdCages={knifeUI.active ? knifeUI.boxCages : subdCagesRef.current}
              nativeSubDSelection={edgeFilter.session?.marks ?? (knifeUI.active ? knifeUI.marks : matchUI.active ? matchUI.picks ?? [] : nativeSubDSelection)}
              physicalEdgeSelection={exactPreviewActive ? undefined : physicalEdgeSelection}
              onSelectComponentEdges={(exactPreviewActive || edgeFilter.session || knifeUI.active || matchUI.active)
                ? undefined : selectComponentEdges}
              subdSelectionMode={subDSelectionMode}
              subdPostSelectKind={knifeUI.active || matchUI.active ? "edge" : subDPostSelectKind}
              onSelectSubObject={edgeFilter.session ? () => {} : knifeUI.active ? knifeUI.select : matchUI.active ? matchUI.select : handleSelectSubObject}
              onBeginPushPull={startFaceEdit}
              onSubObjectPushPullDrag={commitFaceEdit}
              onBeginFaceCopy={beginSubObjectFaceCopy}
              captureSignal={captureSignal}
              onCapturedImage={handleCapturedImage}
              pointsOn={pointsOn}
              subdControlPoints={subdControlPoints}
              onMoveControlPoint={handleMoveControlPoint}
              clippingPlane={clippingViewIsCurrent ? clippingPlane : undefined}
              onChangeClippingPlane={setClippingPlane}
              clippingSections={clippingViewIsCurrent ? clippingSections : undefined}
              turntable={turntable}
              captureCameraRef={captureCameraRef}
              restoreCameraSignal={restoreCameraSignal}
              analysisOverlays={analysisOverlays}
              sceneLights={sceneLightsForViewport}
              selectedLightId={selectedLightId}
              selectedAnnotationId={selectedAnnotationId}
              onSelectLight={selectSceneLight}
              onSelectAnnotation={(id) => {
                rememberAnnotationPick(annotationsRef.current, id ? [id] : []);
                setSelectedAnnotationId(id);
                if (id) {selectSceneLight(null);clearExactSelectionV2();}
              }}
              onDoubleClickAnnotation={editDotLabel}
              onMoveLight={handleMoveLight}
              onMoveAnnotation={handleMoveAnnotation}
              uvMappings={uvMappings}
              mappingWidgetVisible={mappingWidgetVisible}
              smartTrackEnabled={aidsWithOsnap.smartTrack}
              selectionFilter={selectionFilter}
              onImportDroppedFiles={onImportDroppedFiles}
              dimmedMeshIds={dimmedMeshIds}
              dimmedCurveIds={dimmedCurveIds}
              editingGroupLabel={editingGroupLabel}
              onDoubleClickMesh={handleDoubleClickMesh}
              onExitGroupEdit={exitAnyGroupEdit}
            />
            </Suspense>
            {referencesOpen && (
              <Suspense fallback={null}><ReferenceImagesPanel
                images={referenceImages}
                activeId={activeReferenceId}
                language={lang}
                onSelect={setActiveReferenceId}
                onAdd={() => referenceFileInputRef.current?.click()}
                onClose={() => setReferencesOpen(false)}
                onChange={image => replaceReferenceImages(referenceImagesRef.current.map(ref => ref.id === image.id ? image : ref))}
                onRemove={id => commit({referenceImages:referenceImagesRef.current.filter(ref => ref.id !== id)})}
                onTrace={image => {
                  if (!image.visible) replaceReferenceImages(referenceImagesRef.current.map(ref => ref.id === image.id ? { ...ref, visible: true } : ref));
                  focusReferenceInView(image);
                  setReferencesOpen(false);
                }}
              /></Suspense>
            )}
            {selectionFilterOpen && (
              <Suspense fallback={null}>
                <SelectionFilterBar
                  filter={selectionFilter}
                  onChange={setSelectionFilter}
                  onClose={() => setSelectionFilterOpen(false)}
                />
              </Suspense>
            )}
            <WeatherPanel zh={lang==="zh-CN"} shifted={sunStudyOpen}/>
            {sunStudyOpen && (
              <Suspense fallback={null}>
                <SunStudyPanel
                  state={sunStudyState}
                  onChange={handleSunStudyChange}
                  onClose={() => applySunStudyCommand("SunOff")}
                  language={lang}
                />
              </Suspense>
            )}
            {rhinoChrome && <div id="rhino-viewport-tabs-dock" />}
          </section>
        )}

        {layoutMode === "split" && (
          <div
            className="split-handle"
            role="separator"
            aria-orientation="vertical"
            aria-label={inRender?"Resize TOMO Render":"Resize Rhino viewport and UE Blueprint panes"}
            title="Drag to resize panes · Double-click to reset (68%)"
            onPointerDown={handleSplitPointerDown}
            onPointerMove={handleSplitPointerMove}
            onPointerUp={endSplitDrag}
            onPointerCancel={endSplitDrag}
            onLostPointerCapture={workspaceLayoutLink?endSplitDrag:undefined}
            onDoubleClick={() => setSplitRatio(0.68)}
          >
            <GripVertical size={14} />
          </div>
        )}

        {inRender&&<StudioPane host={blueprintPaneRef} assetContext={assetContext} zh={lang==="zh-CN"} split={layoutMode==="split"} viewportSun={rhinoOptions.render} scenes={{...scenes,visibility:bimVisibility}} camera={renderCamera} menuCommand={renderMenuCmd}
          layout={chooseWorkspaceLayoutButton} view={bim.sections.render} api={nativeMaterials} meshes={bim.sections.withCaps(result?.exactBlueprint?sceneMeshes:allMeshesRender)} hidden={viewportHiddenIds}/>}
        {!inRender&&layoutMode !== "viewport" && (
          <section
            ref={blueprintPaneRef}
            className="pane pane--blueprint"
            style={{
              flex: layoutMode === "split" ? "1 1 0" : "1 1 auto",
              minWidth: 0,
              minHeight: 0,
              display: "flex",
              flexDirection: "column",
              borderLeft: "none",
            }}
            onMouseDownCapture={e=>{
              blueprintFocusRef.current=true;
              if(!(e.target instanceof Element&&e.target.closest("[data-blueprint-preview-mode]")))blueprintMoveOwner.current=undefined;
            }}
          >
            {rhinoChrome && <div className="bp-toolbar" onKeyDown={stopViewportToolKeys}>
              <button type="button" className="bp-btn" aria-pressed={layoutMode==="split"}
                onClick={()=>showWorkspaceLayout({...readWorkspaceLayout(),mode:layoutMode==="split"?"blueprint":"split"})}>
                {lang==="zh-CN"?"实时 3D 预览":"Live 3D preview"}
              </button>
            </div>}
            <div style={{ flex: "1 1 auto", minHeight: 0, display: "flex", flexDirection: "column" }}>
              <Suspense fallback={null}>
              <BlueprintCanvas
                graph={graph}
                graphHistoryOwner={graphHistoryOwner} previewMoveHistory={blueprintMoveHistory}
                catalog={catalog} result={result} selectedNodeId={selectedNodeId}
                onSelectedNodeChange={(id,origin)=>{if(origin!=="mirror"){blueprintMoveOwner.current=undefined;blueprintMove.control.clearPick();}setSelectedNodeId(id);if(id&&origin!=="mirror")blueprintFocusRef.current=true;}}
                previewMoveMode={blueprintMove.selected?{value:blueprintMove.mode,change:blueprintMove.control.setMode}:undefined} onBakeToScene={handleBakeBlueprintToScene}
                onFillCurveSlot={(slot) => {
                  const ids = selectedCurveIdsRef.current;
                  const ambiguous = ids.length === 1 && sceneCurvesRef.current.filter(c => c.id === ids[0]).length > 1;
                  const next = !ambiguous && ids.length === 1 && !selectedMeshIdsRef.current.length
                    ? fillCurveSlot(graphRef.current, slot, resolveSelectedCurves()) : null;
                  if (next) commit({ graph: next });
                  const message = ambiguous
                    ? (lang === "zh-CN" ? "曲线 ID 重复，未复制。" : "Duplicate curve ID. Nothing copied.")
                    : next
                      ? (lang === "zh-CN" ? "已复制场景坐标，未链接外部 Rhino 对象。" : "Scene coordinates copied. No external Rhino link.")
                      : (lang === "zh-CN" ? "请仅选一条可编辑直线或多段线，以及一个无输入连线的空曲线节点。" :
                        "Select one editable line or polyline and one empty curve node without input wires.");
                  log(next ? "result" : "info", message);
                  setStatus(message);
                }}
                onGraphChange={changeGraph}
                onScrubEnd={() => graphRef.endScrub()}
                onCompile={() => {
                  void compileGraph();
                }}
                compiling={compiling}
                autoEval={autoEval}
                onAutoEvalChange={setAutoEval}
                language={lang}
                commentGroups={blueprintCommentGroups}
                onCommentGroupsChange={(groups) => {
                  setBlueprintCommentGroups(groups);
                  pendingCommentGroupsRef.current = groups;
                }}
                onImportGrasshopperFile={importGrasshopperFile}
              />
              </Suspense>
            </div>

            {/* ---------- {t(lang, "bp.diagnostics")} ---------- */}
            <div className="diagnostics-bar" style={{ flex: "none" }}>
              <div className="diagnostics-bar__head">
                <span>
                  <button
                    type="button"
                    data-testid="diagnostics-toggle"
                    aria-expanded={diagnosticsExpanded && showBlueprintDiagnosticDetails}
                    disabled={!showBlueprintDiagnosticDetails}
                    onClick={() => setDiagnosticsExpanded((v) => !v)}
                    style={{
                      padding: "1px 6px",
                      fontSize: 11,
                      background: "transparent",
                      border: "none",
                      color: "inherit",
                      cursor: "pointer",
                    }}
                  >
                    {diagnosticsExpanded && showBlueprintDiagnosticDetails ? "▾" : "▸"}
                  </button>
                  <Activity size={13} /> {t(lang, "bp.diagnostics")}
                </span>
                {blueprintDiagnosticsStatus && <span className="diag-chip" role="status">{blueprintDiagnosticsStatus}</span>}
                {hasCurrentBlueprintDiagnostics && result && result.diagnostics.length === 0 && <span className="diag-chip">{t(lang, "bp.clean")}</span>}
                {result ? (
                  <>
                    <span className="diag-chip">
                      <Timer size={11} /> {result.total_duration_ms.toFixed(2)} ms {hasCurrentBlueprintDiagnostics
                        ? (lang === "zh-CN" ? "总计" : "total")
                        : (lang === "zh-CN" ? "上次编译" : "previous build")}
                    </span>

                    {hasCurrentBlueprintDiagnostics && result.step_export_path && (
                      <span className="diag-chip diag-chip--path" title={result.step_export_path}>
                        STEP: {result.step_export_path}
                      </span>
                    )}
                  </>
                ) : !compiling && (
                  <span className="diag-chip">{blankBuildHint ?? t(lang, "bp.notBuilt")}</span>
                )}
              </div>
              {diagnosticsExpanded && showBlueprintDiagnosticDetails && (
              <div className="diagnostics-bar__body">
                <div className="diagnostics-list">
                  {!result && <p className="diag-empty">{blankBuildHint ? blankBuildHint + " · Ctrl+B" : t(lang, "bp.buildPrompt")}</p>}
                  {result && result.diagnostics.length === 0 && (
                    <p className="diag-empty diag-empty--ok">
                      <CheckCircle2 size={13} /> {t(lang, "bp.noDiagnostics")}
                    </p>
                  )}
                  {(result?.diagnostics ?? []).map((d, i) => {
                    const sev = d.severity.toLowerCase();
                    const isError = sev.includes("error") || sev.includes("fatal");
                    return (
                      <div
                        key={`${d.node_id ?? "diag"}-${i}`}
                        className={`diag-row${isError ? " is-error" : sev.includes("warn") ? " is-warn" : ""}`}
                      >
                        {isError ? <AlertTriangle size={12} /> : <CheckCircle2 size={12} />}
                        <span className="diag-row__sev">{t(lang, `bp.diag.${sev}`, d.severity)}</span>
                        {d.node_id && (
                          <span className="diag-row__node" title={d.node_id}>
                            {nodeKindById.get(d.node_id) ?? d.node_id}
                          </span>
                        )}
                        <span className="diag-row__msg">{d.message}</span>
                      </div>
                    );
                  })}
                </div>
                <div className="timings-list">
                  <h4>{t(lang, "bp.slowest")}</h4>
                  {sortedTimings.length === 0 && <p className="diag-empty">—</p>}
                  {sortedTimings.map((t) => (
                    <div key={t.node_id} className="timing-row">
                      <span className="timing-row__name" title={t.node_id}>
                        {nodeKindById.get(t.node_id) ?? t.node_id}
                      </span>
                      <span className="timing-row__ms">{(t.duration_us / 1000).toFixed(2)} ms</span>
                    </div>
                  ))}
                </div>
              </div>
              )}
            </div>
          </section>
        )}
        </div>

        {/* ======================= Right Dock ======================= */}
        {sketchUpTrayVisible && (
          <Suspense fallback={sketchUpTrayFloating ? null : <div className="su-tray-loading-slot" aria-hidden="true" />}>
            <SketchUpWorkbenchTray tomoai={<NativeTomoAIPanel conversation={nativeAiConversation} inspect={inspectDxf} language={lang} floorPort={floorUnderlays}/>} scenes={<ScenePanel api={scenes}/>} language={lang} options={rhinoOptions} tags={{
                layers:layersForInspector,activeLayer,onSelectActiveLayer:selectActiveLayer,onToggleVisible:name=>{if(!scenes.clearLayer(name))toggleLayerVisible(name);},
                onToggleLocked:toggleLayerLock,onChangeColor:changeLayerColor,onAddLayer:addLayer,onDeleteLayer:deleteLayer,
                onSelectLayerObjects:selectLayerObjects,onIsolateLayer:handleIsolateLayer,
              }}
              pinned={sketchUpTrayPinned} onPinnedChange={setSketchUpTrayPinned}
              openSections={sketchUpTrayOpenSections} onOpenSectionsChange={setSketchUpTrayOpenSections}
              closedSections={sketchUpTrayClosedSections} onClosedSectionsChange={sections=>setSketchUpTrayClosedSections([...sections])}
              focusOnMount={sketchUpTrayFocus} onClose={closeSketchUpTray} onAutoClose={()=>setSketchUpTrayOpen(false)}
              onEnvironmentChange={changeSketchUpEnvironment}
              material={nativePalette?nativeMaterials.tray:{
                selectedMaterial:sketchUpMaterialView.selectedMaterial,pickedMaterial:sketchUpPickedMaterial,
                canApply:sketchUpMaterialView.canApply,picking:sketchUpMaterialPicking,
                onPickMaterial:beginSketchUpMaterialPick,onApply:applySketchUpMaterial,onEdit:editSketchUpMaterial,
                objectPainting:sketchUpObjectPainting,onArmObjectPaint:beginSketchUpObjectPaint,onCancelObjectPaint:stopSketchUpObjectPaint,
              }}
              shadow={{
                state:{...sunStudyState,shadows:rhinoOptions.render.shadowsEnabled},
                onChange:handleSunStudyChange,lighting:rhinoOptions.render,onLightingChange:updateSketchUpRender,
                timeZone:rhinoOptions.render.sketchUpTimeOffsetMinutes??0,
                onTimeZoneChange:offset=>Number.isInteger(offset) && Math.abs(offset)<=14*60 &&
                  updateSketchUpRender({sketchUpTimeOffsetMinutes:offset}),
                sunlightFaces:rhinoOptions.render.sketchUpSunForShading===true,
                onSunlightFacesChange:enabled=>updateSketchUpRender({sketchUpSunForShading:enabled}),
              }}
            />
          </Suspense>
        )}
        {(!sketchUpTrayVisible || sketchUpTrayFloating) && (rightDockOpen ? (
          <aside
            className="right-dock"
            aria-label="Rhino dock"
            aria-hidden={sketchUpTrayFloating || undefined}
            style={{
              visibility: sketchUpTrayFloating ? "hidden" : undefined,
              flex: "none",
              width: "var(--rhino9-right-width, 260px)",
              minWidth: "var(--rhino9-right-width, 260px)",
              minHeight: 0,
              display: "flex",
              flexDirection: "column",
              background: "var(--bg-2)",
              borderLeft: "1px solid var(--line)",
            }}
          >
            <div style={{ display: "flex", alignItems: "stretch", borderBottom: "1px solid var(--line)", flex: "none" }}
              onKeyDown={e => {
                // Native tab button keys must not repeat a modeling command or toggle SubD.
                if (!e.ctrlKey && !e.altKey && !e.metaKey &&
                    (e.key === "Enter" || e.key === " " || e.key === "Tab")) e.stopPropagation();
              }}>
              {rhinoChrome ? <strong style={{flex:1, padding:"6px 10px"}}>{dockTitle}</strong> : <>
              <button type="button" style={dockTabBtn("properties")} onClick={() => setDockTab("properties")}>
                {t(lang, "dock.properties", "Properties")}
              </button>
              <button type="button" style={dockTabBtn("layers")} onClick={() => setDockTab("layers")}>
                <Layers size={12} style={{ verticalAlign: "-2px", marginRight: 4 }} />
                {t(lang, "dock.layers", "Layers")}
              </button>
              <button type="button" style={dockTabBtn("shortcuts")} onClick={() => setDockTab("shortcuts")}>
                {t(lang, "dock.shortcuts", "Shortcuts")}
              </button></>}
              {interactionProfile==="sketchup" && layoutMode!=="blueprint" && <button type="button"
                aria-label={sketchUpTrayLabel} title={sketchUpTrayLabel}
                onClick={toggleSketchUpTray} ref={sketchUpTrayTrigger}><ChevronLeft size={15}/></button>}
              <button
                type="button"
                title={lang === "zh-CN" ? "收起面板" : "Collapse dock"}
                onClick={() => setRightDockOpen(false)}
                style={{
                  flex: "none",
                  width: 30,
                  display: "grid",
                  placeItems: "center",
                  background: "transparent",
                  border: "none",
                  borderLeft: "1px solid var(--line)",
                  color: "var(--text-2)",
                }}
              >
                <ChevronRight size={15} />
              </button>
            </div>

            {rhinoChrome && <RhinoDockResizeHandle side="right" controller={dockWidths.right} language={lang} />}
            <div key={visibleDockTab} className="tomo-dock-scroll" style={{ flex: "1 1 0%", minHeight: 0, overflowY: "auto", overscrollBehavior: "contain", padding: "10px 12px 32px" }}>
              {visibleDockTab==="properties"&&sceneLights.filter(l=>l.id===selectedLightId).map(light=><SceneLightInspector key={light.id} light={light} unit={rhinoOptions.units} zh={lang==="zh-CN"} editable={sceneLightEditable(light)} update={patch=>updateSceneLight(light.id,patch)}/>)}
              {visibleDockTab==="assets"&&<AssetShelf zh={lang==="zh-CN"} w={assets}/>}
              {visibleDockTab==="tomoai"&&<NativeTomoAIPanel conversation={nativeAiConversation} inspect={inspectDxf} language={lang} floorPort={floorUnderlays}/>}
              {visibleDockTab==="materials"&&(nativePalette||curveLayerPalette)?<RhinoMaterials api={nativeMaterials} layerOnly={curveLayerPalette} zh={lang==="zh-CN"} render={()=>setDisplayMode("rendered")}/>:
              (visibleDockTab === "properties" || visibleDockTab === "materials") && (
                <Suspense fallback={null}>
                <ExactArchInspector bim={{...bim,openSheets:()=>layoutPanelActions.show(true),ifc:bim.ifc||!!lintKey&&lintView===lintKey,initialLint:!!lintKey&&lintView===lintKey,focus:item=>focusBody(item,exactGroupEdit||interactiveSession?undefined:viewV2,setFitSelectedSignal)}} section={visibleDockTab === "materials" ? "materials" : undefined} inspectExactMass={inspectExactMass} quantityScope={quantities.inspect} selectionSource={exactPicks} readView={readV2}
                  language={lang}
                  selectedMeshes={selectedRender}
                  subdCages={subdCagesRef.current}
                  allMeshes={allMeshesRender}
                  subObject={subObjectSelection}
                  allowFacePolyline={!!subObjectSelection && !interactiveSession && !exactRegistry.current &&
                    !clippingPlane.enabled && !groupEditCtx && !!pickedFace.current?.current() &&
                    layers.some(l => l.name === activeLayer && !l.layerHidden && !l.layerLocked)}
                  archPropsMap={archPropsMapComplete}
                  levels={levels}
                  layers={layersForInspector}
                  units={rhinoOptions.units}
                  canUpdateArchProps={canUpdateArchProps}
                  onDefinitionAppearance={previewDefinitionAppearance}
                  onUpdateArchProps={handleUpdateArchProps}
                  onUpdateMeshPbr={handleUpdateMeshPbr}
                  onRenameMesh={handleRenameMesh}
                  onResizeMesh={handleResizeMesh}
                  onAssignLayer={handleAssignLayer}
                  onSubObjectPushPull={(distance, extrudeWalls) => {
                    const sub = subObjectRef.current;
                    if (sub) handleSubObjectPushPull(sub, distance, extrudeWalls);
                  }}
                  onSubObjectInset={handleSubObjectInset}
                  onSubObjectDelete={handleSubObjectDelete}
                  onClearSubObject={handleClearSubObject}
                  onRunCommand={runCommand}
                  selectedGroup={selectedGroupForInspector}
                  selectedBlock={selectedBlockForInspector}
                  groupEditCtx={groupEditCtx}
                  onEnterGroupEdit={handleEnterGroupEditFromInspector}
                  onExitGroupEdit={handleExitGroupEdit}
                />
                </Suspense>
              )}

              <NativeDocumentInspectorV2 dockTab={visibleDockTab} nativeGraph={readV2?.documentGraph} blueprint={graph} changeBlueprint={changeGraph} scope={exactV2} revision={readV2?.revision} zh={lang==="zh-CN"}/>
              {visibleDockTab === "layers" && <Suspense fallback={null}>{layerPanel}</Suspense>}

              {visibleDockTab === "layerStates" && <Suspense fallback={null}>{layerStatePanel}</Suspense>}
              {visibleDockTab === "shortcuts" && (
                <Suspense fallback={null}>
                  <ShortcutsPanel lang={lang} />
                </Suspense>
              )}
            </div>
          </aside>
        ) : !rhinoChrome && (
          <nav className="right-rail" aria-label={lang === "zh-CN" ? "检查器侧栏" : "Rhino inspector rail"}
            aria-hidden={sketchUpTrayFloating || undefined}
            style={{visibility:sketchUpTrayFloating ? "hidden" : undefined}}
            onKeyDown={stopViewportToolKeys}
          >
            {interactionProfile==="sketchup" && layoutMode!=="blueprint" && <button type="button"
              className="right-rail__expand" aria-label={sketchUpTrayLabel} title={sketchUpTrayLabel}
              onClick={toggleSketchUpTray} ref={sketchUpTrayTrigger}><ChevronLeft size={15}/></button>}
            <button
              type="button"
              className={dockTab === "properties" ? "is-active" : ""}
              title={t(lang, "dock.properties", "Properties")}
              aria-label={t(lang, "dock.openProperties", "Open Properties")}
              onClick={() => {
                setDockTab("properties");
                setRightDockOpen(true);
              }}
            >
              <SlidersHorizontal size={16} />
              <span>{t(lang, "dock.propsShort", "Props")}</span>
            </button>
            <button
              type="button"
              className={dockTab === "layers" ? "is-active" : ""}
              title={t(lang, "dock.layers", "Layers")}
              aria-label={t(lang, "dock.openLayers", "Open Layers")}
              onClick={() => {
                setDockTab("layers");
                setRightDockOpen(true);
              }}
            >
              <Layers size={16} />
              <span>{t(lang, "dock.layers", "Layers")}</span>
            </button>
            <button
              type="button"
              className={dockTab === "shortcuts" ? "is-active" : ""}
              title={t(lang, "dock.shortcuts", "Shortcuts")}
              aria-label={t(lang, "dock.openShortcuts", "Open Shortcuts")}
              onClick={() => {
                setDockTab("shortcuts");
                setRightDockOpen(true);
              }}
            >
              <Keyboard size={16} />
              <span>{t(lang, "dock.keysShort", "Keys")}</span>
            </button>
            <button
              type="button"
              className="right-rail__expand"
              title={lang === "zh-CN" ? "展开侧栏（属性、图层、快捷键）" : "Open the Rhino dock (Properties / Layers / Shortcuts)"}
              aria-label={lang === "zh-CN" ? "展开检查器侧栏" : "Expand inspector dock"}
              onClick={() => setRightDockOpen(true)}
            >
              <ChevronLeft size={15} />
            </button>
          </nav>
        ))}
        {rhinoChrome && <RhinoRightPanelRail language={lang} enabledPanels={rightPanels} activePanel={activeDockPanel}
          extraActivePanels={kineticOpen ? ["KineticTimeline"] : undefined} onClosePanel={closeRailPanel}
          onDisablePanel={id => { if (id === "KineticTimeline") setKineticOpen(false); }} onPlannedPanel={message => log("info",message)} />}
      </main>

      <Suspense fallback={null}>
      <KineticTimeline
        graph={graph}
        onUpdateSlider={handleKineticSliderUpdate}
        open={kineticOpen}
        onToggleOpen={() => setKineticOpen((v) => !v)}
        language={lang} hideCollapsedBar={rhinoChrome}
      />
      </Suspense>

      {/* ======================= Status bar ======================= */}
      {interactionProfile === "sketchup" ? <Suspense fallback={null}><SketchupStatus language={lang}
        prompt={viewportSession?.pencilSurfaceMode ? pencilSurfacePrompt(viewportSession,lang==="zh-CN") : viewportSession?.exactPencilReset && lang==="zh-CN"
          ? (viewportSession.pencilInstance ? "组件联动 · " : "") + (viewportSession.pickedPoints.length ? "SuperLine：请选择终点。" : "SuperLine：请选择起点。")
          : viewportSession?.prompt ?? activePrompt?.spec.prompt}
        status={logs[logs.length - 1]?.text}
        measurement={interactivePreview?.dimensionLabel}
        modelAids={modelingStatus}
      /></Suspense> : modelingStatus}

      {/* ======================= Floating overlays ======================= */}
      {/* Fixed anchor so the absolute-positioned Named Views panel lands
          beside the viewport instead of over the menu/command bar. */}
      <div style={{ position: "fixed", top: 150, right: 0, width: 0, height: 0, zIndex: 60 }}>
        {namedViewsOpen && (
          <Suspense fallback={null}>
            <NamedViewsPopover
              open={namedViewsOpen}
              views={namedViews}
              language={lang}
              onSaveCurrent={name=>scenes.save(name,false)}
              onRestore={v=>scenes.visit(v)}
              onDelete={scenes.remove}
              onClose={closeNamedViews}
            />
          </Suspense>
        )}
      </div>

      <DeferredPanel open={tomoAIOpen}>
        <TomoAIPanel
          key={aiPanelGeneration.current.key}
          open={tomoAIOpen}
          onClose={() => setTomoAIOpen(false)}
          onRunCommand={runAiCommand} exactProjectLocked={aiExactProjectLocked} prepareExactBoxV2={(metres:AiExactBoxMetresV2)=>{
            const revision=documentStore.revision,layer=activeLayerVersion.current,viewport=viewportInteractionGeneration(),units=rhinoOptionsRef.current.units;
            return prepareHostExactBoxReviewV2(metres,{operation:exactV2,session:()=>documentStore.session,documentCurrent:aiDocumentIsCurrent,
              scope:()=>documentStore.revision===revision&&activeLayerVersion.current===layer&&isCurrentViewportGesture(viewport)&&rhinoOptionsRef.current.units===units,
              projection:documentStore.getKernelReadProjectionV2,selectionVersion:()=>exactPicks.version,planeVersion:()=>cplaneRef.version,eligible:exactEligible,
              submit:(raw,current,pinned)=>runExactPrimitiveV2("Box",raw,true,current,pinned)});}}
          isCurrentProject={aiDocumentIsCurrent}
          language={lang}
          promptSignal={tomoAISignal?.session === aiDocumentSession ? tomoAISignal : null}
          courtyardPair={courtyardPair}
          selectedOutline={tomoAIOpen && !selectedMeshIds.length && selectedCurveIds.length === 1
            ? sceneCurves.find(c => c.id === selectedCurveIds[0]) : undefined}
          elevationMeshes={tomoAIOpen && selectedMeshIds.length > 0 &&
            selectedMeshIds.length <= MAX_ELEVATION_MESHES && !selectedCurveIds.length &&
            selectedRender.length === selectedMeshIds.length && !groupEditCtx && !subObjectSelection &&
            !nativeSubDSelection.length && new Set(selectedRender.map(m => m.id)).size === selectedMeshIds.length &&
            selectedRender.every(m => sceneMeshes.includes(m) && !hiddenMeshIds.includes(m.id) &&
              !subdCagesRef.current.has(m.id) && !blockInstancesRef.current.some(b => b.objectIds.includes(m.id)))
            ? selectedRender : undefined}
          eligibleBlock={eligibleAiBlock}
          prepareMove={prepareAiMove}
          prepareDrawing={prepareAiDrawing}
          drawingSheetReader={automaticSheetReadout ? drawingSheetFiles.reader : undefined}
          measurementCounts={{ meshes: selectedMeshIds.length, curves: selectedCurveIds.length }}
          selectedCount={selectedRender.length + selectedCurveIds.length}
        />
      </DeferredPanel>

      <DeferredPanel open={dimensionSettingsOpen}><DimensionSettingsDialog open={dimensionSettingsOpen} style={layoutSheet.dimensionStyle} zh={lang==="zh-CN"} close={()=>setDimensionSettingsOpen(false)} apply={style=>{if(commit({layoutSheet:{...layoutSheetRef.current,dimensionStyle:style}}))setDimensionSettingsOpen(false);}}/></DeferredPanel>
      <DeferredPanel open={layoutOpen}>
        <LayoutSheetView
          open={layoutOpen}
          sheet={layoutSheet} source={{...bim.sections, labels:bim.labels, plane:clippingPlane, capture:sheetCapture, request:()=>setCaptureSignal(n=>n+1)}} north={sunStudyState.northAngleDeg} zh={lang === "zh-CN"}
          meshes={layoutGeometry?.meshes ?? []}
          curves={layoutGeometry?.curves ?? []} annotations={annotations}
          onSheetChange={layoutPanelActions.write}
          onClose={() => layoutPanelActions.show(false)}
        />
      </DeferredPanel>

      {viewportMenu && !contextBusy && (
        <Suspense fallback={null}>
          <ViewportContextMenu
            position={viewportMenu}
            selected={viewportMenu.context ? (viewportMenu.context.plan.kind === "picked" || viewportMenu.context.plan.kind === "exact") : !!(selectedMeshIds.length || selectedCurveIds.length || hasExactSelection())}
            zh={lang === "zh-CN"}
            close={closeViewportMenu}
            run={name => {
              const ctx = viewportMenu.context;
              if (ctx && (ctx.session !== documentStore.session || ctx.revision !== documentStore.revision ||
                  !contextTargetCommands(ctx.plan, contextSelection(), hasExactSelection()).includes(name))) return;
              // A user alias must never turn a read-only view action into a write.
              if (resolveCommandInput(name, rhinoOptionsRef.current.customAliases)?.spec.name === name)
                runCommand(name);
              else log("info", `${name}: command alias conflict.`);
            }}
          />
        </Suspense>
      )}

      {mmbOpen && (
        <Suspense fallback={null}>
          <MiddleMousePopup
            open={mmbOpen}
            language={lang}
            position={mmbPosition}
            pinned={mmbPinned}
            commands={DEFAULT_MMB_COMMANDS}
            logs={logs}
            aliases={rhinoOptions.customAliases}
            busy={mmbBusy}
            onClose={closeMmb}
            onTogglePin={() => setMmbPinned((v) => !v)}
            onRunCommand={runCommand}
            onPositionChange={setMmbPosition}
          />
        </Suspense>
      )}

      {shortcutsOpen && (
        <Suspense fallback={null}>
          <WorkspaceShortcutsDialog lang={lang} commandCount={RHINO_COMMAND_CATALOG.length}
            close={() => setShortcutsOpen(false)} />
        </Suspense>
      )}

      {optionsOpen && (
        <Suspense fallback={null}><RhinoOptionsModal
          open={optionsOpen}
          initialSection={optionsSection}
          options={rhinoOptions}
          onChange={applyRhinoOptionsFromUi}
          onResetDefaults={() => applyRhinoOptionsFromUi(clone(DEFAULT_RHINO_OPTIONS))}
          onClose={() => setOptionsOpen(false)}
        /></Suspense>
      )}

      <CadImportControls
        cadFileInputRef={cadFileInputRef} openCadFile={openCadFile} cadImportModalState={cadImportModalState}
        cadRead={cadRead} lang={lang} closeCadImport={closeCadImport}
        exactDxfFlow={{prepare:async(source,options)=>{
          const [{prepareExactDxfReview},{bindReviewedDxfCurrentLayer}]=await Promise.all([import("./app/exchange/exactDxfReview"),import("./app/exchange/reviewedDxfLayer")]);
          return prepareExactDxfReview(exactV2,exactEligible,source,options,(lease,names)=>bindReviewedDxfCurrentLayer(documentStore,lease,names,()=>activeLayerRef.current,selectActiveLayer));},
          newProject:()=>{void runCommand("New");}}}
        handleConfirmCadImport={handleConfirmCadImport} handleConfirmMixedCadImport={handleConfirmMixedCadImport}
      />

      {/* Q-24B: Plug-in Manager (lazy-loaded; PlugInManager command,
          Plugins status-bar chip, or 插件管理器）. */}
      <DeferredPanel open={pluginManagerOpen}>
        <PluginManagerModal
          open={pluginManagerOpen}
          onClose={() => setPluginManagerOpen(false)}
          onRunCommand={(cmd) => runCommand(cmd)} onStudy={handlePluginCommand}
        />
      </DeferredPanel>

      {isTauri&&<EngineeringLauncher language={lang} openStage={openEngineeringStage} saveStage={saveEngineeringStage} current={()=>{const o=exactV2.active(),v=documentStore.getKernelReadProjectionV2(),lease=exactV2.current();return o&&v&&lease?.documentId===v.documentId&&lease.revision===v.revision?{documentId:v.documentId,revision:v.revision,ready:o.controller.canSave(),bridge:o.engineering?.bridge}:undefined;}} highlight={async(scope,ids)=>{const {highlightEngineering}=await import("./engineering/highlightEngineering");return !!exactV2.active()?.controller.canSave()&&highlightEngineering(scope,ids,{view:documentStore.getKernelReadProjectionV2,lease:exactV2.current,candidates:readExactRootSelectionRef.current,picks:exactPicks,onApplied:()=>{clearLegacySelection();blueprintFocusRef.current=false;const selected=exactPicks.get();requestAnimationFrame(()=>{const live=exactV2.current();if(exactPicks.get()===selected&&live?.documentId===scope.documentId&&live.revision===scope.revision)cameraActionRef.current?.("zoomSelected");});}});}}/>}
      <ExchangeFilePickers
        referenceFileInputRef={referenceFileInputRef} importReferenceImage={importReferenceImage}
        skpFileInputRef={skpFileInputRef} openSkpFile={openSkpFile}
        fileInputRef={fileInputRef} onImportFile={onImportFile}
        ghFileInputRef={ghFileInputRef} importGrasshopperFile={importGrasshopperFile}
        projectFileInputRef={projectFileInputRef} onOpenProjectFile={onOpenProjectFile}
      />
    </div>
  );
}
