import { useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import type { CSSProperties, FormEvent, KeyboardEvent } from "react";
import type { AppLanguage } from "../i18n/index";
import type { SavedLayerState } from "../rhino/layerStates";
import { BUILT_IN_LAYER_STATE_NAMES } from "../rhino/layerStates";

export interface LayerEntry {
  name: string;
  color: string;
  visible: boolean;
  locked: boolean;
}

export interface RhinoLayerPanelProps {
  layers: LayerEntry[];
  activeLayer: string;
  objectCounts: Record<string, number>;
  language?: AppLanguage;
  onSelectActiveLayer: (name: string) => void;
  onToggleVisible: (name: string) => void;
  onToggleLocked: (name: string) => void;
  onChangeColor: (name: string, hex: string) => void;
  onAddLayer: (name: string) => void;
  onDeleteLayer: (name: string) => void;
  onShowAll?: () => void;
  onUnlockAll?: () => void;
  onSelectLayerObjects?: (name: string) => void;
  prepareLayerMove?: (target: string) => (() => void) | undefined;
  /** Wave C-1E: isolate a single layer (LayIso). */
  onIsolateLayer?: (name: string) => void;
  /** Wave C-1E: optional CAD quick actions. */
  onImportCad?: () => void;
  onExportCad?: () => void;
  /** Q-21B: saved layer states shown as restore/delete chips. */
  layerStates?: readonly SavedLayerState[];
  onSaveLayerState?: (name: string) => void;
  onRestoreLayerState?: (name: string) => void;
  onDeleteLayerState?: (name: string) => void;
}

/** Native `<input type="color">` requires `#rrggbb`; App colors may arrive as
 *  `rgb(r, g, b)` (see `layersForInspector` / `rgbCss`) or short `#rgb`. */
function toHexColor(value: string): string {
  const v = value.trim().toLowerCase();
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
  return "#aab6c2";
}

function nextLayerName(layers: LayerEntry[]): string {
  const taken = new Set(layers.map((l) => l.name.toLowerCase()));
  for (let n = 1; ; n += 1) {
    const candidate = `Layer ${String(n).padStart(2, "0")}`;
    if (!taken.has(candidate.toLowerCase()) && !taken.has(`layer ${n}`)) return candidate;
  }
}

const ROOT_STYLE: CSSProperties = {
  display: "flex",
  flexDirection: "column",
  width: "100%",
  maxWidth: 280,
  minWidth: 0,
  boxSizing: "border-box",
  overflow: "hidden",
  background: "#151a22",
  color: "#d7dee8",
  fontFamily: '"Segoe UI", system-ui, -apple-system, sans-serif',
  fontSize: 11,
  fontVariantNumeric: "tabular-nums",
  userSelect: "none",
};

const TOOLBAR_STYLE: CSSProperties = {
  display: "flex",
  flexWrap: "wrap",
  alignItems: "center",
  gap: 4,
  padding: "5px 6px",
  borderBottom: "1px solid #232b36",
  background: "#1a2029",
  flex: "none",
};

function toolbarButton(disabled: boolean): CSSProperties {
  return {
    display: "inline-flex",
    alignItems: "center",
    justifyContent: "center",
    width: 24,
    height: 22,
    padding: 0,
    border: "1px solid #2c3644",
    borderRadius: 4,
    background: disabled ? "#171d26" : "linear-gradient(180deg, #2a333f, #20262f)",
    color: disabled ? "#5a6675" : "#d7dee8",
    fontSize: 12,
    lineHeight: 1,
    cursor: disabled ? "not-allowed" : "pointer",
    flex: "none",
  };
}

/** Slightly wider toolbar button used for the optional CAD quick actions. */
function toolbarTextButton(disabled: boolean): CSSProperties {
  return {
    ...toolbarButton(disabled),
    width: "auto",
    minWidth: 0,
    height: 22,
    padding: "0 6px",
    fontSize: 10,
    whiteSpace: "nowrap",
  };
}

const SEARCH_ROW_STYLE: CSSProperties = {
  display: "flex",
  alignItems: "center",
  gap: 5,
  margin: "6px 6px 4px",
  padding: "0 4px 0 7px",
  height: 24,
  border: "1px solid #2c3644",
  borderRadius: 4,
  background: "#0f141c",
  flex: "none",
  minWidth: 0,
  boxSizing: "border-box",
};

export function RhinoLayerPanel({
  layers,
  activeLayer,
  objectCounts,
  language = "en",
  onSelectActiveLayer,
  onToggleVisible,
  onToggleLocked,
  onChangeColor,
  onAddLayer,
  onDeleteLayer,
  onShowAll,
  onUnlockAll,
  onSelectLayerObjects,
  prepareLayerMove,
  onIsolateLayer,
  onImportCad,
  onExportCad,
  layerStates,
  onSaveLayerState,
  onRestoreLayerState,
  onDeleteLayerState,
}: RhinoLayerPanelProps) {
  const zh = language === "zh-CN";
  // Header and rows must reserve the same optional LayIso slot.
  const layerGrid: CSSProperties = {
    display: "grid",
    gridTemplateColumns: `14px minmax(0, 1fr) 34px repeat(${onIsolateLayer ? 3 : 2}, 22px) 28px`,
    alignItems: "center",
    gap: onIsolateLayer ? 2 : 4,
  };
  const [query, setQuery] = useState("");
  const [creating, setCreating] = useState(false);
  const [newLayerName, setNewLayerName] = useState("");
  const [statesOpen, setStatesOpen] = useState(true);
  const [stateName, setStateName] = useState("");

  const queryNorm = query.trim().toLowerCase();
  const filtered = useMemo(
    () =>
      queryNorm
        ? layers.filter((l) => l.name.toLowerCase().includes(queryNorm))
        : layers,
    [layers, queryNorm],
  );

  const [menu, setMenu] = useState<{ name: string; x: number; y: number; row: HTMLElement;
    prepare?: RhinoLayerPanelProps["prepareLayerMove"]; move?: () => void } | null>(null);
  const target = menu && filtered.find(layer => layer.name === menu.name);
  // The badge counts all members, but selection excludes individually hidden
  // or locked objects. Keep the shortcut and the context menu in sync.
  const canSelectObjects = (layer: LayerEntry) =>
    !!onSelectLayerObjects && layer.visible && !layer.locked && objectCounts[layer.name] > 0;
  const popup = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!menu) return;
    const el = popup.current;
    if (!el) { setMenu(null); return; }
    const place = () => {
      el.style.left = Math.max(4, Math.min(menu.x, window.innerWidth - el.offsetWidth - 4)) + "px";
      el.style.top = Math.max(4, Math.min(menu.y, window.innerHeight - el.offsetHeight - 4)) + "px";
      el.style.visibility = "visible";
    };
    place();
    (el.querySelector<HTMLButtonElement>("button:enabled:not([data-layer-move])") ?? el).focus();
    window.addEventListener("resize", place);
    return () => window.removeEventListener("resize", place);
  }, [menu, !!target]);

  const totalObjects = useMemo(
    () => layers.reduce((sum, l) => sum + (objectCounts[l.name] ?? 0), 0),
    [layers, objectCounts],
  );

  const deleteDisabled =
    activeLayer === "Default" ||
    layers.length <= 1 ||
    !layers.some((l) => l.name === activeLayer);

  const newNameTaken =
    newLayerName.trim().length > 0 &&
    layers.some((l) => l.name.toLowerCase() === newLayerName.trim().toLowerCase());

  const openCreator = (): void => {
    setNewLayerName(nextLayerName(layers));
    setCreating(true);
  };

  const submitNewLayer = (e: FormEvent<HTMLFormElement>): void => {
    e.preventDefault();
    const name = newLayerName.trim();
    if (!name || newNameTaken) return;
    onAddLayer(name);
    setCreating(false);
    setNewLayerName("");
  };

  const onSearchKeyDown = (e: KeyboardEvent<HTMLInputElement>): void => {
    if (e.key === "Escape") setQuery("");
  };

  const submitLayerState = (e: FormEvent<HTMLFormElement>): void => {
    e.preventDefault();
    const name = stateName.trim();
    if (!name || !onSaveLayerState) return;
    onSaveLayerState(name);
    setStateName("");
  };

  const footerSummary = zh
    ? `共 ${layers.length} 个图层 · ${totalObjects} 个对象`
    : `${layers.length} ${layers.length === 1 ? "layer" : "layers"} · ${totalObjects} ${
        totalObjects === 1 ? "object" : "objects"
      }`;

  return (
    <div style={ROOT_STYLE} aria-label={zh ? "图层管理器" : "Layer Manager"}>
      {/* ── Toolbar: + / − / Show All / Unlock All ─────────────────── */}
      <div style={TOOLBAR_STYLE}>
        <button
          type="button"
          style={toolbarButton(false)}
          title={zh ? "新建图层" : "New Layer"}
          aria-label={zh ? "新建图层" : "New Layer"}
          onClick={openCreator}
        >
          +
        </button>
        <button
          type="button"
          style={toolbarButton(deleteDisabled)}
          title={
            deleteDisabled
              ? zh
                ? "无法删除当前图层"
                : "Cannot delete the current layer"
              : zh
                ? `删除图层 ${activeLayer}`
                : `Delete layer ${activeLayer}`
          }
          aria-label={zh ? "删除图层" : "Delete Layer"}
          disabled={deleteDisabled}
          onClick={() => onDeleteLayer(activeLayer)}
        >
          −
        </button>
        <span style={{ flex: 1 }} />
        <button
          type="button"
          style={toolbarButton(!onShowAll)}
          title={zh ? "显示全部图层" : "Show All Layers"}
          aria-label={zh ? "显示全部" : "Show All"}
          disabled={!onShowAll}
          onClick={() => onShowAll?.()}
        >
          👁
        </button>
        <button
          type="button"
          style={toolbarButton(!onUnlockAll)}
          title={zh ? "解锁全部图层" : "Unlock All Layers"}
          aria-label={zh ? "解锁全部" : "Unlock All"}
          disabled={!onUnlockAll}
          onClick={() => onUnlockAll?.()}
        >
          🔓
        </button>
        {onImportCad && (
          <button
            type="button"
            data-testid="layer-import-cad"
            style={toolbarTextButton(false)}
            title={
              zh
                ? "导入 AutoCAD DXF/DWG 图层与图元"
                : "Import AutoCAD DXF/DWG layers & geometry"
            }
            aria-label={zh ? "导入 CAD" : "Import DXF"}
            onClick={() => onImportCad()}
          >
            {zh ? "导入 CAD" : "Import DXF"}
          </button>
        )}
        {onExportCad && (
          <button
            type="button"
            data-testid="layer-export-cad"
            style={toolbarTextButton(false)}
            title={
              zh ? `仅导出当前图层「${activeLayer}」的正式对象（含隐藏和锁定对象）` : `Export current layer only: ${activeLayer} (including hidden and locked objects)`
            }
            aria-label={zh ? "当前层 DXF" : "Layer DXF"}
            onClick={() => onExportCad()}
          >
            {zh ? "当前层 DXF" : "Layer DXF"}
          </button>
        )}
      </div>

      {/* ── Q-21B: Layer States manager (save / restore / delete) ──── */}
      <div style={{ borderBottom: "1px solid #232b36", background: "#171d26", flex: "none" }}>
        <button
          type="button"
          aria-expanded={statesOpen}
          aria-label={zh ? "图层状态" : "Layer States"}
          title={zh ? "图层状态" : "Layer States"}
          onClick={() => setStatesOpen((open) => !open)}
          style={{
            display: "flex",
            alignItems: "center",
            gap: 5,
            width: "100%",
            padding: "5px 8px",
            border: "none",
            background: "transparent",
            color: "#c7d2e0",
            fontSize: 11,
            fontWeight: 600,
            textAlign: "left",
            cursor: "pointer",
          }}
        >
          <span aria-hidden="true" style={{ fontSize: 9, lineHeight: 1, color: "#8b98a9" }}>
            {statesOpen ? "▾" : "▸"}
          </span>
          <span>{zh ? "图层状态" : "Layer States"}</span>
          <span style={{ flex: 1 }} />
          <span style={{ color: "#7d8b9d", fontSize: 10, fontWeight: 400 }}>
            {layerStates?.length ?? 0}
          </span>
        </button>
        {statesOpen && (
          <div style={{ padding: "0 6px 6px", display: "flex", flexDirection: "column", gap: 5 }}>
            <form onSubmit={submitLayerState} style={{ display: "flex", alignItems: "center", gap: 4 }}>
              <input
                value={stateName}
                onChange={(e) => setStateName(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Escape") {
                    e.preventDefault();
                    setStateName("");
                  }
                }}
                placeholder={zh ? "状态名称…" : "State name…"}
                aria-label={zh ? "图层状态名称" : "Layer state name"}
                spellCheck={false}
                autoComplete="off"
                style={{
                  flex: 1,
                  minWidth: 0,
                  height: 22,
                  padding: "0 5px",
                  border: "1px solid #2c3644",
                  borderRadius: 3,
                  background: "#0b0f16",
                  color: "#e6edf5",
                  fontSize: 11,
                  outline: "none",
                }}
              />
              <button
                type="submit"
                disabled={!stateName.trim() || !onSaveLayerState}
                title={zh ? "保存当前图层状态" : "Save current layer state"}
                aria-label={zh ? "保存状态" : "Save State"}
                style={{
                  ...toolbarButton(!stateName.trim() || !onSaveLayerState),
                  width: "auto",
                  padding: "0 8px",
                  fontSize: 11,
                }}
              >
                {zh ? "保存状态" : "Save State"}
              </button>
            </form>
            {onRestoreLayerState && (
              <div style={{ display: "flex", flexWrap: "wrap", gap: 4 }}>
                {BUILT_IN_LAYER_STATE_NAMES.map((preset) => (
                  <button
                    key={preset}
                    type="button"
                    title={`${zh ? "恢复" : "Restore"} ${preset}`}
                    aria-label={`${zh ? "恢复图层状态" : "Restore layer state"} ${preset}`}
                    onClick={() => onRestoreLayerState(preset)}
                    style={{
                      padding: "2px 7px",
                      border: "1px dashed #35507a",
                      borderRadius: 999,
                      background: "transparent",
                      color: "#9fc3e8",
                      fontSize: 10,
                      cursor: "pointer",
                    }}
                  >
                    {preset}
                  </button>
                ))}
              </div>
            )}
            {(layerStates ?? []).length === 0 ? (
              <div style={{ color: "#77859a", fontSize: 10, padding: "1px 2px" }}>
                {zh ? "暂无已保存状态" : "No saved states"}
              </div>
            ) : (
              <div style={{ display: "flex", flexWrap: "wrap", gap: 4 }}>
                {(layerStates ?? []).map((saved) => (
                  <span
                    key={saved.name}
                    style={{
                      display: "inline-flex",
                      alignItems: "center",
                      border: "1px solid #2c3644",
                      borderRadius: 999,
                      background: "#0f141c",
                      overflow: "hidden",
                    }}
                  >
                    <button
                      type="button"
                      title={`${zh ? "恢复" : "Restore"} ${saved.name}`}
                      aria-label={`${zh ? "恢复图层状态" : "Restore layer state"} ${saved.name}`}
                      disabled={!onRestoreLayerState}
                      onClick={() => onRestoreLayerState?.(saved.name)}
                      style={{
                        padding: "2px 4px 2px 8px",
                        border: "none",
                        background: "transparent",
                        color: "#d7dee8",
                        fontSize: 10,
                        cursor: onRestoreLayerState ? "pointer" : "default",
                      }}
                    >
                      {saved.name}
                    </button>
                    <button
                      type="button"
                      title={`${zh ? "删除" : "Delete"} ${saved.name}`}
                      aria-label={`${zh ? "删除图层状态" : "Delete layer state"} ${saved.name}`}
                      disabled={!onDeleteLayerState}
                      onClick={() => onDeleteLayerState?.(saved.name)}
                      style={{
                        padding: "2px 7px 2px 2px",
                        border: "none",
                        background: "transparent",
                        color: "#9fb0c3",
                        fontSize: 11,
                        lineHeight: 1,
                        cursor: onDeleteLayerState ? "pointer" : "default",
                      }}
                    >
                      ×
                    </button>
                  </span>
                ))}
              </div>
            )}
          </div>
        )}
      </div>

      {/* ── Inline new-layer editor ────────────────────────────────── */}
      {creating && (
        <form
          onSubmit={submitNewLayer}
          style={{
            display: "flex",
            alignItems: "center",
            gap: 4,
            margin: "6px 6px 2px",
            padding: "4px 5px",
            border: "1px solid #35507a",
            borderRadius: 4,
            background: "#0f141c",
            flex: "none",
            minWidth: 0,
            boxSizing: "border-box",
          }}
        >
          <input
            value={newLayerName}
            onChange={(e) => setNewLayerName(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Escape") {
                e.preventDefault();
                setCreating(false);
                setNewLayerName("");
              }
            }}
            placeholder={zh ? "图层名称…" : "Layer name…"}
            aria-label={zh ? "新建图层名称" : "New layer name"}
            aria-invalid={newNameTaken}
            spellCheck={false}
            autoComplete="off"
            autoFocus
            style={{
              flex: 1,
              minWidth: 0,
              height: 20,
              padding: "0 5px",
              border: "1px solid #2c3644",
              borderRadius: 3,
              background: "#0b0f16",
              color: "#e6edf5",
              fontSize: 11,
              outline: "none",
            }}
          />
          <button
            type="submit"
            disabled={!newLayerName.trim() || newNameTaken}
            title={newNameTaken ? (zh ? "该名称已存在" : "Name already exists") : zh ? "新建" : "Create"}
            aria-label={zh ? "新建" : "Create layer"}
            style={{
              ...toolbarButton(!newLayerName.trim() || newNameTaken),
              width: 22,
            }}
          >
            ✓
          </button>
          <button
            type="button"
            title={zh ? "取消" : "Cancel"}
            aria-label={zh ? "取消" : "Cancel"}
            style={{ ...toolbarButton(false), width: 22 }}
            onClick={() => {
              setCreating(false);
              setNewLayerName("");
            }}
          >
            ×
          </button>
        </form>
      )}

      {/* ── Live search filter ─────────────────────────────────────── */}
      <div style={SEARCH_ROW_STYLE}>
        <span aria-hidden="true" style={{ fontSize: 10, lineHeight: 1, flex: "none", color: "#8b98a9" }}>
          🔍
        </span>
        <input
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          onKeyDown={onSearchKeyDown}
          placeholder={zh ? "搜索图层…" : "Search layers…"}
          aria-label={zh ? "搜索图层" : "Search layers"}
          spellCheck={false}
          autoComplete="off"
          style={{
            flex: 1,
            minWidth: 0,
            height: 20,
            padding: 0,
            border: "none",
            background: "transparent",
            color: "#e6edf5",
            fontSize: 11,
            outline: "none",
          }}
        />
        {query.length > 0 && (
          <button
            type="button"
            title={zh ? "清除搜索" : "Clear search"}
            aria-label={zh ? "清除搜索" : "Clear search"}
            onClick={() => setQuery("")}
            style={{
              display: "inline-flex",
              alignItems: "center",
              justifyContent: "center",
              width: 18,
              height: 18,
              padding: 0,
              border: "none",
              borderRadius: 3,
              background: "transparent",
              color: "#9fb0c3",
              fontSize: 12,
              lineHeight: 1,
              cursor: "pointer",
              flex: "none",
            }}
          >
            ×
          </button>
        )}
      </div>

      {/* ── Column header ──────────────────────────────────────────── */}
      <div
        aria-hidden="true"
        style={{
          ...layerGrid,
          padding: "3px 8px",
          borderBottom: "1px solid #232b36",
          color: "#7d8b9d",
          fontSize: 9.5,
          fontWeight: 600,
          letterSpacing: 0.3,
          flex: "none",
          minWidth: 0,
          boxSizing: "border-box",
        }}
      >
        <span style={{ textAlign: "center" }}>✓</span>
        <span style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
          {zh ? "名称" : "Name"}
        </span>
        <span style={{ textAlign: "center" }}>{zh ? "对象" : "Count"}</span>
        <span style={{ textAlign: "center" }}>👁</span>
        {onIsolateLayer && <span style={{ textAlign: "center" }} title={zh ? "隔离图层" : "Isolate layer"}>◎</span>}
        <span style={{ textAlign: "center" }}>🔒</span>
        <span style={{ textAlign: "center" }}>{zh ? "颜色" : "Color"}</span>
      </div>

      {/* ── Dense layer table ──────────────────────────────────────── */}
      <div
        role="table"
        aria-label={zh ? "图层列表" : "Layers"}
        style={{ overflowY: "auto", minHeight: 0, flex: "1 1 auto" }}
      >
        {filtered.map((layer) => {
          const isActive = layer.name === activeLayer;
          const canMakeCurrent = !isActive && layer.visible && !layer.locked;
          const makeCurrentHint = !layer.visible
            ? (zh ? "先显示该图层" : "Show this layer first")
            : layer.locked ? (zh ? "先解锁该图层" : "Unlock this layer first")
            : isActive ? (zh ? "当前图层" : "Current layer")
            : (zh ? "设为当前图层" : "Set current layer");
          const count = objectCounts[layer.name] ?? 0;
          const selectable = canSelectObjects(layer);
          const total = zh ? `${layer.name}：共 ${count} 个对象` : `${layer.name}: ${count} total`;
          const countHint = selectable
            ? total + (zh ? "，选择可见且未锁定的对象" : " · Select visible, unlocked objects")
            : !layer.visible ? total + (zh ? "，图层已隐藏" : " · Layer hidden")
            : layer.locked ? total + (zh ? "，图层已锁定" : " · Layer locked") : total;
          const hex = toHexColor(layer.color);
          return (
            <div
              key={layer.name}
              role="row"
              aria-selected={isActive}
              onContextMenu={e => {
                if ((e.target as HTMLElement).closest('input[type="color"]')) return;
                e.preventDefault();
                e.stopPropagation();
                setMenu({ name: layer.name, x: e.clientX, y: e.clientY, row: e.currentTarget,
                  prepare: prepareLayerMove, move: prepareLayerMove?.(layer.name) });
              }}
              style={{
                ...layerGrid,
                minHeight: 24,
                padding: "2px 8px",
                background: isActive ? "#24304a" : "#1b212b",
                borderBottom: "1px solid #202834",
                boxSizing: "border-box",
                minWidth: 0,
              }}
            >
              {/* Active checkmark */}
              <button
                type="button"
                title={makeCurrentHint}
                aria-label={`${isActive ? (zh ? "当前图层" : "Current layer") : zh ? "设为当前图层" : "Set current layer"}: ${layer.name}`}
                aria-pressed={isActive}
                disabled={!canMakeCurrent}
                onClick={() => onSelectActiveLayer(layer.name)}
                style={{
                  display: "inline-flex",
                  alignItems: "center",
                  justifyContent: "center",
                  width: 14,
                  height: 18,
                  padding: 0,
                  border: "none",
                  background: "transparent",
                  color: isActive ? "#8ecbff" : "transparent",
                  fontSize: 12,
                  fontWeight: 700,
                  lineHeight: 1,
                  cursor: "pointer",
                }}
              >
                ✓
              </button>

              {/* Name — click / double-click sets the active layer */}
              <button
                type="button"
                title={`${layer.name} — ${makeCurrentHint}`}
                aria-label={layer.name}
                disabled={!canMakeCurrent}
                onClick={() => onSelectActiveLayer(layer.name)}
                style={{
                  display: "flex",
                  alignItems: "center",
                  gap: 5,
                  minWidth: 0,
                  padding: "1px 2px",
                  border: "none",
                  borderRadius: 3,
                  background: "transparent",
                  color: layer.visible ? "#e6edf5" : "#77859a",
                  fontSize: 11,
                  fontWeight: isActive ? 700 : 500,
                  textAlign: "left",
                  cursor: "pointer",
                  overflow: "hidden",
                }}
              >
                <span
                  aria-hidden="true"
                  style={{
                    width: 8,
                    height: 8,
                    borderRadius: 2,
                    background: hex,
                    border: "1px solid rgba(255,255,255,0.25)",
                    flex: "none",
                  }}
                />
                <span
                  style={{
                    overflow: "hidden",
                    textOverflow: "ellipsis",
                    whiteSpace: "nowrap",
                    minWidth: 0,
                  }}
                >
                  {layer.name}
                </span>
              </button>

              {/* Object count — click selects eligible members */}
              <button
                type="button"
                data-testid="layer-select-objects"
                title={countHint}
                aria-label={countHint}
                disabled={!selectable}
                onClick={() => onSelectLayerObjects?.(layer.name)}
                style={{
                  display: "inline-flex",
                  alignItems: "center",
                  justifyContent: "center",
                  minWidth: 22,
                  height: 16,
                  padding: "0 4px",
                  border: "1px solid #2c3644",
                  borderRadius: 999,
                  background: count > 0 ? "#0f141c" : "transparent",
                  color: count > 0 ? "#c7d2e0" : "#556274",
                  fontSize: 10,
                  fontVariantNumeric: "tabular-nums",
                  lineHeight: 1,
                  cursor: selectable ? "pointer" : "default",
                  justifySelf: "center",
                  boxSizing: "border-box",
                }}
              >
                {count}
              </button>

              {/* Visibility (lightbulb / eye) */}
              <button
                type="button"
                title={layer.visible ? (zh ? "隐藏图层" : "Hide layer") : zh ? "显示图层" : "Show layer"}
                aria-label={`${layer.visible ? (zh ? "隐藏" : "Hide") : zh ? "显示" : "Show"} ${zh ? "图层" : "layer"} ${layer.name}`}
                aria-pressed={layer.visible}
                onClick={() => onToggleVisible(layer.name)}
                style={{
                  display: "inline-flex",
                  alignItems: "center",
                  justifyContent: "center",
                  width: 22,
                  height: 20,
                  padding: 0,
                  border: "none",
                  borderRadius: 3,
                  background: "transparent",
                  fontSize: 11,
                  lineHeight: 1,
                  opacity: layer.visible ? 1 : 0.35,
                  filter: layer.visible ? "none" : "grayscale(1)",
                  textDecoration: layer.visible ? "none" : "line-through",
                  cursor: "pointer",
                }}
              >
                👁
              </button>

              {/* Wave C-1G: Isolate layer (LayIso) */}
              {onIsolateLayer && (
                <button
                  type="button"
                  data-testid="layer-isolate"
                  title={zh ? "仅显示此图层 (LayIso)" : "Isolate this layer (LayIso)"}
                  aria-label={`${zh ? "隔离图层" : "Isolate layer"} ${layer.name}`}
                  onClick={(e) => { e.stopPropagation(); onIsolateLayer(layer.name); }}
                  style={{
                    display: "inline-flex",
                    alignItems: "center",
                    justifyContent: "center",
                    width: 22,
                    height: 20,
                    padding: 0,
                    border: "none",
                    borderRadius: 3,
                    background: "transparent",
                    color: "#9fb0c4",
                    fontSize: 11,
                    lineHeight: 1,
                    cursor: "pointer",
                  }}
                >
                  ◎
                </button>
              )}

              {/* Lock */}
              <button
                type="button"
                title={layer.locked ? (zh ? "解锁图层" : "Unlock layer") : zh ? "锁定图层" : "Lock layer"}
                aria-label={`${layer.locked ? (zh ? "解锁" : "Unlock") : zh ? "锁定" : "Lock"} ${zh ? "图层" : "layer"} ${layer.name}`}
                aria-pressed={layer.locked}
                onClick={() => onToggleLocked(layer.name)}
                style={{
                  display: "inline-flex",
                  alignItems: "center",
                  justifyContent: "center",
                  width: 22,
                  height: 20,
                  padding: 0,
                  border: "none",
                  borderRadius: 3,
                  background: "transparent",
                  fontSize: 11,
                  lineHeight: 1,
                  opacity: layer.locked ? 1 : 0.4,
                  filter: layer.locked ? "none" : "grayscale(1)",
                  cursor: "pointer",
                }}
              >
                {layer.locked ? "🔒" : "🔓"}
              </button>

              {/* Color swatch — native 14×14 color input */}
              <input
                type="color"
                value={hex}
                title={`${zh ? "颜色" : "Color"}: ${hex}`}
                aria-label={`${zh ? "图层颜色" : "Layer color"} ${layer.name}: ${hex}`}
                onChange={(e) => onChangeColor(layer.name, e.target.value)}
                style={{
                  width: 14,
                  height: 14,
                  padding: 0,
                  border: "1px solid rgba(255,255,255,0.28)",
                  borderRadius: 3,
                  background: "transparent",
                  cursor: "pointer",
                  flex: "none",
                  justifySelf: "center",
                  boxSizing: "border-box",
                }}
              />
            </div>
          );
        })}

        {filtered.length === 0 && (
          <div
            style={{
              padding: "14px 10px",
              textAlign: "center",
              color: "#77859a",
              fontSize: 11,
              lineHeight: 1.5,
            }}
          >
            {zh ? `没有与“${query.trim()}”匹配的图层` : `No layers match “${query.trim()}”`}
          </div>
        )}
      </div>

      {menu && target && createPortal(
        <div style={{ position: "fixed", inset: 0, zIndex: 10000 }}
          onPointerDown={e => { if (e.target === e.currentTarget) setMenu(null); }}
          onContextMenu={e => { e.preventDefault(); e.stopPropagation(); setMenu(null); }}>
          <div ref={popup} role="menu" aria-label={target.name} tabIndex={-1}
            style={{ position: "fixed", visibility: "hidden", width: "min(210px, 94vw)", padding: 4, boxSizing: "border-box",
              background: "#202733", color: "#e6edf5", border: "1px solid #435069", borderRadius: 6,
              boxShadow: "0 6px 18px #0006", display: "grid", gap: 3 }}
            onBlur={e => { if (!e.currentTarget.contains(e.relatedTarget as Node | null)) setMenu(null); }}
            onKeyDown={e => {
              e.stopPropagation();
              if (e.key === "Escape") {
                e.preventDefault();
                setMenu(null);
                menu.row.querySelector<HTMLButtonElement>("button")?.focus();
              } else if (e.key === "ArrowUp" || e.key === "ArrowDown") {
                e.preventDefault();
                const items = Array.from(e.currentTarget.querySelectorAll<HTMLButtonElement>("button:enabled"));
                const i = items.indexOf(e.target as HTMLButtonElement);
                if (items.length) items[(i + (e.key === "ArrowUp" ? -1 : 1) + items.length) % items.length].focus();
              }
            }}>
            <strong style={{ padding: "3px 6px", fontSize: 12, overflow: "hidden", whiteSpace: "nowrap", textOverflow: "ellipsis" }}>{target.name}</strong>
            <button type="button" role="menuitem" className="vp-title-menu__item"
              disabled={!canSelectObjects(target)}
              onClick={() => { setMenu(null); onSelectLayerObjects?.(target.name); }}>
              {zh ? "选择本层可选对象" : "Select objects on layer"}
            </button>
            <button type="button" role="menuitem" className="vp-title-menu__item"
              disabled={target.name === activeLayer || !target.visible || target.locked}
              onClick={() => { setMenu(null); onSelectActiveLayer(target.name); }}>
              {zh ? "设为当前图层" : "Set current layer"}
            </button>
            {prepareLayerMove && <button type="button" role="menuitem" data-layer-move="" className="vp-title-menu__item"
              disabled={!menu.move || menu.prepare !== prepareLayerMove || !target.visible || target.locked}
              onClick={() => {
                setMenu(null);
                if (menu.prepare === prepareLayerMove && target.visible && !target.locked) menu.move?.();
              }}>
              {zh ? "将所选对象移至此层" : "Move selected objects here"}
            </button>}
          </div>
        </div>, document.body,
      )}

      {/* ── Footer summary ─────────────────────────────────────────── */}
      <div
        style={{
          display: "flex",
          justifyContent: "flex-end",
          alignItems: "center",
          padding: "4px 8px",
          borderTop: "1px solid #232b36",
          background: "#1a2029",
          color: "#7d8b9d",
          fontSize: 10,
          fontVariantNumeric: "tabular-nums",
          whiteSpace: "nowrap",
          overflow: "hidden",
          textOverflow: "ellipsis",
          flex: "none",
        }}
      >
        <span style={{ overflow: "hidden", textOverflow: "ellipsis" }}>{footerSummary}</span>
      </div>
    </div>
  );
}

export default RhinoLayerPanel;
