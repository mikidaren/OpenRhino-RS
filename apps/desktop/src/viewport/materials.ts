import * as THREE from "three";
import { applyEditVeilToMaterial, EDIT_VEIL_EDGE_COLOR, EDIT_VEIL_EDGE_OPACITY } from "./editIsolationStyle";
import type {
  ArchObjectProps,
  CurveData,
  DisplayMode,
  HeatmapMetadata,
  RhinoOptionsState,
  TriMeshData,
} from "../types/blueprint";
import { getArchMaterial } from "../rhino/arch";
import { createAnalysisMaterial, isAnalysisShaderMode } from "./analysisModes";
import {
  AMBER,
  ARTISTIC_CLAY,
  ARTISTIC_EDGE,
  CONCEPT_CLAY,
  CONCEPT_EDGE,
  CYAN,
  LOCKED_GRAY,
  MONOCHROME_CLAY,
  MONOCHROME_EDGE,
  SELECTION_YELLOW,
  meshColor,
  parseColorSafe,
} from "./constants";
import { applyUvMapping, buildMappingWidget } from "./uvMapping";
import type { UvMappingMode } from "./uvMapping";
import { packPositions, surveyAnchor } from "./surveyMesh";
import { attachSurfaceFinish } from "./surfaceFinish";

export type { UvMappingMode } from "./uvMapping";

const ink: Partial<Record<DisplayMode, THREE.ColorRepresentation>> = {
  technical: "#1a202c", pen: "#231f1a", artistic: ARTISTIC_EDGE,
  monochrome: MONOCHROME_EDGE, concept: CONCEPT_EDGE,
};
const inkOpacity: Partial<Record<DisplayMode, number>> = {
  technical: 0.92, pen: 0.95, artistic: 0.85, monochrome: 0.9, concept: 0.95,
};

interface SelectionRecord {
  id: string;
  setSelected: (selected: boolean) => void;
}

/** Build once per model generation. Selection changes visit only added/removed IDs. */
export function selectionUpdater(records: readonly SelectionRecord[]) {
  const byId = new Map<string, SelectionRecord[]>();
  for (const record of records) {
    const rows = byId.get(record.id);
    if (rows) rows.push(record);
    else byId.set(record.id, [record]);
  }
  let previous = new Set<string>();
  return (ids: readonly string[]) => {
    const next = new Set(ids);
    for (const id of previous) {
      if (!next.has(id)) byId.get(id)?.forEach(record => record.setSelected(false));
    }
    for (const id of next) {
      if (!previous.has(id)) byId.get(id)?.forEach(record => record.setSelected(true));
    }
    previous = next;
  };
}

export interface MeshRecord extends SelectionRecord {
  /** Ordinary authored edges only. Never a pick proxy or a selection overlay. */
  orbitEdge?: THREE.LineSegments;
  displayEdge?: THREE.LineSegments;
  object: THREE.Mesh;
  /** Geometry bounds are local. Apply object.matrixWorld for scene coordinates. */
  box: THREE.Box3;
}

export interface CurveRecord extends SelectionRecord {
  object: THREE.Object3D;
  points: [number, number, number][];
  box: THREE.Box3;
  closed: boolean;
}

/**
 * Resolve per-vertex RGB colors from camelCase (`vertexColors`, browser
 * plugins) or snake_case (`vertex_colors`, Rust wire payloads). Returns the
 * array only when it is a non-empty array matching `positions.length`.
 */
export function resolveVertexColors(
  mesh: TriMeshData,
): [number, number, number][] | null {
  const vc =
    mesh.vertexColors ??
    (mesh as { vertex_colors?: [number, number, number][] }).vertex_colors;
  if (Array.isArray(vc) && vc.length === mesh.positions.length && vc.length > 0) {
    return vc;
  }
  return null;
}

/** Resolve heatmap metadata from camelCase or snake_case wire fields. */
export function resolveHeatmapMeta(mesh: TriMeshData): HeatmapMetadata | null {
  const raw =
    mesh.heatmapMeta ??
    (mesh as { heatmap_meta?: HeatmapMetadata }).heatmap_meta;
  if (!raw || typeof raw !== "object") return null;
  const minValue = Number(raw.minValue);
  const maxValue = Number(raw.maxValue);
  if (!Number.isFinite(minValue) || !Number.isFinite(maxValue)) return null;
  return {
    title: typeof raw.title === "string" && raw.title ? raw.title : mesh.name || "Heatmap",
    unit: typeof raw.unit === "string" ? raw.unit : "",
    minValue,
    maxValue,
    palette: typeof raw.palette === "string" && raw.palette ? raw.palette : "depthmapx",
  };
}

const VERTEX_COLOR_MODES: ReadonlySet<DisplayMode> = new Set([
  "shaded",
  "rendered",
  "ghosted",
  "xray",
  "concept",
  "wireframe",
]);

/* Build one scene mesh (geometry + per-display-mode material + edge overlay)
   and add it (plus its optional edge lines) to the model group. */
export function buildSceneMesh(args: {
  standalone?: boolean;
  exactOrigin?: [number,number,number];
  model: THREE.Group;
  mesh: TriMeshData;
  meshIndex: number;
  displayMode: DisplayMode;
  isLocked: boolean;
  isSelected: boolean;
  dimmed?: boolean;
  archProps: ArchObjectProps | undefined;
  displayOverrides: RhinoOptionsState["displayOverrides"];
  /** Rhino 6 UV mapping for this mesh (resolved from App `uvMappings`). */
  uvMapping?: UvMappingMode;
  /** Show the wireframe mapping-widget gizmo for this mesh. */
  mappingWidgetVisible?: boolean;
  /** Detached Blueprint preview may transfer immutable GPU buffers to a fresh draw wrapper. */
  reuseGeometry?: {surface: THREE.BufferGeometry; edge?: THREE.BufferGeometry};
}): MeshRecord {
  const { model, mesh, meshIndex, displayMode, isLocked, archProps, dimmed } = args;
  const overrides = args.displayOverrides;
  const geo = args.reuseGeometry?.surface ?? new THREE.BufferGeometry();
  // A render-only translation, never applied to authored geometry or snapshots.
  const anchor = args.exactOrigin ?? (args.standalone && (displayMode === "shaded" || displayMode === "wireframe") &&
    !mesh.bakeSource && !args.uvMapping && !resolveVertexColors(mesh) && !resolveHeatmapMeta(mesh) &&
    (!archProps?.materialId || archProps.materialId === "default")
    ? surveyAnchor(mesh) : undefined);
  const vcols = resolveVertexColors(mesh);
  if (!args.reuseGeometry) {
    const pos = packPositions(mesh.positions, anchor);
    geo.setAttribute("position", new THREE.BufferAttribute(pos, 3));
    if (mesh.normals && mesh.normals.length === mesh.positions.length && mesh.normals.length > 0) {
      const nor = new Float32Array(mesh.normals.length * 3);
      mesh.normals.forEach((n, i) => {
        nor[i * 3] = n[0];
        nor[i * 3 + 1] = n[1];
        nor[i * 3 + 2] = n[2];
      });
      geo.setAttribute("normal", new THREE.BufferAttribute(nor, 3));
    } else {
      geo.computeVertexNormals();
    }
    if (mesh.indices && mesh.indices.length > 0) {
      geo.setIndex(mesh.indices.slice());
    }
    geo.computeBoundingBox();
    // Three recomputes the entire box inside computeBoundingSphere. This
    // geometry has packed Float32 positions and no morph targets, so reuse
    // the box and keep the same exact radius (including unindexed vertices).
    const center = geo.boundingBox!.getCenter(new THREE.Vector3());
    const point = new THREE.Vector3();
    let maxRadiusSq = 0;
    for (let i = 0; i < pos.length; i += 3) {
      maxRadiusSq = Math.max(maxRadiusSq, center.distanceToSquared(point.fromArray(pos, i)));
    }
    geo.boundingSphere = new THREE.Sphere(center, Math.sqrt(maxRadiusSq));
    if (args.uvMapping) {
      applyUvMapping(geo, args.uvMapping);
    }

    /* Scientific per-vertex heatmap colors (Wave Q-25B): attach a Three.js
       `color` attribute whenever the mesh carries valid vertex colors. The
       material only *uses* them in color modes (below); clay/ink modes keep
       `vertexColors: false` so maquettes stay crisp and uniform. */
    if (vcols) {
      const colArr = new Float32Array(vcols.length * 3);
      /* Vertex colors arrive as sRGB bytes; Three.js expects linear working
         space. Convert explicitly via THREE.Color so heatmaps are not
         double-gamma washed out. */
      const tmp = new THREE.Color();
      vcols.forEach((c, i) => {
        const rgb: [number, number, number] = [0, 0, 0];
        for (let ch = 0; ch < 3; ch++) {
          const raw = c?.[ch];
          rgb[ch] = Number.isFinite(raw)
            ? Math.max(0, Math.min(255, raw as number)) / 255
            : 0;
        }
        tmp.setRGB(rgb[0], rgb[1], rgb[2], THREE.SRGBColorSpace);
        colArr[i * 3] = tmp.r;
        colArr[i * 3 + 1] = tmp.g;
        colArr[i * 3 + 2] = tmp.b;
      });
      geo.setAttribute("color", new THREE.BufferAttribute(colArr, 3));
    }
  }
  const useVertexColors = vcols !== null && VERTEX_COLOR_MODES.has(displayMode);

  const baseColor = meshColor(mesh.color);

  /* Mesh-authored PBR from the Rust TriMesh (optional fields). Clamped to
     valid PBR ranges; `undefined` when the mesh does not specify a value,
     so per-display-mode / arch-preset fallbacks below still apply. */
  const clamp01 = (value: number): number => Math.max(0, Math.min(1, value));
  const meshOpacity =
    typeof mesh.opacity === "number" && Number.isFinite(mesh.opacity) ? clamp01(mesh.opacity) : undefined;
  const meshRoughness =
    typeof mesh.roughness === "number" && Number.isFinite(mesh.roughness)
      ? clamp01(mesh.roughness)
      : undefined;
  const meshMetalness =
    typeof mesh.metalness === "number" && Number.isFinite(mesh.metalness)
      ? clamp01(mesh.metalness)
      : undefined;

  /* Shaded/Rendered share one surface resolution: clamped finite custom
     override > authored mesh PBR > a real (non-default) authored preset >
     matte (.8 / 0 / 1). `getArchMaterial` is total — an unknown or missing id
     falls back to the synthetic "default" placeholder, which is not a real
     preset: it supplies no PBR and never overrides the authored mesh colour.
     Other display modes skip this resolution entirely. */
  const surfaceMode = displayMode === "shaded" || displayMode === "rendered";
  const archDef = surfaceMode ? getArchMaterial(archProps?.materialId) : undefined;
  const preset = archDef !== undefined && archDef.id !== "default" ? archDef : undefined;
  const finiteOrUndefined = (value: number | undefined): number | undefined =>
    typeof value === "number" && Number.isFinite(value) ? clamp01(value) : undefined;
  const customRoughness = surfaceMode ? finiteOrUndefined(archProps?.customRoughness) : undefined;
  const customMetalness = surfaceMode ? finiteOrUndefined(archProps?.customMetalness) : undefined;
  const customOpacity = surfaceMode ? finiteOrUndefined(archProps?.customOpacity) : undefined;
  const customColor =
    surfaceMode && archProps?.customColor ? parseColorSafe(archProps.customColor, 0xffffff) : undefined;

  let color = baseColor.clone();
  let roughness = 0.52;
  let metalness = 0.22;
  let transparent = false;
  let opacity = 1;
  let depthWrite = true;
  let polygonOffset = false;
  let polygonOffsetFactor = 0;
  let polygonOffsetUnits = 0;
  let wireframe = false;
  let castShadow = false;
  let receiveShadow = false;

  if (displayMode === "wireframe") {
    wireframe = true;
    roughness = 0.85;
    metalness = 0.02;
  } else if (displayMode === "ghosted") {
    transparent = true;
    opacity = 0.28;
    depthWrite = false;
    roughness = 0.65;
    metalness = 0.05;
  } else if (displayMode === "xray") {
    transparent = true;
    opacity = 0.14;
    depthWrite = false;
    roughness = 0.4;
    metalness = 0.05;
  } else if (displayMode === "shaded") {
    /* Fast architectural shading: unassigned/opaque meshes read as matte
       massing (0.8 / 0). Finite authored mesh PBR wins over a meaningful
       (non-default) arch preset; the authored mesh colour is kept unless a
       custom colour is set. Transparency follows the effective opacity. */
    roughness = customRoughness ?? meshRoughness ?? preset?.roughness ?? 0.8;
    metalness = customMetalness ?? meshMetalness ?? preset?.metalness ?? 0;
    opacity = customOpacity ?? meshOpacity ?? preset?.opacity ?? 1;
    if (customColor) color = customColor;
    if (opacity < 1) {
      transparent = true;
      opacity = Math.max(0.08, Math.min(0.98, opacity));
      depthWrite = false;
    } else {
      opacity = 1;
    }
    /* Architectural soft shadows: solid shaded geometry casts crisp sun
       shadows onto ground plazas, while scientific heatmaps (vertex colors)
       only receive shadows so their colormap never self-shadows. */
    castShadow = !useVertexColors;
    receiveShadow = true;
  } else if (displayMode === "rendered") {
    /* PBR Architectural Render. Precedence: explicit custom settings, then
       finite authored mesh PBR, then a meaningful arch preset, then matte
       architectural defaults. Transparency derives from the effective
       opacity, never from a preset's `transparent` flag (so an explicit
       opaque override stays opaque). */
    roughness = customRoughness ?? meshRoughness ?? preset?.roughness ?? 0.8;
    metalness = customMetalness ?? meshMetalness ?? preset?.metalness ?? 0;
    opacity = customOpacity ?? meshOpacity ?? preset?.opacity ?? 1;
    transparent = opacity < 1;
    if (transparent) {
      opacity = Math.max(0.08, Math.min(0.98, opacity));
      depthWrite = false;
    } else {
      opacity = 1;
    }
    const hasAuthoredMeshPbr =
      meshRoughness !== undefined || meshMetalness !== undefined || meshOpacity !== undefined;
    const [red, green, blue] = mesh.color;
    const meshRgb = (red << 16) | (green << 8) | blue;
    const presetRgb = preset ? Number.parseInt(preset.color.slice(1), 16) : undefined;
    if (customColor) {
      color = customColor;
    } else if (preset && (!hasAuthoredMeshPbr || meshRgb === presetRgb)) {
      color = parseColorSafe(preset.color, 0xffffff);
    }
    /* Default/generic placeholder presets keep the authored mesh colour.
       Without arch props the mesh/layer colour also supplies the tint. */
    castShadow = true;
    receiveShadow = true;
  } else if (displayMode === "arctic") {
    /* Rhino iconic white-model maquette: matte plaster, soft shadows, no edges. */
    color = new THREE.Color("#f5f6f8");
    roughness = 0.94;
    metalness = 0.0;
    castShadow = true;
    receiveShadow = true;
  } else if (displayMode === "technical") {
    color = new THREE.Color("#fbfcfd");
    roughness = 0.95;
    metalness = 0.0;
  } else if (displayMode === "pen") {
    color = new THREE.Color("#f6f1e6");
    roughness = 0.95;
    metalness = 0.0;
  } else if (displayMode === "artistic") {
    /* Warm parchment look: soft matte warm-sepia clay (paper bg is set in
       Viewport3D); dark charcoal ink edges are added below. */
    color = new THREE.Color(ARTISTIC_CLAY);
    roughness = 0.92;
    metalness = 0.0;
  } else if (displayMode === "monochrome") {
    /* Crisp architectural white paper: neutral alabaster matte clay with a
       high-contrast ambient-occlusion feel (flat matte + fine dark edges). */
    color = new THREE.Color(MONOCHROME_CLAY);
    roughness = 0.96;
    metalness = 0.0;
  } else if (displayMode === "concept") {
    /* Rhino 9 Concept: smooth matte blue-gray ambient clay on the crisp
       #dce6f0 sky (backdrop set in Viewport3D); translucent authored meshes
       (glass) stay translucent so pavilion glazing still reads. Bold charcoal
       crease/silhouette edges are added below. */
    color = new THREE.Color(CONCEPT_CLAY);
    roughness = 0.9;
    metalness = 0.0;
    if (meshOpacity !== undefined && meshOpacity < 0.99) {
      transparent = true;
      opacity = Math.max(0.12, Math.min(0.85, meshOpacity));
      depthWrite = false;
    }
    castShadow = displayMode === "concept";
    receiveShadow = displayMode === "concept";
  }

  if (useVertexColors) {
    /* Three.js multiplies vertex colors by the material color, so reset to
       white BEFORE locked/selected tinting below — otherwise `mesh.color`
       (or an arch preset) would darken the scientific heatmap. */
    color = new THREE.Color(0xffffff);
    /* Matte response: studio overhead lights bleach scientific heatmaps
       white and crush colormap mid-tones when roughness/metalness stay
       glossy. */
    roughness = 0.9;
    metalness = 0.0;
    /* Keep scientific heatmaps opaque in normal modes (shaded / rendered /
       concept / wireframe) with negative polygonOffset so they never enter
       Three.js's transparent sort queue or get overpainted by taller
       semi-transparent architectural meshes. Ghosted/X-Ray stay translucent. */
    if (displayMode !== "ghosted" && displayMode !== "xray") {
      transparent = false;
      opacity = 1;
      depthWrite = true;
      polygonOffset = true;
      polygonOffsetFactor = -2;
      polygonOffsetUnits = -2;
    }
  }
  if (isLocked) {
    color.lerp(new THREE.Color(LOCKED_GRAY), 0.55);
    roughness = 0.9;
    metalness = 0.02;
  }
  const highlight = color.clone().lerp(new THREE.Color(SELECTION_YELLOW), 0.32);
  if (displayMode === "xray" && !isLocked) {
    color.lerp(new THREE.Color(0xffffff), 0.2);
    highlight.lerp(new THREE.Color(0xffffff), 0.2);
  }

  const mat: THREE.Material = isAnalysisShaderMode(displayMode)
    ? createAnalysisMaterial(displayMode)
    : new THREE.MeshStandardMaterial({
        color,
        roughness,
        metalness,
        side: THREE.DoubleSide,
        wireframe,
        transparent,
        opacity,
        depthWrite,
        polygonOffset,
        polygonOffsetFactor,
        polygonOffsetUnits,
        vertexColors: useVertexColors,
        /* Vertex heatmaps use a white color multiplier (set above) and must
           not be tone-mapped, so ACES shading can't shift analysis colors. */
        toneMapped: !useVertexColors,
        emissiveIntensity: 0,
      });
  const plainShader = mat.onBeforeCompile;
  const plainKey = mat.customProgramCacheKey;
  /* Rendered-only surface finish: never on selection/lock feedback, scientific
     heatmaps, translucent glass, or the generic placeholder arch material. */
  if (
    displayMode === "rendered" &&
    mat instanceof THREE.MeshStandardMaterial &&
    preset !== undefined &&
    vcols === null &&
    !useVertexColors &&
    !isLocked &&
    !transparent &&
    opacity >= 1
  ) {
    attachSurfaceFinish(mat, preset.id);
  }
  const finishShader = mat.onBeforeCompile;
  const finishKey = mat.customProgramCacheKey;
  if (dimmed) {
    applyEditVeilToMaterial(mat, false);
    castShadow = false;
  }
  const threeMesh = new THREE.Mesh(geo, mat);
  if (anchor) threeMesh.position.fromArray(anchor);
  threeMesh.name = mesh.name || mesh.id;
  threeMesh.userData.meshId = mesh.id;
  threeMesh.userData.meshIndex = meshIndex;
  threeMesh.castShadow = castShadow;
  threeMesh.receiveShadow = receiveShadow;
  model.add(threeMesh);
  /* Edge overlay per mode, honouring displayOverrides.showEdges/edgeOpacity.
     Rendered & Arctic hide edges except the selection highlight. */
  const edgeOpacityOverride = overrides && typeof overrides.edgeOpacity === "number" && Number.isFinite(overrides.edgeOpacity) ? overrides.edgeOpacity : undefined;
  const selectionOnly = (useVertexColors && overrides?.showEdges === false) || displayMode === "rendered" || displayMode === "arctic" || isAnalysisShaderMode(displayMode);
  const inkColor = ink[displayMode];
  const edgeColor = inkColor !== undefined ? new THREE.Color(inkColor)
    : isLocked ? new THREE.Color(0x77828d) : baseColor.clone().multiplyScalar(0.42);
  const selectedOpacity = displayMode === "ghosted" ? 0.85
    : displayMode === "xray" || displayMode === "wireframe" ? 0.95 : 1;
  const edgeOpacity = edgeOpacityOverride ?? inkOpacity[displayMode] ??
    (isLocked ? 0.55 : selectedOpacity === 1 ? 0.6 : selectedOpacity);
  let edge: THREE.LineSegments<THREE.BufferGeometry, THREE.LineBasicMaterial> | undefined;
  if (selectionOnly || overrides?.showEdges !== false) {
    const eMat = new THREE.LineBasicMaterial({
      color: dimmed ? EDIT_VEIL_EDGE_COLOR : edgeColor,
      transparent: true,
      opacity: dimmed ? EDIT_VEIL_EDGE_OPACITY : edgeOpacity,
      depthTest: true,
      depthWrite: !dimmed,
    });
    if (args.reuseGeometry?.edge) {
      edge = new THREE.LineSegments(args.reuseGeometry.edge,eMat);
    } else if (mesh.edges && mesh.edges.length >= 2) {
      const ePos = packPositions(mesh.edges, anchor);
      const eGeo = new THREE.BufferGeometry();
      eGeo.setAttribute("position", new THREE.BufferAttribute(ePos, 3));
      edge = new THREE.LineSegments(eGeo, eMat);
    } else {
      const eGeo = new THREE.EdgesGeometry(geo, 35);
      edge = new THREE.LineSegments(eGeo, eMat);
    }
    edge.name = `${threeMesh.name}__edges`;
    // A zero draw range still costs frustum tests, buffer uploads and render-list
    // entries. Hide the overlay too; keep its geometry for subsequent selections.
    edge.visible = !selectionOnly;
    if (selectionOnly) edge.geometry.setDrawRange(0, 0);
    else if (args.reuseGeometry?.edge) edge.geometry.setDrawRange(0, Infinity);
    if (anchor) {
      // The child follows the same world transform, including Gumball previews.
      edge.userData.edgeForMeshId = mesh.id;
      threeMesh.add(edge);
    } else model.add(edge);
  }
  /* Mapping widget gizmo (Rhino `MappingWidget`): wireframe projection
     volume sized to this mesh, only when a UV mapping is assigned. */
  if (args.mappingWidgetVisible && args.uvMapping && geo.boundingBox) {
    const widget = buildMappingWidget(
      geo.boundingBox,
      args.uvMapping,
      SELECTION_YELLOW,
    );
    widget.name = `${threeMesh.name}__mappingWidget`;
    model.add(widget);
  }
  const setSelected = (selected: boolean) => {
    if (isLocked) return;
    // Heatmaps keep their exact RGB multiplier; only the perimeter is highlighted.
    if (mat instanceof THREE.MeshStandardMaterial && !useVertexColors) {
      if (selected) {
        mat.color.copy(highlight);
        mat.emissive.setHex(SELECTION_YELLOW);
        mat.emissiveIntensity = 0.22;
        if (finishShader !== plainShader) {
          mat.onBeforeCompile = plainShader;
          mat.customProgramCacheKey = plainKey;
          mat.needsUpdate = true;
        }
      } else if (dimmed) {
        mat.color.copy(color);
        mat.emissive.setHex(0);
        mat.emissiveIntensity = 0;
        applyEditVeilToMaterial(mat, false);
      } else {
        mat.color.copy(color);
        mat.emissive.setHex(0);
        mat.emissiveIntensity = 0;
        if (finishShader !== plainShader) {
          mat.onBeforeCompile = finishShader;
          mat.customProgramCacheKey = finishKey;
          mat.needsUpdate = true;
        }
      }
    }
    if (edge) {
      if (selected) edge.material.color.setHex(SELECTION_YELLOW);
      else edge.material.color.copy(dimmed ? new THREE.Color(EDIT_VEIL_EDGE_COLOR) : edgeColor);
      edge.material.opacity = dimmed ? EDIT_VEIL_EDGE_OPACITY : selected ? selectedOpacity : edgeOpacity;
      if (selectionOnly) {
        edge.visible = selected && edge.userData.lodEdgeVisible !== false;
        edge.geometry.setDrawRange(0, selected ? Infinity : 0);
      }
    }
  };
  if (args.isSelected) setSelected(true);
  return {
    id: mesh.id, object: threeMesh, setSelected, displayEdge: edge,
    orbitEdge: args.standalone && displayMode === "shaded" && mesh.id && !mesh.bakeSource &&
      !anchor && !isLocked && !dimmed && !transparent && !preset && !args.uvMapping &&
      !vcols && !resolveHeatmapMeta(mesh) && mesh.edges?.length >= 2 ? edge : undefined,
    box: geo.boundingBox ? geo.boundingBox.clone() : new THREE.Box3(),
  };
}

/* Build one scene curve (line/loop + selection/lock colouring) and add it
   to the model group. Returns null for degenerate (<2 point) curves. */
export function buildSceneCurve(args: {
  model: THREE.Group;
  curve: CurveData;
  curveIndex: number;
  standalone?: boolean;
  isLockedCurve: boolean;
  isSelectedCurve: boolean;
  dimmed?: boolean;
}): CurveRecord | null {
  const { model, curve, curveIndex: ci, isLockedCurve, isSelectedCurve, dimmed = false } = args;
  if (!curve.points || curve.points.length < 2) return null;
  const curveId = curve.id || "curve_" + ci;
  // Rendering and marquee consume object-local coordinates; snap and export
  // still read the original world-space CurveData.
  const points = curve.points.map((p): [number, number, number] => [p.x, p.y, p.z]);
  const straight = curve.kind === "Line" && !curve.closed && points.length === 2;
  const discrete = args.standalone && curve.kind === "Polyline";
  const anchor = (straight || discrete) && !curve.bakeSource
    ? surveyAnchor({ positions: points, edges: [] }) : undefined;
  if (anchor) for (const p of points) {
    p[0] -= anchor[0]; p[1] -= anchor[1]; p[2] -= anchor[2];
  }
  const pts = points.map(p => new THREE.Vector3(...p));
  const geo = new THREE.BufferGeometry().setFromPoints(pts);
  geo.computeBoundingBox();
  const originalColor = dimmed ? EDIT_VEIL_EDGE_COLOR : isLockedCurve ? 0x64748b : ci % 2 === 0 ? CYAN : AMBER;
  const mat = new THREE.LineBasicMaterial({
    color: originalColor,
    transparent: true,
    opacity: dimmed ? EDIT_VEIL_EDGE_OPACITY : isLockedCurve ? 0.55 : 0.95,
    depthWrite: !dimmed,
  });
  const line =
    curve.closed && pts.length > 2 ? new THREE.LineLoop(geo, mat) : new THREE.Line(geo, mat);
  if (anchor) line.position.fromArray(anchor);
  line.name = `curve_${ci}_${curve.kind}`;
  line.userData.curveId = curve.id || "curve_" + ci;
  line.userData.curveIndex = ci;
  const setSelected = (selected: boolean) => {
    if (isLockedCurve) return;
    mat.color.setHex(selected ? SELECTION_YELLOW : originalColor);
    mat.opacity = dimmed ? EDIT_VEIL_EDGE_OPACITY : selected ? 1 : 0.95;
    line.renderOrder = selected ? 6 : 1;
  };
  line.renderOrder = 1;
  if (isSelectedCurve) setSelected(true);
  model.add(line);
  return {
    id: curveId,
    object: line,
    setSelected,
    points,
    box: geo.boundingBox ? geo.boundingBox.clone() : new THREE.Box3().setFromPoints(pts),
    closed: curve.closed,
  };
}
