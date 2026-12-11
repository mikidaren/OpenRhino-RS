import { X } from "lucide-react";
import type { CSSProperties } from "react";

/*
 * Rhino 9 floating Selection Filter dock.
 *
 * When `enabled` is true, viewport picking/marquee only selects object
 * kinds whose toggle is on. When disabled (the master switch), every
 * kind passes — matching Rhino's behaviour where turning the filter
 * off restores unrestricted selection.
 */

export interface SelectionFilterState {
  enabled: boolean;
  curves: boolean;
  surfaces: boolean;
  subd: boolean;
  meshes: boolean;
  annotations: boolean;
  lights: boolean;
  subObjects: boolean;
}

export type SelectionFilterCategory = Exclude<keyof SelectionFilterState, "enabled">;

export type SelectionObjectKind =
  | "curve"
  | "surface"
  | "subd"
  | "mesh"
  | "annotation"
  | "light"
  | "subObject";

export const DEFAULT_SELECTION_FILTER: SelectionFilterState = {
  enabled: true,
  curves: true,
  surfaces: true,
  subd: true,
  meshes: true,
  annotations: true,
  lights: true,
  subObjects: true,
};

export const SELECTION_FILTER_CATEGORIES: Array<{
  key: SelectionFilterCategory;
  label: string;
  hint: string;
}> = [
  { key: "curves", label: "Curves", hint: "Curve objects" },
  { key: "surfaces", label: "Surfaces", hint: "Surface / solid (Brep) objects" },
  { key: "subd", label: "SubD", hint: "SubD objects" },
  { key: "meshes", label: "Meshes", hint: "Mesh objects" },
  { key: "annotations", label: "Annotations", hint: "Dimensions, text and leaders" },
  { key: "lights", label: "Lights", hint: "Light objects" },
  { key: "subObjects", label: "SubObjects", hint: "Faces / edges / points (Ctrl+Shift pick)" },
];

const KIND_TO_CATEGORY: Record<string, SelectionFilterCategory> = {
  curve: "curves",
  curves: "curves",
  srf: "surfaces",
  surface: "surfaces",
  surfaces: "surfaces",
  solid: "surfaces",
  brep: "surfaces",
  nurbs: "surfaces",
  subd: "subd",
  mesh: "meshes",
  meshes: "meshes",
  annotation: "annotations",
  annotations: "annotations",
  dimension: "annotations",
  dimensions: "annotations",
  text: "annotations",
  leader: "annotations",
  hatch: "annotations",
  light: "lights",
  lights: "lights",
  subobject: "subObjects",
  subobjects: "subObjects",
  "sub-object": "subObjects",
  "sub-objects": "subObjects",
  subobjects_: "subObjects",
  point: "subObjects",
  grip: "subObjects",
  face: "subObjects",
};

/**
 * Whether an object of `kind` may be selected under `filter`.
 * Unknown kinds, a missing filter, and a disabled master switch all
 * pass (permissive), so new object types never become unselectable.
 */
export function passesSelectionFilter(
  kind: SelectionObjectKind | string,
  filter: SelectionFilterState | null | undefined,
): boolean {
  if (!filter || !filter.enabled) return true;
  const category = KIND_TO_CATEGORY[keywordOf(kind)];
  if (!category) return true;
  return filter[category] !== false;
}

function keywordOf(kind: string): string {
  return kind.trim().toLowerCase().replace(/[\s_]+/g, "-");
}

/** Category key for a kind string, or null when unrecognised. */
export function selectionFilterCategoryForKind(
  kind: SelectionObjectKind | string,
): SelectionFilterCategory | null {
  return KIND_TO_CATEGORY[keywordOf(kind)] ?? null;
}

export interface SelectionFilterBarProps {
  filter: SelectionFilterState;
  onChange: (next: SelectionFilterState) => void;
  onClose?: () => void;
}

const dockStyle: CSSProperties = {
  position: "absolute",
  top: 12,
  right: 12,
  zIndex: 30,
  width: 208,
  padding: "8px 10px 10px",
  borderRadius: 8,
  border: "1px solid rgba(255,255,255,0.16)",
  background: "rgba(24, 28, 35, 0.92)",
  color: "#e8edf4",
  boxShadow: "0 8px 24px rgba(0,0,0,0.45)",
  backdropFilter: "blur(6px)",
  fontSize: 12,
  userSelect: "none",
};

const headerStyle: CSSProperties = {
  display: "flex",
  alignItems: "center",
  gap: 6,
  fontWeight: 600,
  letterSpacing: 0.02,
  marginBottom: 6,
};

const rowStyle: CSSProperties = {
  display: "flex",
  alignItems: "center",
  gap: 7,
  padding: "2.5px 2px",
  borderRadius: 4,
  cursor: "pointer",
};

const presetBtnStyle: CSSProperties = {
  flex: 1,
  padding: "3px 0",
  fontSize: 11,
  borderRadius: 4,
  border: "1px solid rgba(255,255,255,0.18)",
  background: "rgba(255,255,255,0.07)",
  color: "#e8edf4",
  cursor: "pointer",
};

export default function SelectionFilterBar({
  filter,
  onChange,
  onClose,
}: SelectionFilterBarProps) {
  const setCategory = (key: SelectionFilterCategory, value: boolean) => {
    onChange({ ...filter, [key]: value });
  };
  const setAll = (value: boolean) => {
    onChange({
      enabled: filter.enabled,
      curves: value,
      surfaces: value,
      subd: value,
      meshes: value,
      annotations: value,
      lights: value,
      subObjects: value,
    });
  };

  return (
    <div
      style={{ ...dockStyle, opacity: filter.enabled ? 1 : 0.72 }}
      data-testid="selection-filter-dock"
      role="group"
      aria-label="Selection filter"
    >
      <div style={headerStyle}>
        <label style={{ display: "flex", alignItems: "center", gap: 6, flex: 1, cursor: "pointer" }}>
          <input
            type="checkbox"
            checked={filter.enabled}
            onChange={(e) => onChange({ ...filter, enabled: e.currentTarget.checked })}
            aria-label="Enable selection filter"
            data-selection-filter="enabled"
          />
          Selection Filter
        </label>
        {onClose ? (
          <button
            type="button"
            onClick={onClose}
            aria-label="Close selection filter"
            title="Close"
            style={{
              display: "grid",
              placeItems: "center",
              width: 20,
              height: 20,
              borderRadius: 4,
              border: "none",
              background: "transparent",
              color: "#c8d2e0",
              cursor: "pointer",
              padding: 0,
            }}
          >
            <X size={13} />
          </button>
        ) : null}
      </div>
      {SELECTION_FILTER_CATEGORIES.map(({ key, label, hint }) => (
        <label
          key={key}
          style={{ ...rowStyle, opacity: filter.enabled ? 1 : 0.55 }}
          title={hint}
          data-selection-filter-row={key}
        >
          <input
            type="checkbox"
            checked={filter[key]}
            disabled={!filter.enabled}
            onChange={(e) => setCategory(key, e.currentTarget.checked)}
            aria-label={`Select ${label.toLowerCase()}`}
            data-selection-filter={key}
          />
          {label}
        </label>
      ))}
      <div style={{ display: "flex", gap: 6, marginTop: 8 }}>
        <button
          type="button"
          style={presetBtnStyle}
          onClick={() => setAll(true)}
          title="Allow every object kind"
          data-selection-filter-preset="all"
        >
          All
        </button>
        <button
          type="button"
          style={presetBtnStyle}
          onClick={() => setAll(false)}
          title="Block every object kind while the filter is enabled"
          data-selection-filter-preset="none"
        >
          None
        </button>
        <button
          type="button"
          style={presetBtnStyle}
          onClick={() => onChange({ ...DEFAULT_SELECTION_FILTER })}
          title="Reset to the default (enabled, everything allowed)"
          data-selection-filter-preset="reset"
        >
          Reset
        </button>
      </div>
    </div>
  );
}
