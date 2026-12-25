import type { Dispatch, SetStateAction } from "react";
import type { CommandLogEntry, RhinoOptionsState, TriMeshData, CurveData } from "../../types/blueprint";
import type { AppLanguage } from "../../i18n";
import type { DocSnapshot, LayoutMode } from "../types";
import type { DraftingAnnotation } from "../../viewport/drafting";
import type { ImportBounds, importArrival } from "../../cad/importArrival";
import type { CadParsedDocument, DwgHeaderInfo } from "../../cad/tomoCad";
import type { PendingCadCalibrationImport } from "../../cad/pendingCadCalibrationImport";
import type { MixedCadImportLane } from "../../components/CadImportModal";
import type { DocumentStore } from "../documentStore";
import type { PackedMixedDxfReceipt } from "../../cad/packedMixedDxfReceipt";
import type { CadDrawingBatch } from "../aiDrawingEvidence";
import type { createImportedDrawingSheetSession } from "../../ai/importedDrawingSheetSession";
import type { importExactAppSkpV2 } from "../exactAppSessionV2";
import type { createOpenGate, OpenTicket } from "../projectOpen";
import type { useBlueprintRuntime } from "../useBlueprintRuntime";

type Ref<T> = { current: T };
type ReadRef<T> = Readonly<Ref<T>>;
type State<T> = Dispatch<SetStateAction<T>>;

export interface DwgSessionState {
  bytes: Uint8Array;
  engine?: "native" | "converter";
  converterName?: string;
  detectedConverters: import("../../cad/readDwg").DetectedDwgConverter[];
  nativeError?: string;
  busyConverter?: boolean;
  converterError?: string;
  onRetryConverter?: (customPath?: string) => Promise<void>;
}

export interface CadImportState {
  exactDxfSource?:import("./exactDxfReview").DxfSource;
  fileName: string;
  parsedDoc: CadParsedDocument | null;
  convert: typeof import("../../cad/tomoCad").cadDocumentToScene;
  dwgInfo: DwgHeaderInfo | null;
  dwgSession?: DwgSessionState;
  dwgReading?: boolean;
  conversionProblem?: string;
  calibration?: PendingCadCalibrationImport;
  mixedCalibration?: MixedCadImportLane;
  mixedCalibrationBusy?: boolean;
  mixedCalibrationUnavailable?: boolean;
  sheetFileClaim?: object;
  retainedSource?: { file: File; current: () => boolean };
  retainedBusy?: boolean;
  retainedProblem?: string;
  readProblem?: string;
  reading?: AbortController;
  pilot?: {current: () => boolean; problem?: string};
  mixedSnapCurrent?: () => boolean;
}

// The flow may read the document and publish one host transaction. It cannot start
// a competing edit, mutate history, or replace the underlying document store.
export interface ExchangePorts {
  documentStore: Pick<DocumentStore<unknown>, "session" | "revision" | "marker" | "subscribe" | "getSnapshot">;
  commit: (patch: Partial<DocSnapshot>) => boolean;
  log: (kind: CommandLogEntry["kind"], text: string, warnings?: readonly string[]) => void;
  graphRef: ReadRef<DocSnapshot["graph"]>;
  rhinoOptionsRef: ReadRef<Pick<RhinoOptionsState, "appearance">>;
  allMeshesNow: () => TriMeshData[];
  sceneMeshesRef: ReadRef<TriMeshData[]>;
  sceneCurvesRef: ReadRef<CurveData[]>;
  exactRegistry: DocumentStore<unknown>["refs"]["exactRegistry"];
  annotationsRef: ReadRef<DraftingAnnotation[]>;
  groupsRef: ReadRef<NonNullable<DocSnapshot["groups"]>>;
  blocksRef?: ReadRef<NonNullable<DocSnapshot["blocks"]>>;
  blockInstancesRef: ReadRef<NonNullable<DocSnapshot["blockInstances"]>>;
  layersRef: ReadRef<DocSnapshot["layers"]>;
  activeLayerRef: ReadRef<string>;
  deletedMeshIdsRef: ReadRef<string[]>;
  hiddenMeshIdsRef: ReadRef<string[]>;
  hiddenCurveIdsRef: ReadRef<string[]>;
  lockedMeshIdsRef: ReadRef<string[]>;
  lockedCurveIdsRef: ReadRef<string[]>;
  selectedMeshIdsRef: ReadRef<string[]>;
  selectedCurveIdsRef: ReadRef<string[]>;
  lastCreatedIdsRef: Ref<string[]>;
  cadAnnotationPick: Ref<{rows: DraftingAnnotation[]; meshes: string[]; curves: string[]; ids: Set<string>} | null>;
  selectedAnnotationIdRef: Ref<string | null>;
  setSelectedAnnotationId: (id: null) => void;
  selectedLightIdRef: Ref<string | null>;
  setSelectedLightId: (id: null) => void;
  setLayoutMode: State<LayoutMode>;
  setImportFocus: (focus: {revision: number; bounds: ImportBounds}) => void;
  uniqueCurveName: (base: string) => string;
  lastCurveRef: Ref<CurveData | null>;
  tomo3dmLabel: string;
  finishImport: (arrival: ReturnType<typeof importArrival>) => void;
  automaticSheetReadout: boolean;
  drawingSheetFiles: ReturnType<typeof createImportedDrawingSheetSession>;
  aiCadBatch: Ref<CadDrawingBatch | null>;
  cadRead: Ref<AbortController | null>;
  retainedCadClaim: Ref<object | null>;
  cadImportModalState: CadImportState | null;
  setCadImportModalState: State<CadImportState | null>;
  isTauri: boolean;
  closeCadImport: () => void;
  lang: AppLanguage;
  mixedPackedDxfEnabled: boolean;
  retainedDxfEnabled: boolean;
  packedDxfProofEnabled: boolean;
  packedDxfProofSession: Ref<object | null>;
  mixedDxfProof: Ref<{session: object; receipt: PackedMixedDxfReceipt} | null>;
  skpAbortRef: Ref<AbortController | null>;
  exactV2: Parameters<typeof importExactAppSkpV2>[0];
  exactEligible: () => boolean;
  loadSketchUp: () => Promise<typeof import("../../cad/readSkp")>;
}

// Native Open and Grasshopper share one intent gate. A late compile may not
// overwrite status or fit the view for a newer document.
export interface GrasshopperPorts extends Pick<ExchangePorts, "commit" | "log" | "rhinoOptionsRef" | "setLayoutMode"> {
  beginDocumentIntent: () => OpenTicket;
  readDocumentStamp: Parameters<typeof createOpenGate>[0];
  clearGhReport: () => void;
  projectNameRef: Ref<string>;
  setSelectedNodeId: (id: null) => void;
  setActivePrompt: (prompt: null) => void;
  replaceResult: (result: null) => void;
  compileGraph: ReturnType<typeof useBlueprintRuntime>["compileGraph"];
  setFitSignal: State<number>;
  setStatus: (message: string) => void;
  ghFileInputRef: ReadRef<HTMLInputElement | null>;
}
