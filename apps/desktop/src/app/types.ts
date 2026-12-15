import type { SubDCage } from "../core/geometry/subd";
import type { ArchObjectProps, BlueprintGraph, CurveData, ModelingAids, TriMeshData } from "../types/blueprint";

export type LayoutMode = "split" | "viewport" | "blueprint";
export type DockTab = "properties" | "layers" | "shortcuts";
export type AidKey =
  | "gridSnap"
  | "ortho"
  | "planar"
  | "osnap"
  | "smartTrack"
  | "gumball"
  | "showGrid"
  | "recordHistory";
export type Pt = [number, number, number];

export type CurveTransformOptions = {
  translate?: Pt;
  rotateDeg?: Pt;
  scale?: Pt;
  scaleMatrix?: number[];
  pivot?: Pt;
  mirrorNormal?: Pt;
};

export interface LayerState {
  layerHidden?: { meshIds: string[]; curveIds: string[] };
  layerLocked?: { meshIds: string[]; curveIds: string[] };
  name: string;
  color: [number, number, number];
}

export interface DocSnapshot {
  commentGroups?: import("../core/projectIO").OpenRhinoCommentGroup[];
  layerIsolation?: import("../cad/layerIsolation").LayerIsolationState | null;
  annotations?: import("../viewport/drafting").DraftingAnnotation[];
  referenceImages?: import("../core/referenceImage").ReferenceImage[];
  cadLineReferences?: import("../cad/retainedDxfArchive").RetainedDxfAssets;
  sketchRectangleOwners?: import("./sketchRectangleOwners").SketchRectangleOwners;
  exactRegistry?: import("./rhino/exactDocument").ExactDocumentRegistry | null;
  groups?: import("../core/projectIO").OpenRhinoObjectGroup[];
  blocks?: import("../core/projectIO").OpenRhinoBlockDef[];
  blockInstances?: import("../core/projectIO").OpenRhinoBlockInstance[];
  historyLinks?: [string,string][];
  graph: BlueprintGraph;
  sceneMeshes: TriMeshData[];
  subdCages?: [string, SubDCage][];
  sceneCurves: CurveData[];
  hiddenMeshIds: string[];
  lockedMeshIds: string[];
  selectedMeshIds: string[];
  selectedCurveIds: string[];
  hiddenCurveIds: string[];
  lockedCurveIds: string[];
  deletedMeshIds: string[];
  layers: LayerState[];
  activeLayer: string;
  archPropsMap: Record<string, ArchObjectProps>;
}

export interface KeyboardActions {
  undo: () => void;
  redo: () => void;
  executeRaw: (raw: string) => void | Promise<void>;
  repeatLast: () => void;
  acceptPrompt: () => void;
  cancelPrompt: () => void;
  escape: () => void;
  deleteSmart: () => void;
  focusCommand: (seed: string) => void;
  toggleBlueprintLayout: () => void;
  toggleGridSnap: () => void;
  help: () => void;
  copySelection: () => void;
  pasteClipboard: () => void;
  duplicateSelection: () => void;
}

export type ModelState = ModelingAids;
