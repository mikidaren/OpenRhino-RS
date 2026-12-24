import type { LayerStateEntry } from "../rhino/layerStates";
import type { NamedViewBookmark } from "../components/NamedViewsPopover";
import type { CurveData, SubObjectSelection, TriMeshData } from "../types/blueprint";
import type { CurveTransformOptions, DocSnapshot, LayerState, Pt } from "./types";
import { setLayerMask } from "./layerMasks";
import { findOptString, rgbCss, uid } from "./sceneHelpers";

export type CapturedCamera = {
  position: [number, number, number];
  target: [number, number, number];
};

export type PendingExplicitEdit = { session: object; name: string; cancelled: boolean };

export type RestoreCameraSignal = {
  seq: number;
  position: [number, number, number];
  target: [number, number, number];
};

export type LegacySnapshot = Omit<DocSnapshot, "exactRegistry" | "sceneMeshes" | "sceneCurves"> & {
  lastCreatedIds: string[];
};

const DEFAULT_LAYER_RGB: [number, number, number] = [170, 182, 194];

function parseHexRgb(hex: string): [number, number, number] | null {
  const m = hex.trim().match(/^#([0-9a-f]{6})$/i);
  if (!m) return null;
  const n = Number.parseInt(m[1] as string, 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

export function collectLayerStateEntries(
  layers: readonly LayerState[],
  meshes: readonly TriMeshData[],
  curves: readonly CurveData[],
): LayerStateEntry[] {
  const names: string[] = [];
  const seen = new Set<string>();
  const note = (name: string): void => {
    if (!seen.has(name)) {
      seen.add(name);
      names.push(name);
    }
  };
  layers.forEach((l) => note(l.name));
  meshes.forEach((m) => note(m.layer || "Default"));
  curves.forEach((c) => {
    if (c.id) note(c.layer || "Default");
  });
  return names.map((name) => {
    const known = layers.find((l) => l.name === name);
    return {
      name,
      visible: !known?.layerHidden,
      locked: !!known?.layerLocked,
      color: rgbCss(known?.color ?? DEFAULT_LAYER_RGB),
    };
  });
}

export interface LayerStateApplyInput {
  entries: readonly LayerStateEntry[];
  only?: "visibility" | "lock";
  meshes: readonly TriMeshData[];
  curves: readonly CurveData[];
  layers: readonly LayerState[];
  hiddenMeshIds: readonly string[];
  hiddenCurveIds: readonly string[];
  lockedMeshIds: readonly string[];
  lockedCurveIds: readonly string[];
  selectedMeshIds: readonly string[];
  selectedCurveIds: readonly string[];
}

export function buildLayerStateApplyPatch(input: LayerStateApplyInput) {
  const { entries, only, meshes, curves } = input;
  const nextLayers = input.layers.map((l) => ({ ...l }));
  const hiddenMeshes = new Set(input.hiddenMeshIds);
  const hiddenCurves = new Set(input.hiddenCurveIds);
  const lockedMeshes = new Set(input.lockedMeshIds);
  const lockedCurves = new Set(input.lockedCurveIds);
  for (const entry of entries) {
    const color = parseHexRgb(entry.color);
    const idx = nextLayers.findIndex((l) => l.name === entry.name);
    if (idx >= 0) {
      if (color && !only) nextLayers[idx] = { ...nextLayers[idx]!, color };
    } else {
      nextLayers.push({ name: entry.name, color: color ?? DEFAULT_LAYER_RGB });
    }
    const meshIds = meshes.filter((m) => (m.layer || "Default") === entry.name).map((m) => m.id);
    const curveIds = curves
      .filter((c) => (c.layer || "Default") === entry.name && c.id)
      .map((c) => c.id as string);
    const layer = nextLayers[idx >= 0 ? idx : nextLayers.length - 1]!;
    const members = { meshIds, curveIds };
    if (only !== "lock") {
      setLayerMask(layer, "layerHidden", members, { meshIds: hiddenMeshes, curveIds: hiddenCurves }, !entry.visible);
    }
    if (only !== "visibility") {
      setLayerMask(layer, "layerLocked", members, { meshIds: lockedMeshes, curveIds: lockedCurves }, entry.locked);
    }
  }
  return {
    layers: nextLayers,
    hiddenMeshIds: [...hiddenMeshes],
    hiddenCurveIds: [...hiddenCurves],
    lockedMeshIds: [...lockedMeshes],
    lockedCurveIds: [...lockedCurves],
    selectedMeshIds: input.selectedMeshIds.filter((id) => !hiddenMeshes.has(id) && !lockedMeshes.has(id)),
    selectedCurveIds: input.selectedCurveIds.filter((id) => !hiddenCurves.has(id) && !lockedCurves.has(id)),
  };
}

export function parseLayerStateCommandArgs(
  rawName: string,
  rawArgs: string,
  options?: Record<string, string>,
): { cmd: string; displayName: string; argName: string; action: string; newName: string } | null {
  const cmd = rawName.trim().toLowerCase().replace(/^_+/, "");
  if (cmd !== "layerstatemanager" && cmd !== "savelayerstate" && cmd !== "restorelayerstate") {
    return null;
  }
  const opt = (aliases: string[]): string => (options ? findOptString(options, aliases) : "") ?? "";
  let argName = opt(["Name", "State", "LayerState", "LayerStateName"]);
  if (!argName) {
    let rest = (rawArgs ?? "").trim();
    rest = rest.replace(new RegExp(`^!?${cmd}\\s+`, "i"), "").trim();
    const named = /\b(?:name|state)\s*=\s*("[^"]+"|'[^']+'|\S+)/i.exec(rest);
    if (named?.[1]) {
      argName = named[1].replace(/^["']|["']$/g, "");
    } else {
      const bare = rest.replace(/\s+\w+=\S+$/, "").trim();
      argName = bare.replace(/^["']|["']$/g, "").trim();
    }
  }
  const actionOpt = opt(["Action", "Mode"]).trim().toLowerCase();
  const canonical: Record<string, string> = {
    layerstatemanager: "LayerStateManager",
    savelayerstate: "SaveLayerState",
    restorelayerstate: "RestoreLayerState",
  };
  const action =
    actionOpt ||
    (cmd === "savelayerstate" ? "save" : cmd === "restorelayerstate" ? "restore" : argName ? "restore" : "open");
  return {
    cmd,
    displayName: canonical[cmd] as string,
    argName,
    action,
    newName: opt(["NewName", "NewStateName", "To"]),
  };
}

export function nextDefaultLayerStateName(existing: readonly { name: string }[]): string {
  let n = existing.length + 1;
  const taken = new Set(existing.map((s) => s.name.toLowerCase()));
  while (taken.has(`layer state ${n}`)) n += 1;
  return `Layer State ${n}`;
}

export function pickFallbackCurve(
  picked: CurveData | undefined,
  sceneCurves: readonly CurveData[],
  hiddenCurveIds: readonly string[],
  lastCurve: CurveData | null,
  blueprintCurves: readonly CurveData[],
): CurveData | null {
  if (picked) return picked;
  const hidden = new Set(hiddenCurveIds);
  const curves = sceneCurves.filter((c) => !hidden.has(c.id ?? ""));
  return lastCurve ?? curves[curves.length - 1] ?? blueprintCurves[blueprintCurves.length - 1] ?? null;
}

export function nextUniqueObjectName(
  base: string,
  existingNames: Iterable<string | undefined>,
  seqMap: Record<string, number>,
  seqKey: string,
): string {
  const existing = new Set(existingNames);
  let n = (seqMap[seqKey] ?? 0) + 1;
  let candidate = n <= 1 ? base : `${base} ${n}`;
  while (existing.has(candidate)) {
    n += 1;
    candidate = `${base} ${n}`;
  }
  seqMap[seqKey] = n;
  return candidate;
}

export function resolveCurveTransformOptions(
  cmdName: string,
  vec: (aliases: string[], fallback: Pt) => Pt,
): CurveTransformOptions {
  switch (cmdName) {
    case "Mirror":
      return {
        mirrorNormal: vec(["Normal", "PlaneNormal"], [0, 0, 1]),
        pivot: vec(["Point", "Center", "Origin", "Pivot"], [0, 0, 0]),
      };
    default:
      return {};
  }
}

export interface BakedTransformInput {
  sources: readonly TriMeshData[];
  sceneMeshes: readonly TriMeshData[];
  hiddenMeshIds: readonly string[];
  activeLayer: string;
  transform: (m: TriMeshData) => TriMeshData;
  mode: "replace" | "copy";
}

export function buildBakedTransformedMeshes(
  input: BakedTransformInput,
): { sceneMeshes: TriMeshData[]; hiddenMeshIds: string[]; newIds: string[] } {
  let nextScene = [...input.sceneMeshes];
  const nextHidden = [...input.hiddenMeshIds];
  const newIds: string[] = [];
  for (const source of input.sources) {
    const transformed = input.transform(source);
    transformed.layer = source.layer || input.activeLayer;
    if (input.mode === "copy") {
      transformed.id = uid("mesh");
      transformed.name = `${source.name}_Copy`;
      nextScene.push(transformed);
      newIds.push(transformed.id);
    } else if (nextScene.some((m) => m.id === source.id)) {
      transformed.id = source.id;
      nextScene = nextScene.map((m) => (m.id === source.id ? transformed : m));
      newIds.push(source.id);
    } else {
      transformed.id = uid("mesh");
      transformed.name = source.name;
      nextScene.push(transformed);
      if (!nextHidden.includes(source.id)) nextHidden.push(source.id);
      newIds.push(transformed.id);
    }
  }
  return { sceneMeshes: nextScene, hiddenMeshIds: nextHidden, newIds };
}

export function createNamedViewBookmark(
  name: string,
  cam: CapturedCamera,
  existingCount: number,
): NamedViewBookmark {
  return {
    id: uid("nv"),
    name: name.trim() || `View ${existingCount + 1}`,
    position: cam.position,
    target: cam.target,
    createdAt: Date.now(),
  };
}

export function saveNamedViewsToStorage(storageKey: string, next: NamedViewBookmark[]): void {
  try {
    window.localStorage.setItem(storageKey, JSON.stringify(next));
  } catch {
    /* localStorage may be unavailable (private mode) — bookmarks stay in memory. */
  }
}

export interface CourtyardPairInput {
  tomoAIOpen: boolean;
  selectedMeshIds: readonly string[];
  selectedCurveIds: readonly string[];
  groupEditCtx: unknown;
  subObjectSelection: SubObjectSelection | null;
  nativeSubDSelection: readonly unknown[];
  hiddenCurveIds: readonly string[];
  blockInstances: readonly { objectIds: readonly string[] }[];
  sceneCurves: readonly CurveData[];
}

export function findCourtyardCurvePair(input: CourtyardPairInput): CurveData[] | undefined {
  if (
    !input.tomoAIOpen ||
    input.selectedMeshIds.length ||
    input.selectedCurveIds.length !== 2 ||
    input.groupEditCtx ||
    input.subObjectSelection ||
    input.nativeSubDSelection.length ||
    input.selectedCurveIds.some(
      (id) => input.hiddenCurveIds.includes(id) || input.blockInstances.some((b) => b.objectIds.includes(id)),
    )
  ) {
    return undefined;
  }
  const pair = input.sceneCurves.filter((c) => c.id && input.selectedCurveIds.includes(c.id));
  return pair.length === 2 && pair[0]!.id !== pair[1]!.id ? pair : undefined;
}
