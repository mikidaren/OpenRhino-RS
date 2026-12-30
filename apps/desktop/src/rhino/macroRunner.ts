/*
 * Rhino 9 macro parser + multi-line command runner helpers.
 *
 * `parseRhinoMacro` turns a pasted / typed Rhino macro into the list of
 * individual command strings App should execute in order:
 *
 *   _Box Width=10; !Sphere Radius=5   # a comment
 *   // another comment
 *   Text "hello; world"
 *
 * Rhino macro rules implemented here:
 * - commands are separated by newlines (LF / CRLF) or semicolons
 * - a leading `!` (repeat / run-uninterrupted) and/or `_` (force the
 *   English command name) prefix is stripped from each command, in any
 *   combination (`_Box`, `!Box`, `!_Box`, `_!Box` all become `Box`)
 * - `#` and `//` start a comment that runs to the end of the line
 * - separators and comment markers inside quoted arguments ('...' or
 *   "...", with backslash-escaped quotes) are literal text, so quoted
 *   arguments survive intact, quotes included, for the command parser
 * - empty segments (blank lines, `;;`, trailing separators, comment-only
 *   input) produce no command
 *
 * The SelectionFilter helpers below are the pure state transitions behind
 * App's live `SelectionFilter` handling: given the current filter, the
 * dock visibility and the typed command, they compute the next filter,
 * whether the floating dock ends up open, and the log line. App applies
 * the result to its React state so the dock (`SelectionFilterBar`) and
 * the status-bar Filter chip stay in sync with the command line.
 */
import type { SelectionFilterState } from "../components/SelectionFilterBar";

/* ------------------------------------------------------------------ */
/* Macro parsing                                                       */
/* ------------------------------------------------------------------ */

/**
 * Split a Rhino macro / multi-line command input into individual command
 * strings, in execution order. Returns [] for empty or comment-only input.
 */
export function parseRhinoMacro(input: unknown): string[] {
  if (typeof input !== "string" || input === "") return [];
  const segments: string[] = [];
  let current = "";
  let quote: string | null = null;
  let escaped = false;

  const flush = (): void => {
    const segment = normalizeMacroSegment(current);
    if (segment) segments.push(segment);
    current = "";
  };

  for (let i = 0; i < input.length; i += 1) {
    const ch = input[i] as string;

    if (escaped) {
      current += ch;
      escaped = false;
      continue;
    }
    if (quote) {
      current += ch;
      if (ch === "\\") escaped = true;
      else if (ch === quote) quote = null;
      continue;
    }
    if (ch === '"' || ch === "'") {
      quote = ch;
      current += ch;
      continue;
    }
    if (ch === "#") {
      // Comment: skip to (but not past) the end of the line; the newline
      // itself is then handled as the usual segment separator.
      while (i + 1 < input.length && input[i + 1] !== "\n" && input[i + 1] !== "\r") i += 1;
      continue;
    }
    if (ch === "/" && input[i + 1] === "/") {
      while (i + 1 < input.length && input[i + 1] !== "\n" && input[i + 1] !== "\r") i += 1;
      continue;
    }
    if (ch === ";") {
      flush();
      continue;
    }
    if (ch === "\r" || ch === "\n") {
      flush();
      if (ch === "\r" && input[i + 1] === "\n") i += 1; // CRLF is one separator
      continue;
    }
    current += ch;
  }
  flush();
  return segments;
}

/**
 * One macro segment -> one command string: trimmed, with any leading
 * `!`/`_` Rhino prefixes (and whitespace after them) removed. Returns ""
 * for blank segments.
 */
function normalizeMacroSegment(segment: unknown): string {
  if (typeof segment !== "string") return "";
  const trimmed = segment.trim();
  if (!trimmed) return "";
  return trimmed.replace(/^[!_\s]+/, "").trim();
}

/* ------------------------------------------------------------------ */
/* SelectionFilter command state transitions                           */
/* ------------------------------------------------------------------ */

export type SelectionFilterSubObjectMode = "Edges" | "Faces" | "Vertices" | "None";

/** Bare `SelectionFilter` toggles the dock; the others pick a sub-object mode. */
export type SelectionFilterCommandKind = "toggle" | SelectionFilterSubObjectMode;

export interface SelectionFilterCommandResult {
  kind: SelectionFilterCommandKind;
  filter: SelectionFilterState;
  /** Whether the floating SelectionFilterBar dock is open afterwards. */
  open: boolean;
  /**
   * PointsOn grips afterwards: true for Edges/Faces/Vertices, false for
   * None, null when the command does not touch grips (plain toggle).
   */
  pointsOn: boolean | null;
  message: string;
}

const SELECTION_FILTER_COMMANDS: Record<string, SelectionFilterCommandKind> = {
  selectionfilter: "toggle",
  selectionfilterbar: "toggle",
  selectionfilteredges: "Edges",
  selectionfilterfaces: "Faces",
  selectionfiltervertices: "Vertices",
  selectionfilternone: "None",
};

/**
 * The SelectionFilter command kind for a typed command name (leading
 * `!`/`_` prefixes and case are ignored), or null for any other command.
 */
export function selectionFilterCommandKind(commandName: unknown): SelectionFilterCommandKind | null {
  if (typeof commandName !== "string") return null;
  const key = commandName
    .trim()
    .replace(/^[!_\s]+/, "")
    .toLowerCase()
    .replace(/[^a-z]+/g, "");
  if (!Object.prototype.hasOwnProperty.call(SELECTION_FILTER_COMMANDS, key)) return null;
  return SELECTION_FILTER_COMMANDS[key] ?? null;
}

export function isSelectionFilterCommand(commandName: string): boolean {
  return selectionFilterCommandKind(commandName) !== null;
}

const OFF_WORDS = new Set(["off", "false", "no", "disable", "disabled", "0"]);
const ON_WORDS = new Set(["on", "true", "yes", "enable", "enabled", "1"]);

type FilterCategory = Exclude<keyof SelectionFilterState, "enabled">;

const CATEGORY_TOKENS: Record<string, FilterCategory> = {
  curve: "curves",
  curves: "curves",
  surface: "surfaces",
  surfaces: "surfaces",
  srf: "surfaces",
  solid: "surfaces",
  brep: "surfaces",
  subd: "subd",
  mesh: "meshes",
  meshes: "meshes",
  annotation: "annotations",
  annotations: "annotations",
  dimension: "annotations",
  dimensions: "annotations",
  text: "annotations",
  leader: "annotations",
  light: "lights",
  lights: "lights",
  subobject: "subObjects",
  subobjects: "subObjects",
  face: "subObjects",
  faces: "subObjects",
  edge: "subObjects",
  edges: "subObjects",
  vertex: "subObjects",
  vertices: "subObjects",
  point: "subObjects",
  points: "subObjects",
};

function onOffWord(word: string): boolean | null {
  const w = word.trim().toLowerCase().replace(/^[^a-z0-9]+|[^a-z0-9]+$/g, "");
  if (OFF_WORDS.has(w)) return false;
  if (ON_WORDS.has(w)) return true;
  return null;
}

/**
 * Apply a SelectionFilter-family command to the live filter state.
 *
 * - Bare `SelectionFilter` (no arguments) toggles the dock open/closed.
 * - `SelectionFilter Off|On`, `Enabled=false`, `Curves Off`, ... update
 *   the filter and show the dock.
 * - `SelectionFilterEdges|Faces|Vertices` enable sub-object picking
 *   (and PointsOn grips in App); `SelectionFilterNone` clears
 *   sub-object picking. All four show the dock.
 *
 * `current` is never mutated. Returns null for non-SelectionFilter commands.
 */
export function applySelectionFilterCommand(
  current: SelectionFilterState,
  commandName: unknown,
  dockOpen: unknown,
  rawArgs: unknown = "",
): SelectionFilterCommandResult | null {
  if (!current || typeof current !== "object") return null;
  const kind = selectionFilterCommandKind(commandName);
  if (!kind) return null;

  if (kind !== "toggle") {
    const filter: SelectionFilterState =
      kind === "None"
        ? { ...current, subObjects: false }
        : { ...current, enabled: true, subObjects: true };
    const descriptions: Record<SelectionFilterSubObjectMode, string> = {
      Edges: "SelectionFilterEdges: sub-object picking restricted to EDGES of SubD/mesh objects.",
      Faces: "SelectionFilterFaces: sub-object picking restricted to FACES of SubD/mesh objects.",
      Vertices: "SelectionFilterVertices: sub-object picking restricted to VERTICES (grips shown).",
      None: "SelectionFilterNone: sub-object selection filter cleared — whole objects are picked again.",
    };
    return {
      kind,
      filter,
      open: true,
      pointsOn: kind !== "None",
      message: Object.prototype.hasOwnProperty.call(descriptions, kind)
        ? descriptions[kind as SelectionFilterSubObjectMode]
        : "",
    };
  }

  const args = typeof rawArgs === "string" ? rawArgs.trim() : "";
  if (!args) {
    const open = !dockOpen;
    return {
      kind,
      filter: { ...current },
      open,
      pointsOn: null,
      message: `SelectionFilter dock ${open ? "opened" : "closed"} (filter ${current.enabled ? "ON" : "OFF"}).`,
    };
  }

  const filter: SelectionFilterState = { ...current };
  const touched: string[] = [];
  let pendingCategory: FilterCategory | null = null;
  let explicitMaster: boolean | null = null;

  for (const rawToken of args.split(/\s+/).filter(Boolean)) {
    const token = rawToken.replace(/^\(+/, "").replace(/\)+$/, "");
    const eq = token.indexOf("=");
    if (eq > 0) {
      const key = token.slice(0, eq).trim().toLowerCase().replace(/[^a-z]/g, "");
      const value = onOffWord(token.slice(eq + 1)) ?? undefined;
      if (value === undefined) continue;
      const category = Object.prototype.hasOwnProperty.call(CATEGORY_TOKENS, key)
        ? CATEGORY_TOKENS[key]
        : undefined;
      if (category) {
        filter[category] = value;
        touched.push(`${category}=${value ? "On" : "Off"}`);
      } else if (key === "enabled" || key === "state" || key === "onoff" || key === "filter" || key === "mode") {
        explicitMaster = value;
      }
      continue;
    }
    const word = token.toLowerCase().replace(/[^a-z0-9-]/g, "");
    const category =
      (Object.prototype.hasOwnProperty.call(CATEGORY_TOKENS, word) ? CATEGORY_TOKENS[word] : undefined) ??
      (Object.prototype.hasOwnProperty.call(CATEGORY_TOKENS, word.replace(/-/g, ""))
        ? CATEGORY_TOKENS[word.replace(/-/g, "")]
        : undefined);
    if (category) {
      pendingCategory = category;
      continue;
    }
    const value = onOffWord(word);
    if (value === null) continue;
    if (pendingCategory) {
      filter[pendingCategory] = value;
      touched.push(`${pendingCategory}=${value ? "On" : "Off"}`);
      pendingCategory = null;
    } else {
      explicitMaster = value;
    }
  }
  // A trailing bare category (`SelectionFilter Curves`) turns it on.
  if (pendingCategory) {
    filter[pendingCategory] = true;
    touched.push(`${pendingCategory}=On`);
  }
  if (explicitMaster !== null) {
    filter.enabled = explicitMaster;
  } else if (touched.length > 0 && touched.some((t) => t.endsWith("=On"))) {
    filter.enabled = true;
  }

  const detail = touched.length > 0 ? ` (${touched.join(", ")})` : "";
  return {
    kind,
    filter,
    open: true,
    pointsOn: null,
    message: `SelectionFilter: ${filter.enabled ? "ON" : "OFF"}${detail}.`,
  };
}
