import {readNativeTomoAiInspection,subscribeNativeTomoAiInspection} from "../app/nativeTomoAiInspectionV2";
import { useEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";
import { createPortal } from "react-dom";
import { RhinoLayerRowIcon, RhinoLayerToolIcon } from "./RhinoLayerToolIcons";
import "./RhinoLayerPanel.css";
import type { CSSProperties, FormEvent, KeyboardEvent } from "react";
import type { AppLanguage } from "../i18n/index";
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
  onImportCad?: () => void;
  orderedLayers?: readonly string[];
  onMoveLayer?: (name: string, direction: -1 | 1) => boolean;
  documentSession?: object;
  hierarchy?: {parents:Readonly<Record<string,string|null>>;eligible:ReadonlySet<string>};
  onReparentLayer?: (name:string,parent:string|null)=>void;
  onCreateSublayer?: (name:string,parent:string)=>void;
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
  minWidth: 0,
  boxSizing: "border-box",
  overflow: "hidden",
  background: "#151a22",
  color: "#d7dee8",
  fontFamily: '"Segoe UI", system-ui, -apple-system, sans-serif',
  fontSize: "var(--ui-fs-body, 11px)",
  fontVariantNumeric: "tabular-nums",
  userSelect: "none",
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
  layers:authoredLayers,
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
  orderedLayers = [],
  onMoveLayer,
  documentSession,hierarchy,onReparentLayer,onCreateSublayer,
}: RhinoLayerPanelProps) {
  const zh = language === "zh-CN";
  const review=useSyncExternalStore(subscribeNativeTomoAiInspection,readNativeTomoAiInspection,()=>undefined);
  const layers=useMemo(()=>review?authoredLayers.map(l=>review.byName[l.name]===undefined?l:{...l,visible:review.byName[l.name]}):authoredLayers,
    [authoredLayers,review]);
  // Header and rows must reserve the same optional LayIso slot.
  const layerGrid: CSSProperties = {
    display: "grid",
    gridTemplateColumns: `12px minmax(56px, 1fr) 20px repeat(${onIsolateLayer ? 3 : 2}, 15px) 20px 20px`,
    alignItems: "center",
    gap: 2,
  };
  const [query, setQuery] = useState("");
  const [creating, setCreating] = useState(false);
  const [newParent,setNewParent]=useState<string|null>(null);
  const dragging=useRef<string|null>(null);
  const [dragName,setDragName]=useState<string|null>(null),[dropTarget,setDropTarget]=useState<string|null>(null);
  const endDrag=()=>{dragging.current=null;setDragName(null);setDropTarget(null);};
  const [newLayerName, setNewLayerName] = useState("");
  const [selection, setSelection] = useState<string | null>(null);
  const [toolsOpen, setToolsOpen] = useState(false);
  const search = useRef<HTMLInputElement>(null);
  useEffect(() => {
    setSelection(null); setQuery(""); setCreating(false); setToolsOpen(false); setMenu(null);setNewParent(null);endDrag();
  }, [documentSession]);

  const queryNorm = query.trim().toLowerCase();
  // Native parent relationships determine order and indentation; filtering never mutates them.
  const depth=new Map<string,number>(),ordered:LayerEntry[]=[];
  const visit=(parent:string|null,n:number)=>{for(const layer of layers){if(!depth.has(layer.name)&&(hierarchy?.parents[layer.name]??null)===parent){depth.set(layer.name,n);ordered.push(layer);visit(layer.name,n+1);}}};
  visit(null,0);
  for(const layer of layers)if(!depth.has(layer.name)){depth.set(layer.name,0);ordered.push(layer);}
  const filtered=ordered.filter(layer=>!queryNorm||layer.name.toLowerCase().includes(queryNorm));
  const canDrop=(source:string|null,parent:string|null)=>{
    if(!source||!hierarchy?.eligible.has(source)||!onReparentLayer||source===parent||(hierarchy.parents[source]??null)===parent)return false;
    if(parent!==null&&!hierarchy.eligible.has(parent))return false;
    for(let node=parent;node;node=hierarchy.parents[node]??null)if(node===source)return false;
    return true;
  };
  const drop=(parent:string|null)=>{const source=dragging.current;if(canDrop(source,parent))onReparentLayer?.(source!,parent);endDrag();};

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

  const selected = selection !== null && layers.some(layer => layer.name === selection) ? selection : null;
  const orderIndex = selected === null ? -1 : orderedLayers.indexOf(selected);
  const deleteDisabled = selected === null || selected === "Default" || selected === activeLayer || orderIndex < 0 || layers.length <= 1;

  const newNameTaken =
    newLayerName.trim().length > 0 &&
    layers.some((l) => l.name.toLowerCase() === newLayerName.trim().toLowerCase());

  const openCreator = (parent:string|null=null): void => {
    setNewParent(parent);
    setNewLayerName(nextLayerName(layers));
    setCreating(true);
  };

  const submitNewLayer = (e: FormEvent<HTMLFormElement>): void => {
    e.preventDefault();
    const name = newLayerName.trim();
    if (!name || newNameTaken) return;
    if(newParent!==null)onCreateSublayer?.(name,newParent);else onAddLayer(name);
    setSelection(name);
    setCreating(false);
    setNewLayerName("");
  };

  const onSearchKeyDown = (e: KeyboardEvent<HTMLInputElement>): void => {
    if (e.key === "Escape") setQuery("");
  };

  const footerSummary = zh
    ? `共 ${layers.length} 个图层，已选择 ${selected ? 1 : 0} 个图层`
    : `${layers.length} ${layers.length === 1 ? "layer" : "layers"} · ${selected ? 1 : 0} selected`;
  const childUnavailable = zh ? "当前文档不支持子图层" : "Sublayers are unavailable in this document format";

  return (
    <div style={ROOT_STYLE} role="region" aria-label={zh ? "图层管理器" : "Layer Manager"}>
      <div className="rhino-layer-tools" role="group" aria-label={zh ? "图层操作" : "Layer controls"}>
        <button type="button" aria-label={zh ? "新建图层" : "New Layer"} title={zh ? "创建新的图层以组织模型物件。" : "Create a new layer to organize model objects."} onClick={()=>openCreator()}>
          <RhinoLayerToolIcon kind="newLayer" />
        </button>
        <button type="button" aria-label={zh ? "新建子图层" : "New Sublayer"} title={hierarchy&&onCreateSublayer?(zh?"在选中图层下创建子图层":"Create a child of the selected layer"):childUnavailable} disabled={!selected||!hierarchy?.eligible.has(selected)||!onCreateSublayer} onClick={()=>{if(selected)openCreator(selected);}}>
          <RhinoLayerToolIcon kind="newSublayer" />
        </button>
        <button type="button" aria-label={zh ? "删除图层" : "Delete Layer"} title={zh ? "删除当前选中的图层。" : "Delete the selected layer."} disabled={deleteDisabled}
          onClick={() => { if (selected && !deleteDisabled) onDeleteLayer(selected); }}>
          <RhinoLayerToolIcon kind="delete" />
        </button>
        <button type="button" aria-label={zh ? "向上移动图层" : "Move Layer Up"} title={zh ? "将选中图层在列表中上移。" : "Move the selected layer up in the list."} disabled={!onMoveLayer || orderIndex <= 0}
          onClick={() => { if (selected) onMoveLayer?.(selected, -1); }}>
          <RhinoLayerToolIcon kind="moveUp" />
        </button>
        <button type="button" aria-label={zh ? "向下移动图层" : "Move Layer Down"} title={zh ? "将选中图层在列表中下移。" : "Move the selected layer down in the list."}
          disabled={!onMoveLayer || orderIndex < 0 || orderIndex >= orderedLayers.length - 1}
          onClick={() => { if (selected) onMoveLayer?.(selected, 1); }}>
          <RhinoLayerToolIcon kind="moveDown" />
        </button>
        <button type="button" aria-label={zh ? "过滤图层" : "Filter Layers"} title={zh ? "按名称筛选图层列表。" : "Filter layers by name."} onClick={() => search.current?.focus()}>
          <RhinoLayerToolIcon kind="filter" />
        </button>
        <button type="button" aria-label={zh ? "图层工具" : "Layer Tools"} title={zh ? "打开其他图层管理操作。" : "Open additional layer management actions."} aria-expanded={toolsOpen}
          onClick={() => setToolsOpen(open=>!open)}>
          <RhinoLayerToolIcon kind="tools" />
        </button>
      </div>
      {toolsOpen && (
        <div className="rhino-layer-tools__actions">
          {onShowAll && <button type="button" onClick={() => { onShowAll(); setToolsOpen(false); }}>
            {zh ? "显示全部图层" : "Show All Layers"}
          </button>}
          {onUnlockAll && <button type="button" onClick={() => { onUnlockAll(); setToolsOpen(false); }}>
            {zh ? "解锁全部图层" : "Unlock All Layers"}
          </button>}
          {onImportCad && <button type="button" onClick={() => { onImportCad(); setToolsOpen(false); }}>
            {zh ? "导入 CAD" : "Import DXF / DWG"}
          </button>}
        </div>
      )}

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
              fontSize: "var(--ui-fs-body, 11px)",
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
        <span aria-hidden="true" style={{ display: "inline-flex", alignItems: "center", flex: "none", color: "#8b98a9" }}>
          <RhinoLayerRowIcon kind="search" size={13} />
        </span>
        <input
          ref={search}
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
            fontSize: "var(--ui-fs-body, 11px)",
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

      <div className="rhino-layer-table-scroll" role="table" aria-label={zh ? "图层列表" : "Layers"}>
      <div className="rhino-layer-table-content">
      {/* ── Column header ──────────────────────────────────────────── */}
      <div
        aria-hidden="true"
        className="rhino-layer-table-header"
        style={{
          ...layerGrid,
          padding: "2px 5px",
          borderBottom: "1px solid #232b36",
          color: "#7d8b9d",
          fontSize: "var(--ui-fs-meta, 10px)",
          fontWeight: 600,
          letterSpacing: 0.3,
          flex: "none",
          minWidth: 0,
          boxSizing: "border-box",
        }}
      >
        <span style={{ display: "flex", justifyContent: "center", alignItems: "center" }}>
          <RhinoLayerRowIcon kind="check" size={11} />
        </span>
        <span style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
          {zh ? "图层" : "Layer"}
        </span>
        <span style={{ textAlign: "center", whiteSpace: "nowrap" }}>{zh ? "对象" : "Count"}</span>
        <span style={{ display: "flex", justifyContent: "center", alignItems: "center" }}>
          <RhinoLayerRowIcon kind="bulb" active size={12} />
        </span>
        {onIsolateLayer && (
          <span style={{ display: "flex", justifyContent: "center", alignItems: "center" }} title={zh ? "隔离图层" : "Isolate layer"}>
            <RhinoLayerRowIcon kind="isolate" size={12} />
          </span>
        )}
        <span style={{ display: "flex", justifyContent: "center", alignItems: "center" }}>
          <RhinoLayerRowIcon kind="lock" active size={12} />
        </span>
        <span style={{ textAlign: "center", whiteSpace: "nowrap" }}>{zh ? "颜色" : "Color"}</span>
        <span style={{ textAlign: "center", whiteSpace: "nowrap" }}>{zh ? "材质" : "Material"}</span>
      </div>

      {/* ── Dense layer table ──────────────────────────────────────── */}
      <div role="rowgroup">
        {dragName&&canDrop(dragName,null)&&<div className="rhino-layer-root-drop" onDragOver={e=>{e.preventDefault();e.dataTransfer.dropEffect="move";}} onDrop={e=>{e.preventDefault();drop(null);}}>{zh?"拖到此处移至根图层":"Drop here to move to root"}</div>}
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
              aria-selected={selected === layer.name}
              tabIndex={0}
              draggable={!!hierarchy?.eligible.has(layer.name)&&!!onReparentLayer}
              title={hierarchy?.eligible.has(layer.name)?(zh?"拖到另一个图层设为子图层":"Drag onto another layer to make a sublayer"):undefined}
              onDragStart={e=>{if(!hierarchy?.eligible.has(layer.name))return;dragging.current=layer.name;setDragName(layer.name);e.dataTransfer.effectAllowed="move";e.dataTransfer.setData("text/plain",layer.name);}}
              onDragEnd={endDrag}
              onDragOver={e=>{if(canDrop(dragging.current,layer.name)){e.preventDefault();e.dataTransfer.dropEffect="move";setDropTarget(layer.name);}}}
              onDragLeave={()=>setDropTarget(current=>current===layer.name?null:current)}
              onDrop={e=>{e.preventDefault();e.stopPropagation();drop(layer.name);}}
              onClick={() => setSelection(layer.name)}
              onKeyDown={event => {
                if (event.target === event.currentTarget && (event.key === " " || event.key === "Enter")) {
                  event.preventDefault(); event.stopPropagation(); setSelection(layer.name);
                }
              }}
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
                padding: "2px 5px",
                background: dropTarget===layer.name?"#335b7b":selected === layer.name ? "#24304a" : "#1b212b",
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
                {isActive ? <RhinoLayerRowIcon kind="check" size={13} /> : null}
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
                  padding: `1px 2px 1px ${2+(depth.get(layer.name)??0)*12}px`,
                  border: "none",
                  borderRadius: 3,
                  background: "transparent",
                  color: layer.visible ? "#e6edf5" : "#77859a",
                  fontSize: "var(--ui-fs-body, 11px)",
                  fontWeight: isActive ? 700 : 500,
                  textAlign: "left",
                  cursor: "pointer",
                  overflow: "hidden",
                }}
              >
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
                  fontSize: "var(--ui-fs-meta, 10px)",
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
                  width: 15,
                  height: 20,
                  padding: 0,
                  border: "none",
                  borderRadius: 3,
                  background: "transparent",
                  fontSize: 11,
                  lineHeight: 1,
                  opacity: layer.visible ? 1 : 0.72,
                  cursor: "pointer",
                }}
              >
                <RhinoLayerRowIcon kind="bulb" active={layer.visible} size={14} />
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
                    width: 15,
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
                  <RhinoLayerRowIcon kind="isolate" size={13} />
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
                  width: 15,
                  height: 20,
                  padding: 0,
                  border: "none",
                  borderRadius: 3,
                  background: "transparent",
                  fontSize: 11,
                  lineHeight: 1,
                  opacity: layer.locked ? 1 : 0.72,
                  cursor: "pointer",
                }}
              >
                <RhinoLayerRowIcon kind="lock" active={layer.locked} size={13} />
              </button>

              {/* Color swatch — native 14×14 color input */}
              <input
                type="color"
                value={hex}
                title={`${zh ? "颜色" : "Color"}: ${hex}`}
                aria-label={`${zh ? "图层颜色" : "Layer color"} ${layer.name}: ${hex}`}
                onChange={(e) => onChangeColor(layer.name, e.target.value)}
                style={{
                  width: 13,
                  height: 13,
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
              <span style={{ color: "#7d8b9d", textAlign: "center" }}
                title={zh ? "当前文档不支持图层材质" : "Layer-level materials are unavailable in this document format"}>—</span>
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
      </div>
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
            {canDrop(target.name,null)&&<button type="button" role="menuitem" className="vp-title-menu__item" onClick={()=>{setMenu(null);onReparentLayer?.(target.name,null);}}>{zh?"移至根图层":"Move to root"}</button>}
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
          fontSize: "var(--ui-fs-meta, 10px)",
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
