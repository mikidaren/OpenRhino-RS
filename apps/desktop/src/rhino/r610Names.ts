export const GAP_FILL_R610_COMMAND_NAMES: string[] = [
  "BlendCrv", "BlendSrf", "Boss", "Cage", "CageEdit", "ChamferSrf", "ChangeDegree", "Conic", "Convert", "CPlane",
  "Crv2View", "CrvDeviation", "Curvature", "Domain", "EdgeSrf", "ExtendSrf", "ExtractIsoCurve", "ExtractSrf",
  "ExtractWireframe", "ExtrudeCrvTapered", "ExtrudeCrvToPoint", "File", "FilletSrf", "Fin", "Flat", "Flip", "Flow",
  "InsertKnot", "InsertPoint", "Intersect", "Lines", "List", "MakeHole", "MeshTrim", "MoveFace", "NetworkSrf",
  "New", "Offset", "OffsetMesh", "OffsetSrf", "On", "Orient", "Orient3Pt", "Plan", "PlanarSrf", "PointDeviation", "Project",
  "Projection", "Pull", "RailRevolve", "Rebuild", "Render", "Rib", "ShrinkTrimmedSrf", "SimplifyCrv", "Slab",
  "Smooth", "Split", "SplitDisjointMesh", "Sweep1", "Sweep2", "Trim", "TweenCurves", "UnifyMeshNormals",
  "UnrollSrf", "Untrim", "View", "Weight",
  "SelAnnotationStyle", "SelBadObjects", "SelBlockInstanceNamed", "SelBoundary", "SelBox", "SelBrush",
  "SelBrushPoints", "SelChain", "SelChildren", "SelCircular", "SelClippingPlaneInViewport", "SelClosedMesh",
  "SelClosedSrf", "SelConnected", "SelControlPoint", "SelControlPointRegion", "SelDimAngular", "SelDimCentermark",
  "SelDimLinear", "SelDimOrdinate", "SelDimOverride", "SelDimRadial", "SelDimTextOverride", "SelDupAll",
  "SelectionFilter", "SelEdgeLoop", "SelEdgeRing", "SelExtrusion", "SelFaceLoop", "SelFence", "SelFontUse",
  "SelID", "SelKey", "SelKeyValue", "SelLayerNumber", "SelLineType", "SelMirroredBlocks", "SelNakedMeshEdgePt",
  "SelNonManifold", "SelObjectsWithHistory", "SelOpenMesh", "SelOpenSrf", "SelParents", "SelPicture",
  "SelPlanarCrv", "SelPlanarSrf", "SelPtCloud", "SelRectangular", "SelSelfIntersectingCrv", "SelTrimmedSrf",
  "SelU", "SelUntrimmedSrf", "SelUV", "SelV", "SelValue", "SelVolumeObject", "SelVolumeSphere",
  "PlayAnimation", "RecordAnimation", "SetFlythroughAnimation", "SetOneDaySunAnimation", "SetPathAnimation",
  "SetSeasonalSunAnimation", "SetTurnTableAnimation", "ViewFirstFrame", "ViewFrameNumber", "ViewLastFrame",
  "ViewNextFrame", "ViewPreviousFrame", "RenderedViewport", "RenderInWindow", "RenderMergeIdenticalMaterials",
  "RenderPreview", "RenderWindow", "SaveRenderWindowAs", "SetSpotlightToView", "SetViewToSpotlight",
  "RotateView", "TiltView", "UndoView", "RedoView", "Zoom1To1Calibrate", "ZoomLens", "ZoomNaked",
];

const R610_SET = new Set(GAP_FILL_R610_COMMAND_NAMES.map((n) => n.toLowerCase()));

export function isR610Command(name: string): boolean {
  return R610_SET.has(name.trim().toLowerCase());
}
