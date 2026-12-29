import { useEffect, useMemo, useRef, useState } from "react";
import type { CSSProperties } from "react";
import {
  Circle,
  Command,
  Cone,
  Copy,
  Cylinder,
  Donut,
  Eye,
  EyeOff,
  FlipHorizontal2,
  GripHorizontal,
  LayoutGrid,
  Orbit,
  Pin,
  PinOff,
  Pyramid,
  Rotate3d,
  Scaling,
  Search,
  Spline,
  Square,
  Star,
  Torus,
  X,
} from "lucide-react";
import type { LucideIcon } from "lucide-react";
import { cadTool } from "./CadIcon";
import { iconForCommand as ribbonIcon } from "../rhino/toolbarConfig";
import { canFavoriteCommand, MAX_POPUP_FAVORITES, setPopupFavorites, usePopupFavorites } from "../rhino/popupFavorites";
import { popupCommands } from "../rhino/popupCommands";
import { formatRhinoCommandTooltip,useRhinoCommandCopy } from "./commandCopyPresentation";
import type { CommandLogEntry } from "../types/blueprint";
import { t } from "../i18n";
import type { AppLanguage } from "../i18n";

export interface MiddleMousePopupProps {
  open: boolean;
  position: { x: number; y: number };
  pinned: boolean;
  commands: string[];
  logs: CommandLogEntry[];
  aliases?: Record<string,string>;
  busy: boolean;
  onClose: () => void;
  onTogglePin: () => void;
  onRunCommand: (commandName: string) => void;
  onPositionChange: (pos: { x: number; y: number }) => void;
  language?: AppLanguage;
}

const POPUP_WIDTH = 396;
const POPUP_HEADER_H = 34;
const POPUP_FILTER_H = 38;
const POPUP_MAX_HEIGHT = 490;

// Reuse the ribbon's stable command glyphs and the viewport HUD's view tools.
const zoomSelected = cadTool("zoomSelected");
const fourView = cadTool("fourView");
const gumball = cadTool("gumball");

function iconForCommand(name: string): LucideIcon {
  switch (name) {
    case "Line": case "Polyline": case "Arc": case "Rectangle":
    case "Box": case "ExtrudeCrv": case "Move": case "Rotate": case "Scale":
    case "Split": case "SelAll": case "ChangeLayer": case "ZoomExtents":
      return ribbonIcon(name);
    case "ZoomSelected":
      return zoomSelected;
    case "4View":
      return fourView;
    case "Gumball":
      return gumball;
    case "Circle":
      return Circle;
    case "Polygon":
      return Square;
    case "Helix":
      return Spline;
    case "InterpCrv":
      return Spline;
    case "Cylinder":
      return Cylinder;
    case "Sphere":
      return Circle;
    case "Cone":
      return Cone;
    case "Torus":
      return Torus;
    case "Plane":
      return Square;
    case "Pipe":
      return Donut;
    case "TwistTower":
      return Pyramid;
    case "Copy":
      return Copy;
    case "Scale1D":
      return Scaling;
    case "Mirror":
      return FlipHorizontal2;
    case "Twist":
      return Rotate3d;
    case "ArrayLinear":
      return LayoutGrid;
    case "ArrayPolar":
      return Orbit;
    case "Hide":
      return EyeOff;
    case "Show":
      return Eye;
    default:
      return Command;
  }
}

function clampToViewport(
  pos: { x: number; y: number },
  approxHeight: number,
): { x: number; y: number } {
  const vw = typeof window !== "undefined" ? window.innerWidth : 1024;
  const vh = typeof window !== "undefined" ? window.innerHeight : 768;
  const maxX = Math.max(8, vw - POPUP_WIDTH - 8);
  const maxY = Math.max(8, vh - approxHeight - 8);
  return {
    x: Math.min(Math.max(8, pos.x), maxX),
    y: Math.min(Math.max(8, pos.y), maxY),
  };
}

const headerBtnStyle: CSSProperties = {
  display: "inline-grid",
  placeItems: "center",
  width: 24,
  height: 24,
  borderRadius: 6,
  border: "1px solid transparent",
  background: "transparent",
  color: "var(--text-2)",
  flex: "none",
};

export default function MiddleMousePopup({
  open,
  position,
  pinned,
  commands, logs, aliases, busy,
  onClose,
  onTogglePin,
  onRunCommand,
  onPositionChange,
  language = "en",
}: MiddleMousePopupProps) {
  const favorites = usePopupFavorites();
  const [sessionOnly, setSessionOnly] = useState(false);
  const [filter, setFilter] = useState("");
  const rootRef = useRef<HTMLDivElement | null>(null);
  const dragRef = useRef<{ startX: number; startY: number; origX: number; origY: number } | null>(
    null,
  );
  const [dragging, setDragging] = useState(false);

  // Fresh filter each time the popup is summoned.
  useEffect(() => {
    if (open) setFilter("");
  }, [open]);

  // Escape closes just this palette; pinned palettes ignore outside clicks.
  useEffect(() => {
    if (!open) return;
    const onPointerDown = (e: PointerEvent) => {
      const root = rootRef.current;
      if (!pinned && root && e.target instanceof Node && !root.contains(e.target)) onClose();
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || e.isComposing) return;
      e.stopPropagation();
      e.preventDefault();
      onClose();
      document.querySelector<HTMLCanvasElement>("[data-testid='viewport-canvas'], canvas")?.focus({ preventScroll: true });
    };
    document.addEventListener("pointerdown", onPointerDown, true);
    document.addEventListener("keydown", onKeyDown, true);
    return () => {
      document.removeEventListener("pointerdown", onPointerDown, true);
      document.removeEventListener("keydown", onKeyDown, true);
    };
  }, [open, pinned, onClose]);

  // Dragging (header) — follows the pointer until release.
  useEffect(() => {
    if (!dragging) return;
    const onMove = (e: PointerEvent) => {
      const drag = dragRef.current;
      if (!drag) return;
      onPositionChange({
        x: drag.origX + (e.clientX - drag.startX),
        y: drag.origY + (e.clientY - drag.startY),
      });
    };
    const onUp = () => {
      dragRef.current = null;
      setDragging(false);
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    return () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
    };
  }, [dragging, onPositionChange]);

  const groups = useMemo(() => popupCommands(commands, logs, aliases, language, filter, favorites),
    [commands, logs, aliases, language, filter, favorites]);
  useRhinoCommandCopy(open && groups.length > 0);
  const zh = language === "zh-CN";
  const focusResult = (delta:number) => {
    const buttons = Array.from(rootRef.current?.querySelectorAll<HTMLButtonElement>("button[data-popup-command]:enabled") ?? []);
    if (!buttons.length) return;
    const i = buttons.findIndex(button => button === document.activeElement);
    const entry = delta < 0 ? buttons.length - 1 : 0;
    buttons[i < 0 ? entry : (i + delta + buttons.length) % buttons.length].focus();
  };

  if (!open) return null;

  // Filtering changes the list height, not the position of the search field.
  const clamped = clampToViewport(position, POPUP_MAX_HEIGHT);

  const runCommand = (name: string) => {
    onRunCommand(name);
    if (!pinned) onClose();
  };

  /* Popup pointer events must never reach the 3D viewport underneath —
     otherwise a popup command click also fires a viewport pick / RMB repeat
     and re-launches the command (the ExtrudeCrv duplicate-solid bug).
     `stopPropagation` on capture-sensitive pointer AND mouse events covers
     both React and native listeners on the wrapper below. */
  const stopViewportEvents = (e: { stopPropagation: () => void }) => {
    e.stopPropagation();
  };

  return (
    <div
      ref={rootRef}
      role="dialog"
      aria-label={t(language, "middleMouse.aria", "Middle-mouse popup toolbar")}
      onKeyDown={e => {
        e.stopPropagation();
        if (e.nativeEvent.isComposing) return;
        const button = (e.target as HTMLElement).hasAttribute("data-popup-command");
        if (!button && !(e.target instanceof HTMLInputElement)) return;
        const delta = e.key === "ArrowDown" ? (button ? 2 : 1) : e.key === "ArrowUp" ? -2 :
          button && e.key === "ArrowRight" ? 1 : button && e.key === "ArrowLeft" ? -1 : 0;
        if (delta) { e.preventDefault(); focusResult(delta); }
      }}
      onPointerDown={stopViewportEvents}
      onPointerUp={stopViewportEvents}
      onMouseDown={stopViewportEvents}
      onMouseUp={stopViewportEvents}
      onClick={stopViewportEvents}
      onContextMenu={(e) => {
        e.stopPropagation();
        if (!(e.target instanceof HTMLInputElement)) e.preventDefault();
      }}
      style={{
        position: "fixed",
        left: clamped.x,
        top: clamped.y,
        width: POPUP_WIDTH,
        maxWidth: "calc(100vw - 16px)",
        maxHeight: `min(${POPUP_MAX_HEIGHT}px, calc(100dvh - 16px))`,
        display: "flex",
        flexDirection: "column",
        borderRadius: 10,
        border: "1px solid var(--line-strong)",
        background: "linear-gradient(180deg, var(--bg-3), var(--bg-2))",
        boxShadow: "0 22px 54px rgba(0,0,0,0.65), 0 0 0 1px rgba(255,255,255,0.05)",
        zIndex: 80,
        overflow: "hidden",
        fontFamily: "var(--sans)",
      }}
    >
      <div
        title={zh ? "拖动以移动命令面板" : "Drag to move the popup"}
        onPointerDown={(e) => {
          if ((e.target as HTMLElement).closest("button, input")) return;
          dragRef.current = {
            startX: e.clientX,
            startY: e.clientY,
            origX: clamped.x,
            origY: clamped.y,
          };
          setDragging(true);
        }}
        style={{
          flex: "none",
          display: "flex",
          alignItems: "center",
          gap: 6,
          height: POPUP_HEADER_H,
          padding: "0 6px 0 10px",
          background: "linear-gradient(180deg, #2b333f, #20262f)",
          borderBottom: "1px solid #05070a",
          cursor: dragging ? "grabbing" : "grab",
          userSelect: "none",
          touchAction: "none",
        }}
      >
        <GripHorizontal size={14} style={{ color: "var(--text-3)" }} />
        <span
          style={{
            flex: 1,
            minWidth: 0,
            fontSize: 11.5,
            fontWeight: 700,
            letterSpacing: "0.04em",
            color: "var(--text-1)",
            overflow: "hidden",
            textOverflow: "ellipsis",
            whiteSpace: "nowrap",
          }}
        >
          {zh ? "快捷命令" : "Quick commands"}
          {pinned && (
            <span style={{ marginLeft: 6, color: "var(--amber)", fontSize: 10 }}>
              {zh ? "已固定" : "Pinned"}
            </span>
          )}
        </span>
        <button
          type="button"
          aria-pressed={pinned}
          title={zh ? (pinned ? "取消固定" : "固定命令面板") : (pinned ? "Unpin popup" : "Pin popup")}
          onClick={(e) => {
            e.currentTarget.blur();
            onTogglePin();
          }}
          style={{
            ...headerBtnStyle,
            color: pinned ? "var(--amber)" : "var(--text-2)",
            borderColor: pinned ? "var(--amber)" : "transparent",
          }}
        >
          {pinned ? <PinOff size={14} /> : <Pin size={14} />}
        </button>
        <button
          type="button"
          title={zh ? "关闭 (Esc)" : "Close (Esc)"}
          onClick={(e) => {
            e.currentTarget.blur();
            onClose();
          }}
          style={headerBtnStyle}
        >
          <X size={14} />
        </button>
      </div>

      <div
        style={{
          flex: "none",
          display: "flex",
          alignItems: "center",
          gap: 7,
          height: POPUP_FILTER_H,
          padding: "0 10px",
          background: "#141a21",
          borderBottom: "1px solid #05070a",
        }}
      >
        <Search size={13} style={{ color: "var(--text-3)", flex: "none" }} />
        <input
          autoFocus
          value={filter}
          onChange={(e) => setFilter(e.target.value)}
          placeholder={zh ? "搜索命令或别名 · ↓ 选择" : "Search commands or aliases · ↓ to select"}
          aria-label={zh ? "搜索快捷命令" : "Filter popup commands"}
          spellCheck={false}
          autoComplete="off"
          style={{
            flex: 1,
            minWidth: 0,
            background: "transparent",
            border: "none",
            color: "var(--text-0)",
            fontSize: 12.5,
          }}
        />
      </div>

      {sessionOnly && <div role="status" style={{ padding: 8, fontSize: 12 }}>
        {zh ? "无法保存收藏，仅本次生效。" : "Favorites are available for this session only."}
      </div>}
      {busy && <div role="status" style={{ padding: 8 }}>{zh ? "请先完成当前命令" : "Finish the current command first"}</div>}
      <div style={{ overflowY: "auto", minHeight: 0, padding: "8px 8px 10px" }}>
        {!groups.some(group => group.items.length) ? (
          <div style={{ padding: 14, fontSize: 12, color: "var(--text-2)", textAlign: "center" }}>
            {zh ? "未找到命令" : "No commands match"} “{filter}”.
          </div>
        ) : (
          groups.map((group) => (
            <div key={group.category} style={{ marginBottom: 8 }}>
              <div
                style={{
                  padding: "2px 4px 5px",
                  fontSize: 11,
                  fontWeight: 800,
                  letterSpacing: "0.1em",
                  textTransform: "uppercase",
                  color: "var(--text-2)",
                }}
              >
                {group.category}
              </div>
              <div
                style={{
                  display: "grid",
                  gridTemplateColumns: "repeat(2, minmax(0, 1fr))",
                  gap: 4,
                }}
              >
                {group.items.map((spec) => {
                  const name = spec.name;
                  const Icon = iconForCommand(name);
                  const label = t(language, "cmd." + name, name);
                  const saved = favorites.includes(name);
                  const full = !saved && favorites.length >= MAX_POPUP_FAVORITES;
                  const favoriteLabel = saved
                    ? (zh ? `取消收藏：${label}` : `Remove ${label} from favorites`)
                    : (zh ? `收藏：${label}` : `Add ${label} to favorites`);
                  return (
                    <div key={name} style={{ display: "flex", alignItems: "center", minWidth: 0 }}>
                    <button
                      data-popup-command={name}
                      disabled={busy}
                      type="button"
                      title={formatRhinoCommandTooltip(spec)}
                      onClick={(e) => {
                        /* Blur so a following Space/Enter never re-fires this
                           button, and stop the click reaching the viewport. */
                        e.currentTarget.blur();
                        e.stopPropagation();
                        e.preventDefault();
                        runCommand(name);
                      }}
                      onPointerDown={(e) => {
                        e.stopPropagation();
                      }}
                      onMouseDown={(e) => {
                        e.stopPropagation();
                      }}
                      style={{
                        display: "flex",
                        flexDirection: "row",
                        alignItems: "center",
                        justifyContent: "flex-start",
                        gap: 8,
                        flex: 1,
                        minWidth: 0,
                        minHeight: 38,
                        padding: "6px 8px",
                        borderRadius: 7,
                        border: "1px solid transparent",
                        background: "transparent",
                        color: "var(--text-1)",
                      }}
                      onMouseEnter={(e) => {
                        e.currentTarget.style.background = "#27384c";
                        e.currentTarget.style.borderColor = "var(--accent-soft)";
                        e.currentTarget.style.color = "#bfe3ff";
                      }}
                      onMouseLeave={(e) => {
                        e.currentTarget.style.background = "transparent";
                        e.currentTarget.style.borderColor = "transparent";
                        e.currentTarget.style.color = "var(--text-1)";
                      }}
                    >
                      <Icon size={17} aria-hidden style={{ flex: "none" }} />
                      <span style={{ fontSize: 12.5, lineHeight: 1.25, textAlign: "left", overflowWrap: "anywhere" }}>
                        {label}
                      </span>
                    </button>
                    {canFavoriteCommand(name) && <button
                      type="button"
                      data-popup-favorite={name}
                      aria-pressed={saved}
                      aria-label={favoriteLabel}
                      title={full ? (zh ? `最多收藏 ${MAX_POPUP_FAVORITES} 条命令，请先取消一项。`
                        : `Limit: ${MAX_POPUP_FAVORITES} favorites. Remove one first.`) : favoriteLabel}
                      disabled={full || busy}
                      onClick={(e) => {
                        e.stopPropagation();
                        // A group change unmounts the focused star. Keep the
                        // next Enter inside the palette, not in the viewport.
                        if (!filter.trim()) rootRef.current?.querySelector("input")?.focus();
                        const next = saved ? favorites.filter(item => item !== name) : [...favorites, name];
                        setSessionOnly(!setPopupFavorites(next));
                      }}
                      style={{ ...headerBtnStyle, width: 28, height: 30, opacity: full ? 0.5 : 1,
                        color: saved ? "var(--amber)" : "var(--text-2)" }}
                    >
                      <Star size={14} fill={saved ? "currentColor" : "none"} aria-hidden />
                    </button>}
                    </div>
                  );
                })}
              </div>
            </div>
          ))
        )}
      </div>
    </div>
  );
}
