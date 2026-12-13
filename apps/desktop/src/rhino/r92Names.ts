// Shared by the cold-path dispatch gate and the loaded command implementation.
export const GAP_FILL_R92_COMMAND_NAMES: string[] = [
  "AddGuide", "Advanced", "AlignClippingDrawings", "ArrayCrv", "Attach", "Audit3dmFile",
  "BlockContent", "CameraTarget", "ClearUndoSelection", "CopyToClipboardAt", "CreaseSubDEdge",
  "CreateClippingDrawingTemplate", "CutAt", "DigCalibrate", "DigClick", "DigDisconnect",
  "Digitize", "DigLine", "DigPause", "DigScale", "DigSection", "DigSketch", "DimUserText",
  "EditClippingDrawings", "ExpandSubDEdges", "ExportBlockAttributes", "ExportLayout", "Fill",
  "GeometricTolerance", "GH2", "HatchPattern", "HideInViewports", "ImportGuides",
  "InterpcrvOnSrf", "IsolateInViewports", "Layerbook", "Layouts", "Markup", "Next",
  "NextDetail", "OptionsExport", "OptionsImport", "OptionsMigrate", "Overlap", "PackSubDFaces",
  "PasteAsBlock", "PasteAt", "Patch", "PrevDetail", "Previous", "PurgeOrphanDrawings",
  "Radiate", "RadiateFind", "RedoSelection", "RemoveSymmetry", "RepairSubD", "RotateCamera",
  "ScaleEach", "SelectionFilterEdges", "SelectionFilterFaces", "SelectionFilterNone",
  "SelectionFilterVertices", "SelFacesToBoundary", "SelOrphanDrawings", "SelSubDCrv",
  "SelSubDEdges", "SetDetailBorder", "ShowInViewports", "SnapToSubDObject", "SpinSubDEdge",
  "SplitPointCloud", "SubDEllipsoid", "Subdivide", "SubDTruncatedCone", "Sweep1SubD",
  "Sweep2SubD", "ToggleSubDFaceEdgeVertex", "ToNurbsCrv", "ToSubDCrv", "UndoSelection",
  "UnisolateInViewports", "Visible", "ZoomClippingDrawings",
];

const R92_SET = new Set(GAP_FILL_R92_COMMAND_NAMES.map((n) => n.toLowerCase()));

export function isR92Command(name: string): boolean {
  return R92_SET.has(name.trim().toLowerCase());
}
