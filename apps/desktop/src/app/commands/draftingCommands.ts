/* Drafting commands: dimensions, text, hatch, Make2D, contour/section/silhouette,
   layout sheets and annotation selection. Extracted from App.tsx so the entry
   chunk stays small: the drafting engines (Make2D, contour, section, silhouette)
   are injected by the caller and loaded from their own lazy chunks. */
import type { CommandLogEntry, CurveData, TriMeshData } from "../../types/blueprint";
import type { DraftingAnnotation, LayoutSheet } from "../../viewport/drafting";
import {DEFAULT_DIMENSION_STYLE,type DimensionStyle} from "../../viewport/dimensionStyle";
import { clone, findOptString, uid } from "../sceneHelpers";

/** A point as the command layer uses it: indexed by 0/1/2. */
export type Pt = [number, number, number];

export interface Vec3 {
  x: number;
  y: number;
  z: number;
}

export type Make2DView = "top" | "front" | "right" | "perspective" | "4view";

export interface DraftingCommandContext {
  /* Annotation document state. */
  annotationsRef: { current: DraftingAnnotation[] };
  setAnnotations: (next: DraftingAnnotation[]) => void;
  selectedAnnotationIdRef: { current: string | null };
  setSelectedAnnotationId: (id: string | null) => void;
  rememberAnnotationPick: (annotations: DraftingAnnotation[], ids: string[]) => void;

  /* Document helpers. */
  commit: (patch: { annotations?: DraftingAnnotation[]; sceneCurves?: CurveData[] }) => void;
  log: (kind: CommandLogEntry["kind"], text: string) => void;
  activeLayerRef: { readonly current: string };
  sceneCurvesRef: { readonly current: CurveData[] };
  layersRef: { readonly current: any };

  /* Selection and geometry queries. */
  allMeshesNow: () => TriMeshData[];
  resolveSelected: () => TriMeshData[];
  resolveSelectedCurve: () => CurveData | null;
  resolveSelectedCurves: () => CurveData[];
  boundsOfPoints: (points: any[]) => { min: Pt; max: Pt } | null;
  hiddenMeshIdsRef: { readonly current: readonly string[] };
  hiddenCurveIdsRef: { readonly current: readonly string[] };

  /* Command argument helpers. */
  cursorPos: Pt;
  vec: (keys: string[], fallback: Pt) => Pt;
  num: (keys: string[], fallback: number) => number;
  centerVec: (point: Pt) => Pt;
  rawArgs: string;
  fmt2: (value: number) => string;

  /* Drafting state. */
  hatchSpacingRef: { current: number };
  readDimensionStyle?:()=>DimensionStyle|undefined;
  showDimensionSettings?:()=>void;
  commandLayout: {
    write: (updater: (prev: LayoutSheet) => LayoutSheet) => void;
    show: (visible: boolean) => void;
  };

  /* Drafting engines (lazy chunks shared with the blueprint evaluators). */
  draftingVisibleGeometry: (
    meshes: TriMeshData[],
    curves: CurveData[],
    layers: any,
    hiddenMeshes: readonly string[],
    hiddenCurves: readonly string[],
  ) => { meshes: TriMeshData[]; curves: CurveData[] };
  computeMake2D: (
    meshes: TriMeshData[],
    curves: CurveData[],
    view: Make2DView,
    includeHidden: boolean,
  ) => { curves: CurveData[]; visibleCount: number; hiddenCount: number };
  computeContourCurves: (meshes: TriMeshData[], spacing: number, normal: Vec3) => CurveData[];
  computeSectionCurves: (meshes: TriMeshData[], origin: Vec3, normal: Vec3) => CurveData[];
  computeSilhouetteCurves: (meshes: TriMeshData[], direction: Vec3) => CurveData[];
}

/**
 * Executes one drafting command. Returns true when `name` matched a drafting
 * command, false when the caller should keep looking.
 */
export function executeDraftingCommand(
  ctx: DraftingCommandContext,
  name: string,
  options: Record<string, string> = {},
): boolean {
  const {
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
    rawArgs,
    fmt2,
    hatchSpacingRef,
    commandLayout,
    draftingVisibleGeometry,
    computeMake2D,
    computeContourCurves,
    computeSectionCurves,
    computeSilhouetteCurves,
  } = ctx;

  const vecFrom = (p: Pt): Vec3 => ({ x: p[0], y: p[1], z: p[2] });
  const addAnnotation = (annotation: DraftingAnnotation): number => {
    const styled=annotation.kind.startsWith("dim_")?{...annotation,style:ctx.readDimensionStyle?.()??DEFAULT_DIMENSION_STYLE}:annotation;
    const next = [...annotationsRef.current, styled];
    commit({ annotations: next });
    return next.length;
  };
  const addGeneratedCurves = (label: string, generated: CurveData[]): void => {
    if (generated.length === 0) {
      log("info", `${label}: no curves generated.`);
      return;
    }
    const added = generated.map((curve, index) => {
      const stored = clone(curve);
      stored.id = uid("crv");
      stored.name = `${curve.name ?? label} ${index + 1}`;
      stored.layer = activeLayerRef.current;
      return stored;
    });
    commit({ sceneCurves: [...sceneCurvesRef.current, ...added] });
    log("result", `${label}: ${added.length} curve(s) added to the scene.`);
  };
  const selectedBounds = (): { min: Pt; max: Pt } | null => {
    const selected = resolveSelected();
    const source = selected.length > 0 ? selected : allMeshesNow();
    return boundsOfPoints(source.flatMap((mesh) => mesh.positions));
  };
  const selectAnnotationKinds = (label: string, kinds: DraftingAnnotation["kind"][]): void => {
    const kindSet = new Set<DraftingAnnotation["kind"]>(kinds);
    let count = 0;
    const next = annotationsRef.current.map((annotation) => {
      const hit = kindSet.has(annotation.kind);
      if (hit) count += 1;
      return { ...annotation, selected: hit };
    });
    annotationsRef.current = next;
    setAnnotations(next);
    selectedAnnotationIdRef.current = null;
    setSelectedAnnotationId(null);
    rememberAnnotationPick(next, next.filter(a => a.selected).map(a => a.id));
    log("result", `${label}: ${count} annotation(s) selected.`);
  };

  if(name==="DimStyle"){ctx.showDimensionSettings?.();return true;}
  if(name==="DimContinue"){log("info","DimContinue: pick reference points in the viewport; Enter, then place the common baseline.");return true;}
  if (name === "Dim" || name === "DimAligned" || name === "DimRotated") {
    const p1 = vec(["From", "Point1", "Base"], cursorPos);
    const p2 = vec(["To", "Point2"], [p1[0] + 10, p1[1], p1[2]]);
    const gap = num(["Gap", "Offset"], 2);
    const text = findOptString(options, ["Text", "Label"]);
    const base = {
      id: uid("ann"),
      p1: vecFrom(p1),
      p2: vecFrom(p2),
      gap,
      ...(text ? { text } : {}),
    };
    const count =
      name === "Dim"
        ? addAnnotation({ kind: "dim_linear", ...base })
        : name === "DimAligned"
          ? addAnnotation({ kind: "dim_aligned", ...base })
          : addAnnotation({ kind: "dim_rotated", ...base, angle: num(["Angle"], 0) });
    log("result", `${name}: dimension added (${count} annotation(s)).`);
    return true;
  }
  if (name === "DimAngle") {
    const vertex = vec(["Vertex", "Center", "Base"], cursorPos);
    const point1 = vec(["Point1", "From"], [vertex[0] + 10, vertex[1], vertex[2]]);
    const point2 = vec(["Point2", "To"], [vertex[0], vertex[1] + 10, vertex[2]]);
    addAnnotation({
      kind: "dim_angle",
      id: uid("ann"),
      vertex: vecFrom(vertex),
      p1: vecFrom(point1),
      p2: vecFrom(point2),
    });
    log("result", "DimAngle: angular dimension added.");
    return true;
  }
  if (name === "DimRadius") {
    const center = centerVec(cursorPos);
    const edge = vec(["Point", "Edge", "RadiusPoint"], [center[0] + 5, center[1], center[2]]);
    addAnnotation({
      kind: "dim_radius",
      id: uid("ann"),
      center: vecFrom(center),
      point: vecFrom(edge),
    });
    log("result", "DimRadius: radius dimension added.");
    return true;
  }
  if (name === "DimDiameter") {
    const center = centerVec(cursorPos);
    const point1 = vec(["Point1"], [center[0] - 5, center[1], center[2]]);
    const point2 = vec(["Point2"], [center[0] + 5, center[1], center[2]]);
    addAnnotation({
      kind: "dim_diameter",
      id: uid("ann"),
      center: vecFrom(center),
      points: [vecFrom(point1), vecFrom(point2)],
    });
    log("result", "DimDiameter: diameter dimension added.");
    return true;
  }
  if (name === "DimOrdinate") {
    const axisRaw = (findOptString(options, ["Axis"]) ?? "x").toLowerCase();
    const axis: "x" | "y" | "z" = axisRaw === "y" ? "y" : axisRaw === "z" ? "z" : "x";
    const fallback = axis === "y" ? cursorPos[1] : axis === "z" ? cursorPos[2] : cursorPos[0];
    addAnnotation({
      kind: "dim_ordinate",
      id: uid("ann"),
      axis,
      coordinate: num(["Coordinate", "Coord"], fallback),
    });
    log("result", `DimOrdinate: ordinate dimension on ${axis} added.`);
    return true;
  }
  if (name === "DimArea" || name === "DimVolume") {
    const bounds = selectedBounds();
    if (!bounds) {
      log("info", `${name}: no geometry in the scene.`);
      return true;
    }
    const { min, max } = bounds;
    const rectangle: Vec3[] = [
      { x: min[0], y: min[1], z: min[2] },
      { x: max[0], y: min[1], z: min[2] },
      { x: max[0], y: max[1], z: min[2] },
      { x: min[0], y: max[1], z: min[2] },
    ];
    if (name === "DimArea") {
      addAnnotation({ kind: "dim_area", id: uid("ann"), boundary: rectangle });
    } else {
      addAnnotation({
        kind: "dim_volume",
        id: uid("ann"),
        boundary: [
          ...rectangle,
          { x: min[0], y: min[1], z: max[2] },
          { x: max[0], y: min[1], z: max[2] },
          { x: max[0], y: max[1], z: max[2] },
          { x: min[0], y: max[1], z: max[2] },
        ],
      });
    }
    log("result", `${name}: annotation added.`);
    return true;
  }
  if (name === "DimCurveLength") {
    const curve = resolveSelectedCurve();
    if (!curve) {
      log("info", "DimCurveLength: select a curve first.");
      return true;
    }
    addAnnotation({ kind: "dim_curve_length", id: uid("ann"), curve: clone(curve) });
    log("result", "DimCurveLength: curve length dimension added.");
    return true;
  }
  if (name === "Leader") {
    const point = vec(["Point", "From"], cursorPos);
    const text = findOptString(options, ["Text", "Note"]) ?? "Note";
    addAnnotation({
      kind: "leader",
      id: uid("ann"),
      points: [
        vecFrom(point),
        vecFrom([point[0] + 5, point[1] + 3, point[2]]),
        vecFrom([point[0] + 15, point[1] + 3, point[2]]),
      ],
      text,
    });
    log("result", `Leader: “${text}” added.`);
    return true;
  }
  if (name === "Text") {
    const point = vec(["Point", "Insertion"], cursorPos);
    const value = findOptString(options, ["Text", "Value"]) ?? "Text";
    addAnnotation({
      kind: "text",
      id: uid("ann"),
      value,
      insertion: vecFrom(point),
      height: num(["Height"], 1),
    });
    log("result", `Text: “${value}” added.`);
    return true;
  }
  if (name === "Dot") {
    const label = findOptString(options, ["Text"])?.trim();
    const coords = findOptString(options, ["Point"])?.split(",").map(v => v.trim() === "" ? NaN : Number(v));
    if (!label || coords?.length !== 3 || !coords.every(Number.isFinite)) {
      log("info", "Dot: enter text and pick a viewport point, or provide both Text and a finite Point.");
      return true;
    }
    addAnnotation({
      kind: "dot", id: uid("ann"), position: vecFrom(coords as Pt),
      radius: num(["Radius"], 0.25), text: label,
    });
    log("result", "Dot: label added.");
    return true;
  }
  if (name === "Hatch") {
    const boundaryCurve = resolveSelectedCurves()[0];
    let boundary: Vec3[] = [];
    if (boundaryCurve) {
      boundary = boundaryCurve.points.map((p) => ({ x: p.x, y: p.y, z: p.z }));
    } else {
      const bounds = selectedBounds();
      if (bounds) {
        const { min, max } = bounds;
        boundary = [
          { x: min[0], y: min[1], z: min[2] },
          { x: max[0], y: min[1], z: min[2] },
          { x: max[0], y: max[1], z: min[2] },
          { x: min[0], y: max[1], z: min[2] },
        ];
      }
    }
    if (boundary.length < 3) {
      log("info", "Hatch: select a closed curve or a mesh first.");
      return true;
    }
    const count = addAnnotation({
      kind: "hatch",
      id: uid("ann"),
      boundary,
      spacing: num(["Spacing"], hatchSpacingRef.current),
      angleDeg: num(["Angle"], 45),
      cross: (findOptString(options, ["Cross"]) ?? "false").toLowerCase() === "true",
    });
    log("result", `Hatch: pattern added (${count} annotation(s)).`);
    return true;
  }
  if (name === "HatchScale") {
    const factor = Math.max(0.01, num(["Scale", "Factor"], 2));
    hatchSpacingRef.current = Math.max(0.01, hatchSpacingRef.current * factor);
    let hatches = 0;
    const next = annotationsRef.current.map((annotation) => {
      if (annotation.kind !== "hatch") return annotation;
      hatches += 1;
      return { ...annotation, spacing: Math.max(0.01, (annotation.spacing ?? 1) * factor) };
    });
    annotationsRef.current = next;
    commit({ annotations: next });
    log("result", `HatchScale: ${hatches} hatch pattern(s) scaled ×${fmt2(factor)}.`);
    return true;
  }
  if (name === "Centermark") {
    const center = centerVec(cursorPos);
    addAnnotation({
      kind: "centermark",
      id: uid("ann"),
      center: vecFrom(center),
      radius: num(["Radius"], 2),
      lineLength: num(["LineLength", "Length"], 3),
    });
    log("result", "Centermark: center mark added.");
    return true;
  }
  if (name === "RevCloud") {
    const from = vec(["From", "Point1", "Base"], cursorPos);
    const to = vec(["To", "Point2"], [from[0] + 20, from[1] + 10, from[2]]);
    addAnnotation({
      kind: "revcloud",
      id: uid("ann"),
      points: [
        { x: from[0], y: from[1], z: from[2] },
        { x: to[0], y: from[1], z: from[2] },
        { x: to[0], y: to[1], z: from[2] },
        { x: from[0], y: to[1], z: from[2] },
      ],
      convex: (findOptString(options, ["Convex"]) ?? "true").toLowerCase() !== "false",
      width: Math.abs(to[0] - from[0]),
      height: Math.abs(to[1] - from[1]),
    });
    log("result", "RevCloud: revision cloud added.");
    return true;
  }
  if (name === "Make2D") {
    const rawView = (findOptString(options, ["View", "Direction"]) ?? "top").toLowerCase();
    const view: Make2DView =
      rawView === "front" || rawView === "right" || rawView === "perspective" || rawView === "4view"
        ? rawView
        : "top";
    const includeHidden =
      (findOptString(options, ["IncludeHidden", "Hidden"]) ?? "false").toLowerCase() === "true";
    const source = draftingVisibleGeometry(allMeshesNow(), sceneCurvesRef.current, layersRef.current,
      hiddenMeshIdsRef.current, hiddenCurveIdsRef.current);
    const output = computeMake2D(source.meshes, source.curves, view, includeHidden);
    addGeneratedCurves(`Make2D (${view})`, output.curves);
    log(
      "result",
      `Make2D: ${output.visibleCount} visible / ${output.hiddenCount} hidden segment(s).`,
    );
    return true;
  }
  if (name === "Contour") {
    const source = draftingVisibleGeometry(allMeshesNow(), sceneCurvesRef.current, layersRef.current,
      hiddenMeshIdsRef.current, hiddenCurveIdsRef.current);
    addGeneratedCurves(
      "Contour",
      computeContourCurves(source.meshes, num(["Spacing", "Interval"], 1), vecFrom(vec(["Normal", "Direction"], [0, 0, 1]))),
    );
    return true;
  }
  if (name === "Section") {
    const source = draftingVisibleGeometry(allMeshesNow(), sceneCurvesRef.current, layersRef.current,
      hiddenMeshIdsRef.current, hiddenCurveIdsRef.current);
    addGeneratedCurves(
      "Section",
      computeSectionCurves(
        source.meshes,
        vecFrom(vec(["Origin", "Point", "Base"], [0, 0, 0])),
        vecFrom(vec(["Normal", "Direction"], [0, 0, 1])),
      ),
    );
    return true;
  }
  if (name === "Silhouette") {
    const source = draftingVisibleGeometry(allMeshesNow(), sceneCurvesRef.current, layersRef.current,
      hiddenMeshIdsRef.current, hiddenCurveIdsRef.current);
    addGeneratedCurves(
      "Silhouette",
      computeSilhouetteCurves(source.meshes, vecFrom(vec(["Direction", "Light"], [0, 0, -1]))),
    );
    return true;
  }
  if (name === "Layout" || name === "LayoutProperties" || name === "PrintPreview") {
    // Bare Layout reopens the saved sheet; the catalog's A3 is not a user edit.
    const paper = rawArgs.trim() && findOptString(options, ["PaperSize"])?.toUpperCase();
    if (paper === "A4" || paper === "A3" || paper === "A1") {
      commandLayout.write((prev) => ({ ...prev, paperSize: paper }));
    }
    commandLayout.show(true);
    log("result", `${name}: paper-space Layout sheet open.`);
    return true;
  }
  if (name === "Detail") {
    const rawView = (findOptString(options, ["View"]) ?? "top").toLowerCase();
    const view = rawView === "front" || rawView === "right" || rawView === "perspective" ? rawView : "top";
    const scale = Math.max(1, num(["Scale"], 100));
    commandLayout.write((prev) => ({
      ...prev,
      details: [
        ...prev.details,
        { id: uid("detail"), name: `Detail ${prev.details.length + 1}`, view, scale },
      ],
    }));
    commandLayout.show(true);
    log("result", `Detail: added ${view} viewport at 1:${scale}.`);
    return true;
  }
  if (name === "SelDim") {
    selectAnnotationKinds("SelDim", [
      "dim_chain",
      "dim_linear",
      "dim_aligned",
      "dim_rotated",
      "dim_angle",
      "dim_radius",
      "dim_diameter",
      "dim_ordinate",
      "dim_area",
      "dim_volume",
      "dim_curve_length",
    ]);
    return true;
  }
  if (name === "SelDot") {
    selectAnnotationKinds("SelDot", ["dot"]);
    return true;
  }
  if (name === "SelText") {
    selectAnnotationKinds("SelText", ["text"]);
    return true;
  }
  if (name === "SelHatch") {
    selectAnnotationKinds("SelHatch", ["hatch"]);
    return true;
  }
  if (name === "SelLeader") {
    selectAnnotationKinds("SelLeader", ["leader"]);
    return true;
  }
  if (name === "ClearAnnotations") {
    annotationsRef.current = [];
    selectedAnnotationIdRef.current = null;
    setSelectedAnnotationId(null);
    commit({ annotations: [] });
    log("result", "ClearAnnotations: all drafting annotations removed.");
    return true;
  }
  return false;
}
