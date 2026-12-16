// Command names stay independent of the heavy dispatcher implementation.
export const GAP_FILL_R67_COMMAND_NAMES: string[] = [
  "catenary", "parabola", "parabola3pt", "hyperbola", "curvethroughpt", "curvethroughpolyline",
  "arcblend", "connect", "continuecurve", "continueinterpcrv", "fair", "fitcrv", "curveboolean",
  "crvseam", "crvstart", "crvend", "extractpt", "pointcloud", "pointgrid", "dupborder", "dupedge",
  "dupfaceborder", "dupmeshedge", "meshoutline", "createuvcrv", "applycrv", "insertcontrolpoint",
  "insertkink", "removeknot", "endbulge", "converttosinglespans", "makeuniform", "makeperiodic",
  "makenonperiodic", "matchcrvdir", "deletesubcrv", "extractsubcrv", "ribbon", "ribbonoffset",
  "srfptgrid", "srfcontrolptgrid", "devloft", "drape", "drapept", "heightfield", "paraboloid",
  "truncatedpyramid", "extrudesrf", "extrudesrftapered", "extrudesrftopoint", "extrudesrfalongcrv",
  "extrudecrvalongcrv", "connectsrf", "mergesrf", "matchsrf", "fitsrf", "flattensrf", "filletsrfcrv",
  "filletsrftorail", "blendedge", "createsolid", "cutplane", "roundhole", "placehole",
  "arrayhole", "arrayholepolar", "movehole", "copyhole", "rotatehole", "revolvedhole", "splitface",
  "foldface", "mergecoplanarface", "moveedge", "moveuntrimmedface", "moveuntrimmededge", "unjoinedge",
  "untrimholes", "zebraoff", "emapoff", "curvatureanalysis", "curvatureanalysisoff", "draftangleanalysis",
  "draftangleanalysisoff", "thicknessanalysis", "thicknessanalysisoff", "showdir", "showdiroff",
  "curvaturegraphoff", "gcon", "evaluatept", "evaluateuvpt", "diameter", "closestpt", "intersectself",
  "intersecttwosets", "markfoci", "linethroughpt",
];

export const GAP_FILL_R68_COMMAND_NAMES: string[] = [
  // OSnap & modeling aids
  "endsnap", "nearsnap", "pointsnap", "midpoint", "centersnap", "intersectionsnap",
  "perpendicular", "perpendicularfrom", "tan", "tangentfrom", "quadrantsnap", "knotsnap",
  "vertex", "disableosnap", "nosnap", "showosnap", "projectosnap", "smarttrack",
  "orthoangle", "snapsize", "snaptolocked", "snaptomeshobject", "gumballalignment",
  "gumballautoreset", "gumballrelocate", "between", "from", "alongline", "alongparallel",
  "oncurve", "onsurface", "onpolysurface", "persistentoncurve", "persistentonsurface",
  "persistentonpolysurface", "modelingaids", "infiniteplane",
  // UDT & arrays
  "array", "arraycrvold", "arraycrvonsrf", "arraysrf", "boxedit", "flowalongsrf",
  "maelstrom", "softmove", "softeditcrv", "softeditsrf", "scalepositions", "scalebyplane",
  "remapcplane", "orientoncrv", "orientonsrf", "orientcrvtoedge", "movecrv",
  "fixedlengthcrvedit", "releasefromcage", "extractoriginalcaptives", "selcaptives",
  "selcontrols", "moveuvn", "moveuvnoff",
  // Meshes & analysis
  "meshbox", "meshsphere", "meshcylinder", "meshcone", "meshtorus", "meshplane",
  "meshfrompoints", "meshbooleanunion", "meshbooleandifference", "meshbooleanintersection",
  "meshbooleansplit", "meshintersect", "meshrepair", "extrudemesh", "deletefaces",
  "mergefaces", "mergeallcoplanarfaces", "culldegeneratemeshfaces", "fillmeshhole",
  "fillmesholes", "dupmeshholeboundary", "patchsingleface", "alignvertices", "matchmeshedge",
  "collapsemeshedge", "collapsemeshface", "collapsemeshfacesbyarea",
  "collapsemeshfacesbyaspectratio", "collapsemeshfacesbyedgelength", "collapsemeshvertex",
  "extractmeshfaces", "extractmeshedges", "extractmeshpart", "extractconnectedmeshfaces",
  "extractduplicatemeshfaces", "extractmeshfacesbyarea", "extractmeshfacesbyaspectratio",
  "extractmeshfacesbydraftangle", "extractmeshfacesbyedgelength", "extractbadsrf",
  "extractcontrolpolygon", "extractrendermesh", "weldedge", "weldvertices", "unweld",
  "unweldedge", "unweldvertex", "clash", "hydrostatics", "areamoments", "audit",
  "checknewobjects", "showends", "showendsoff", "joincopy", "joinedge", "boolean2objects",
  "booleansplit", "flatshade",
];

export const WORKFLOW_R69_COMMAND_NAMES: string[] = [
  "ChangeLayer", "ChangeToCurrentLayer", "CopyToLayer", "DupLayer", "MatchLayer",
  "OneLayerOff", "OneLayerOn", "HighlightObjectLayers", "LayerStateManager",
  "MatchProperties", "NamedSelections", "BlockEdit", "BlockResetScale",
  "AddObjectsToBlock", "CreateUniqueBlock", "ExportLinkedBlocks", "HistoryUpdate",
  "HistoryPurge", "InvertPt", "HidePt", "PtOffSelected", "LockSwap", "IsolateLock",
  "ShowSelected", "ModelBasePoint", "NextU", "PrevU", "NextV", "PrevV", "AddNextU",
  "AddPrevU", "AddNextV", "AddPrevV", "DocumentProperties", "DocumentPropertiesPage",
  "OptionsPage", "ClearUndo", "ClearAllMeshes", "ClearAnalysisMeshes",
  "CommandHistory", "CommandHelp", "Commands", "AutoSave", "IncrementalSave",
  "CopyToClipBoard", "Paste", "Cut", "ExportWithOrigin", "ExportBitmaps", "Calc",
  "CalcRPN", "Notes", "MacroEditor", "Macros", "RunPythonScript", "EditScript",
  "PackageManager", "GrasshopperPlayer", "GrasshopperPlugInList", "EarthAnchorPoint",
  "Picture", "Hyperlink",
  "MaxViewport", "CloseViewport", "NewViewport", "NewFloatingViewport",
  "ToggleFloatingViewport", "SplitViewportHorizontal", "SplitViewportVertical",
  "SynchronizeViews", "LockViewport", "ViewportProperties", "ViewportTabs",
  "TabVisibility", "OneView", "Pan", "DollyZoom", "Lens", "PerspectiveAngle",
  "PerspectiveMatch", "MoveTargetToObjects", "OrientCameraToSrf",
  "EnableClippingPlane", "DisableClippingPlane", "PrintDisplay",
  "SetObjectDisplayMode", "Shade", "ShadeSelected", "ViewCaptureToClipboard",
  "BackgroundBitmap", "MPlane", "AutoAlignCPlane", "WalkAbout",
  "ReadViewportsFromFile", "Enter",
  "Arrowhead", "BringForward", "BringtoFront", "SendBackward", "SendToback",
  "ClearDrawOrder", "ChangeSpace", "ConvertDots", "CopyDetailToViewport",
  "CopyViewportToDetail", "CopyLayout", "ImportLayout", "DimCreaseAngle",
  "DimRecenterText", "DupAnnotationStyle", "ImportAnnotationStyles",
  "SetCurrentAnnotationStyle", "FindText", "ScaleTextHeight", "HatchBase",
  "HideInDetail", "HideLayersInDetail", "ShowInDetail", "ShowLayersInDetail",
  "ShowSelectedInDetail", "LineTypes", "LinetypeDisplay", "SetLineType",
  "ExtractLineTypeSegments", "NestedClippingDrawing", "ApplyCustomMapping",
  "ApplyOCSMapping", "BakeMapping", "MatchMapping", "PackTextures",
  "ExtractCustomMappingObject", "EditLightByHighlight", "EditLightByLooking",
  "DragMode", "DragStrength", "Lasso", "PointsFromUV",
];

export const GAP_FILL_R611_COMMAND_NAMES: string[] = [
  "AddMissingBlockAttributeKeys", "AddNgonsToMesh", "ApplyMesh", "ApplyMeshUVN", "AttachGHSData",
  "Bounce", "Cancel", "Containers", "ConvertTextToBlockAttribute", "CSec", "CullControlPolygon",
  "Current", "DeleteMeshNgons", "DivideAlongCreases", "EditPtOn", "Enable", "ExportRUIFile",
  "ExtendCrvOnSrf", "ExtendDynamic", "FileExplorer", "FilletCorners", "FitCurveToSurface",
  "HandleCurve", "HBar", "InsertEditPoint", "InsertLineIntoCrv", "LimitReferenceModel",
  "MakeUniformUV", "MergeAllEdges", "MergeEdge", "MeshEllipsoid", "MeshFromLines", "MeshPatch",
  "MeshPolyline", "MeshSplit", "MeshTruncatedCone", "MoveExtractedIsocurve", "NoEcho",
  "OffsetCrvOnSrf", "OffsetMultiple", "OffsetNormal", "Output", "Pause", "PlanarDifference",
  "PlanarIntersection", "PlanarUnion", "PlaneThroughPt", "Plugin", "PointCloudSection",
  "PolygonCount", "PolylineOnMesh", "PropertiesPage", "Purge", "QuadrangulateMesh", "Radius",
  "ReadCommandFile", "RebuildCrvNonUniform", "RebuildEdges", "RebuildMesh", "RebuildMeshNormals",
  "RebuildUV", "RedoMultiple", "ReducePointCloud", "RefitTrim", "RefreshAllTextures",
  "RemoveAllNakedMicroEdges", "RemoveControlPoint", "RemoveGuide", "RemoveMappingChannel",
  "RemoveMultiKnot", "RemovePerFaceColors", "Repeat", "ReplaceBlock", "ReplaceEdge",
  "Rescue3dmFile", "Reset", "Restore", "Revert", "SaveACopy", "SaveAs", "SaveAsTemplate",
  "SaveSmall", "SaveWindowLayout", "ScriptEditor", "SetDimensionLayer", "SetGroupName",
  "SetLayerToObject", "SetPerFaceColorByFacePack", "SetRedrawOff", "SetRedrawOn",
  "SetSurfaceTangent", "SetWorkingFolder", "ShortPath", "ShowEdgesOff", "ShowPanel", "ShowPt",
  "ShowSelectedInViewport", "ShrinkTrimmedSrfToEdge", "Smash", "SolidPtOn", "SplitEdge",
  "SplitMeshEdge", "SplitRefitSurface", "Splop", "Squish", "SquishBack", "SrfSeam", "SubCrv",
  "SwapMeshEdge", "Symmetry", "SynchronizeRenderColors", "SystemInfo", "TextObject", "Toolbar",
  "TriangulateMesh", "TriangulateNonPlanarQuads", "TweenSurfaces", "UndoMultiple", "UndoSelected",
  "UngroupAll", "UnisolateLock", "UnpackTextures", "UntrimAll", "Unwrap", "Update", "UVEditor",
  "VariableBlendSrf", "VariableChamferSrf", "VariableFilletSrf", "VariableOffsetSrf",
  "VolumeMoments", "WindowLayout", "Worksession",
];

const R67_NAMES = new Set(GAP_FILL_R67_COMMAND_NAMES.map(name => name.toLowerCase()));
const R68_NAMES = new Set(GAP_FILL_R68_COMMAND_NAMES.map(name => name.toLowerCase()));
const R69_NAMES = new Set(WORKFLOW_R69_COMMAND_NAMES.map(name => name.toLowerCase()));
const R611_NAMES = new Set(GAP_FILL_R611_COMMAND_NAMES.map(name => name.toLowerCase()));

export const isR67Command = (name: string): boolean => R67_NAMES.has(name.trim().replace(/^_+/, "").toLowerCase());
export const isR68Command = (name: string): boolean => R68_NAMES.has(name.trim().replace(/^_+/, "").toLowerCase());
export const isR69Command = (name: string): boolean => R69_NAMES.has(name);
export const isR611Command = (name: string): boolean => R611_NAMES.has((name ?? "").trim().toLowerCase());
