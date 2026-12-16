import { readBrandPreference } from "../core/brandStorage";
/*
 * Rhino 9 Layer State Manager (pure TS, no React/DOM dependencies).
 *
 * A layer state snapshots `{ name, visible, locked, color }` for every
 * layer at a moment in time so visibility/lock/color arrangements can be
 * saved, restored, renamed, deleted and diffed — the browser equivalent
 * of Rhino's LayerStateManager. Two architectural presets ship built in:
 * "All Visible" (everything shown + unlocked) and "Structure Focus"
 * (structure/architecture layers shown + unlocked, everything else
 * hidden + locked). Saved states persist to localStorage when available
 * (an injectable storage keeps the module usable under tests / SSR).
 *
 * Colors are normalized to lowercase `#rrggbb`; `rgb(r, g, b)` and short
 * `#rgb` inputs (as produced by App's inspector) are accepted. All
 * functions are pure: inputs are never mutated and results are fresh
 * copies that share no references with their sources.
 */

export interface LayerStateEntry {
  name: string;
  visible: boolean;
  locked: boolean;
  color: string;
}

export interface SavedLayerState {
  name: string;
  createdAt: number;
  layers: LayerStateEntry[];
}

export type LayerStateField = "visible" | "locked" | "color";

export interface LayerStateDiffEntry {
  name: string;
  before: LayerStateEntry | null;
  after: LayerStateEntry | null;
  fields: LayerStateField[];
}

export interface LayerStateStorage {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
}

export const LAYER_STATE_STORAGE_KEY = "tomo3d.layerStates.v1";
export const ALL_VISIBLE_STATE_NAME = "All Visible";
export const STRUCTURE_FOCUS_STATE_NAME = "Structure Focus";
export const BUILT_IN_LAYER_STATE_NAMES: readonly string[] = [
  ALL_VISIBLE_STATE_NAME,
  STRUCTURE_FOCUS_STATE_NAME,
];

const FALLBACK_COLOR = "#aab6c2";
const STRUCTURE_PATTERN = /struct|arch|wall|column|beam|core|foundation|slab/i;

/** Normalize `#rgb`, `#rrggbb` or `rgb(r,g,b)` colors to lowercase `#rrggbb`. */
export function normalizeLayerColor(color: string): string {
  const v = color.trim().toLowerCase();
  if (/^#[0-9a-f]{6}$/.test(v)) return v;
  if (/^#[0-9a-f]{3}$/.test(v)) {
    return `#${v[1]}${v[1]}${v[2]}${v[2]}${v[3]}${v[3]}`;
  }
  const m = v.match(/^rgba?\(\s*(\d{1,3})\s*,\s*(\d{1,3})\s*,\s*(\d{1,3})/);
  if (m) {
    const parts = [Number(m[1]), Number(m[2]), Number(m[3])].map((n) =>
      Math.max(0, Math.min(255, Math.round(n))).toString(16).padStart(2, "0"),
    );
    return `#${parts.join("")}`;
  }
  return FALLBACK_COLOR;
}

function cleanName(name: string): string {
  return name.trim();
}

function entryKey(name: string): string {
  return name.trim().toLowerCase();
}

/** Deep-copy `layers` into normalized snapshot entries (first name wins). */
export function snapshotLayers(
  layers: readonly LayerStateEntry[],
): LayerStateEntry[] {
  const seen = new Set<string>();
  const out: LayerStateEntry[] = [];
  for (const layer of layers) {
    const name = cleanName(layer.name ?? "");
    if (!name) continue;
    const key = entryKey(name);
    if (seen.has(key)) continue;
    seen.add(key);
    out.push({
      name,
      visible: Boolean(layer.visible),
      locked: Boolean(layer.locked),
      color: normalizeLayerColor(typeof layer.color === "string" ? layer.color : ""),
    });
  }
  return out;
}

/** Build a saved state from the current layers (empty name -> "Layer State"). */
export function createLayerState(
  name: string,
  layers: readonly LayerStateEntry[],
  createdAt: number = Date.now(),
): SavedLayerState {
  return {
    name: cleanName(name) || "Layer State",
    createdAt: Number.isFinite(createdAt) ? createdAt : Date.now(),
    layers: snapshotLayers(layers),
  };
}

function cloneState(state: SavedLayerState): SavedLayerState {
  return {
    name: state.name,
    createdAt: state.createdAt,
    layers: state.layers.map((l) => ({ ...l })),
  };
}

function findStateIndex(states: readonly SavedLayerState[], name: string): number {
  const key = entryKey(name);
  return states.findIndex((s) => entryKey(s.name) === key);
}

/** Upsert `state` by (case-insensitive) name; replaces in place or appends. */
export function saveLayerState(
  states: readonly SavedLayerState[],
  state: SavedLayerState,
): SavedLayerState[] {
  const stored = cloneState({
    name: cleanName(state.name) || "Layer State",
    createdAt: Number.isFinite(state.createdAt) ? state.createdAt : Date.now(),
    layers: snapshotLayers(state.layers),
  });
  const idx = findStateIndex(states, stored.name);
  if (idx < 0) return [...states.map(cloneState), stored];
  return states.map((s, i) => (i === idx ? stored : cloneState(s)));
}

/** Snapshot `layers` under `name` and upsert it into `states`. */
export function saveCurrentLayerState(
  states: readonly SavedLayerState[],
  name: string,
  layers: readonly LayerStateEntry[],
  createdAt?: number,
): SavedLayerState[] {
  return saveLayerState(states, createLayerState(name, layers, createdAt));
}

export function getLayerState(
  states: readonly SavedLayerState[],
  name: string,
): SavedLayerState | null {
  const idx = findStateIndex(states, name);
  return idx >= 0 ? cloneState(states[idx] as SavedLayerState) : null;
}

/** Remove the named state (case-insensitive). Missing names are a no-op. */
export function deleteLayerState(
  states: readonly SavedLayerState[],
  name: string,
): SavedLayerState[] {
  const key = entryKey(name);
  return states.filter((s) => entryKey(s.name) !== key).map(cloneState);
}

/**
 * Rename a state. Empty names and collisions with a different existing
 * state leave the list unchanged (the renamed copy is returned).
 */
export function renameLayerState(
  states: readonly SavedLayerState[],
  oldName: string,
  newName: string,
): SavedLayerState[] {
  const next = cleanName(newName);
  const idx = findStateIndex(states, oldName);
  if (!next || idx < 0) return states.map(cloneState);
  const collision = states.some(
    (s, i) => i !== idx && entryKey(s.name) === entryKey(next),
  );
  if (collision) return states.map(cloneState);
  return states.map((s, i) => {
    const copy = cloneState(s);
    if (i === idx) copy.name = next;
    return copy;
  });
}

/**
 * Apply a saved state onto the current layers: layers present in the
 * snapshot take its visible/locked/color (keeping the current layer's
 * name casing), layers missing from the snapshot are kept as-is, and
 * snapshot layers missing from the current set are appended.
 */
export function restoreLayerState(
  state: SavedLayerState,
  currentLayers: readonly LayerStateEntry[],
): LayerStateEntry[] {
  const saved = snapshotLayers(state.layers);
  const byKey = new Map(saved.map((l) => [entryKey(l.name), l]));
  const out: LayerStateEntry[] = [];
  const seen = new Set<string>();
  for (const current of snapshotLayers(currentLayers)) {
    const key = entryKey(current.name);
    seen.add(key);
    const hit = byKey.get(key);
    out.push(
      hit
        ? { name: current.name, visible: hit.visible, locked: hit.locked, color: hit.color }
        : { ...current },
    );
  }
  for (const entry of saved) {
    if (!seen.has(entryKey(entry.name))) out.push({ ...entry });
  }
  return out;
}

/** Restore by name from `states`; returns null when the name is unknown. */
export function restoreLayerStateByName(
  states: readonly SavedLayerState[],
  name: string,
  currentLayers: readonly LayerStateEntry[],
): LayerStateEntry[] | null {
  const state = getLayerState(states, name);
  return state ? restoreLayerState(state, currentLayers) : null;
}

/** Compare two snapshots; entries with no differing field are omitted. */
export function diffLayerStates(
  before: readonly LayerStateEntry[],
  after: readonly LayerStateEntry[],
): LayerStateDiffEntry[] {
  const beforeSnap = snapshotLayers(before);
  const afterSnap = snapshotLayers(after);
  const beforeByKey = new Map(beforeSnap.map((l) => [entryKey(l.name), l]));
  const afterByKey = new Map(afterSnap.map((l) => [entryKey(l.name), l]));
  const out: LayerStateDiffEntry[] = [];
  const names = [...beforeSnap.map((l) => l.name), ...afterSnap.map((l) => l.name)];
  const seen = new Set<string>();
  for (const name of names) {
    const key = entryKey(name);
    if (seen.has(key)) continue;
    seen.add(key);
    const b = beforeByKey.get(key) ?? null;
    const a = afterByKey.get(key) ?? null;
    if (b && a) {
      const fields: LayerStateField[] = [];
      if (b.visible !== a.visible) fields.push("visible");
      if (b.locked !== a.locked) fields.push("locked");
      if (b.color !== a.color) fields.push("color");
      if (fields.length > 0) {
        out.push({ name: a.name, before: { ...b }, after: { ...a }, fields });
      }
    } else {
      out.push({
        name: ((a ?? b) as LayerStateEntry).name,
        before: b ? { ...b } : null,
        after: a ? { ...a } : null,
        fields: ["visible", "locked", "color"],
      });
    }
  }
  return out;
}

/** "All Visible" preset: every layer visible + unlocked, colors kept. */
export function allVisibleState(
  layers: readonly LayerStateEntry[],
  createdAt: number = Date.now(),
): SavedLayerState {
  return {
    name: ALL_VISIBLE_STATE_NAME,
    createdAt,
    layers: snapshotLayers(layers).map((l) => ({ ...l, visible: true, locked: false })),
  };
}

/**
 * "Structure Focus" preset: structure-like layers (name matches
 * struct/arch/wall/column/beam/core/foundation/slab) are shown +
 * unlocked; all others are hidden + locked. When nothing matches, the
 * "Default" layer (or the first layer) is the focus instead.
 */
export function structureFocusState(
  layers: readonly LayerStateEntry[],
  createdAt: number = Date.now(),
): SavedLayerState {
  const snap = snapshotLayers(layers);
  const hasMatch = snap.some((l) => STRUCTURE_PATTERN.test(l.name));
  const focusName = hasMatch
    ? null
    : ((snap.find((l) => entryKey(l.name) === "default") ?? snap[0])?.name ?? null);
  return {
    name: STRUCTURE_FOCUS_STATE_NAME,
    createdAt,
    layers: snap.map((l) => {
      const focused = hasMatch ? STRUCTURE_PATTERN.test(l.name) : l.name === focusName;
      return focused
        ? { ...l, visible: true, locked: false }
        : { ...l, visible: false, locked: true };
    }),
  };
}

/** Built-in preset by name (case-insensitive); null for unknown names. */
export function builtInLayerState(
  name: string,
  layers: readonly LayerStateEntry[],
  createdAt?: number,
): SavedLayerState | null {
  const key = entryKey(name);
  if (key === entryKey(ALL_VISIBLE_STATE_NAME)) return allVisibleState(layers, createdAt);
  if (key === entryKey(STRUCTURE_FOCUS_STATE_NAME)) return structureFocusState(layers, createdAt);
  return null;
}

export function isBuiltInLayerStateName(name: string): boolean {
  return BUILT_IN_LAYER_STATE_NAMES.some((n) => entryKey(n) === entryKey(name));
}

function defaultStorage(): LayerStateStorage | null {
  try {
    const storage = (globalThis as { localStorage?: LayerStateStorage }).localStorage;
    return storage && typeof storage.getItem === "function" ? storage : null;
  } catch {
    return null;
  }
}

function sanitizeState(value: unknown): SavedLayerState | null {
  if (!value || typeof value !== "object") return null;
  const v = value as Record<string, unknown>;
  const name = typeof v["name"] === "string" ? cleanName(v["name"]) : "";
  if (!name || !Array.isArray(v["layers"])) return null;
  const layers: LayerStateEntry[] = [];
  for (const raw of v["layers"] as unknown[]) {
    if (!raw || typeof raw !== "object") continue;
    const entry = raw as Record<string, unknown>;
    if (typeof entry["name"] !== "string") continue;
    layers.push({
      name: entry["name"],
      visible: Boolean(entry["visible"]),
      locked: Boolean(entry["locked"]),
      color: normalizeLayerColor(typeof entry["color"] === "string" ? entry["color"] : ""),
    });
  }
  const createdAt = v["createdAt"];
  return {
    name,
    createdAt: typeof createdAt === "number" && Number.isFinite(createdAt) ? createdAt : 0,
    layers: snapshotLayers(layers),
  };
}

/** Load persisted states; corrupt/unavailable storage yields an empty list. */
export function loadLayerStates(storage: LayerStateStorage | null = defaultStorage()): SavedLayerState[] {
  if (!storage) return [];
  try {
    const raw = readBrandPreference(storage, LAYER_STATE_STORAGE_KEY);
    if (!raw) return [];
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    const out: SavedLayerState[] = [];
    for (const item of parsed) {
      const state = sanitizeState(item);
      if (state && !out.some((s) => entryKey(s.name) === entryKey(state.name))) {
        out.push(state);
      }
    }
    return out;
  } catch {
    return [];
  }
}

/** Persist states; returns false when storage is unavailable or throws. */
export function persistLayerStates(
  states: readonly SavedLayerState[],
  storage: LayerStateStorage | null = defaultStorage(),
): boolean {
  if (!storage) return false;
  try {
    storage.setItem(LAYER_STATE_STORAGE_KEY, JSON.stringify(states.map(cloneState)));
    return true;
  } catch {
    return false;
  }
}

/**
 * Stateful facade over the pure functions above: holds the saved-state
 * list in memory (optionally backed by storage) for UI controllers.
 */
export class LayerStateManager {
  private states: SavedLayerState[];
  private readonly storage: LayerStateStorage | null;

  constructor(storage: LayerStateStorage | null = defaultStorage(), initial?: readonly SavedLayerState[]) {
    this.storage = storage;
    this.states = initial ? initial.map(cloneState) : loadLayerStates(storage);
  }

  list(): SavedLayerState[] {
    return this.states.map(cloneState);
  }

  names(): string[] {
    return this.states.map((s) => s.name);
  }

  save(name: string, layers: readonly LayerStateEntry[], createdAt?: number): SavedLayerState[] {
    this.states = saveCurrentLayerState(this.states, name, layers, createdAt);
    persistLayerStates(this.states, this.storage);
    return this.list();
  }

  get(name: string): SavedLayerState | null {
    return getLayerState(this.states, name);
  }

  restore(
    name: string,
    currentLayers: readonly LayerStateEntry[],
  ): LayerStateEntry[] | null {
    const saved = this.get(name);
    if (saved) return restoreLayerState(saved, currentLayers);
    const preset = builtInLayerState(name, currentLayers);
    return preset ? restoreLayerState(preset, currentLayers) : null;
  }

  delete(name: string): SavedLayerState[] {
    this.states = deleteLayerState(this.states, name);
    persistLayerStates(this.states, this.storage);
    return this.list();
  }

  rename(oldName: string, newName: string): SavedLayerState[] {
    this.states = renameLayerState(this.states, oldName, newName);
    persistLayerStates(this.states, this.storage);
    return this.list();
  }

  diffByName(first: string, second: string): LayerStateDiffEntry[] | null {
    const a = this.get(first);
    const b = this.get(second);
    if (!a || !b) return null;
    return diffLayerStates(a.layers, b.layers);
  }

  preset(name: string, layers: readonly LayerStateEntry[]): SavedLayerState | null {
    return builtInLayerState(name, layers);
  }
}
