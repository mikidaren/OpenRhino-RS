import { useEffect, useMemo, useRef, useState } from "react";
import type { CSSProperties } from "react";
import {
  Box,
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
  Minus,
  Move,
  Orbit,
  Pin,
  PinOff,
  Pyramid,
  RectangleHorizontal,
  Rotate3d,
  RotateCw,
  Scaling,
  Search,
  Spline,
  Square,
  Torus,
  Waypoints,
  X,
} from "lucide-react";
import type { LucideIcon } from "lucide-react";
import { findCommandSpec } from "../rhino/commands";
import type { RhinoCommandSpec } from "../rhino/commands";
import { t } from "../i18n";
import type { AppLanguage } from "../i18n";

export interface MiddleMousePopupProps {
  open: boolean;
  position: { x: number; y: number };
  pinned: boolean;
  commands: string[];
  onClose: () => void;
  onTogglePin: () => void;
  onRunCommand: (commandName: string) => void;
  onPositionChange: (pos: { x: number; y: number }) => void;
  language?: AppLanguage;
}

const POPUP_WIDTH = 348;
const POPUP_HEADER_H = 34;
const POPUP_FILTER_H = 38;
const POPUP_ROW_H = 58;
const POPUP_PADDING = 16;

function iconForCommand(name: string): LucideIcon {
  switch (name) {
    case "Line":
      return Minus;
    case "Polyline":
      return Waypoints;
    case "Circle":
      return Circle;
    case "Arc":
      return Orbit;
    case "Rectangle":
      return RectangleHorizontal;
    case "Polygon":
      return Square;
    case "Helix":
      return Spline;
    case "InterpCrv":
      return Spline;
    case "Box":
      return Box;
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
    case "ExtrudeCrv":
      return Box;
    case "Pipe":
      return Donut;
    case "TwistTower":
      return Pyramid;
    case "Move":
      return Move;
    case "Copy":
      return Copy;
    case "Rotate":
      return RotateCw;
    case "Scale":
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
    case "ZoomExtents":
      return Square;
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
  commands,
  onClose,
  onTogglePin,
  onRunCommand,
  onPositionChange,
  language = "en",
}: MiddleMousePopupProps) {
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

  // Unpinned: close on Escape or on a pointer-down outside the popup.
  useEffect(() => {
    if (!open || pinned) return;
    const onPointerDown = (e: PointerEvent) => {
      const root = rootRef.current;
      if (root && e.target instanceof Node && !root.contains(e.target)) onClose();
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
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

  const resolved = useMemo<{ name: string; spec: RhinoCommandSpec | null }[]>(
    () =>
      commands.map((name) => ({
        name,
        spec: findCommandSpec(name),
      })),
    [commands],
  );

  const needle = filter.trim().toLowerCase();
  const visible = useMemo(() => {
    if (!needle) return resolved;
    return resolved.filter(({ name, spec }) => {
      if (name.toLowerCase().includes(needle)) return true;
      if (!spec) return false;
      return (
        spec.summary.toLowerCase().includes(needle) ||
        spec.aliases.some((alias) => alias.toLowerCase().includes(needle))
      );
    });
  }, [resolved, needle]);

  // Group by category, preserving first-seen order of the command list.
  const groups = useMemo(() => {
    const order: string[] = [];
    const byCategory = new Map<string, { name: string; spec: RhinoCommandSpec | null }[]>();
    for (const item of visible) {
      const category = item.spec?.category ?? "Standard";
      if (!byCategory.has(category)) {
        byCategory.set(category, []);
        order.push(category);
      }
      byCategory.get(category)?.push(item);
    }
    return order.map((category) => ({ category, items: byCategory.get(category) ?? [] }));
  }, [visible]);

  if (!open) return null;

  const groupHeadings = groups.length;
  const rows = groups.reduce(
    (sum, group) => sum + Math.ceil(Math.max(1, group.items.length) / 4),
    0,
  );
  const approxHeight =
    POPUP_HEADER_H +
    POPUP_FILTER_H +
    rows * POPUP_ROW_H +
    groupHeadings * 22 +
    POPUP_PADDING;
  const clamped = clampToViewport(position, approxHeight);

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
      onPointerDown={stopViewportEvents}
      onPointerUp={stopViewportEvents}
      onMouseDown={stopViewportEvents}
      onMouseUp={stopViewportEvents}
      onClick={stopViewportEvents}
      onContextMenu={(e) => {
        e.stopPropagation();
        e.preventDefault();
      }}
      style={{
        position: "fixed",
        left: clamped.x,
        top: clamped.y,
        width: POPUP_WIDTH,
        maxHeight: "calc(100dvh - 16px)",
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
        title="Drag to move the popup"
        onPointerDown={(e) => {
          if ((e.target as HTMLElement).closest("button, input")) return;
          dragRef.current = {
            startX: e.clientX,
            startY: e.clientY,
            origX: position.x,
            origY: position.y,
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
          {t(language, "middleMouse.title", "Popup Toolbar")}
          {pinned && (
            <span style={{ marginLeft: 6, color: "var(--amber)", fontSize: 10 }}>
              {t(language, "mmb.pinned", "pinned")}
            </span>
          )}
        </span>
        <button
          type="button"
          aria-pressed={pinned}
          title={pinned ? "Unpin (close on outside click / Esc / run)" : "Pin popup so it stays open and draggable"}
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
          title="Close (Esc)"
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
          onKeyDown={(e) => {
            if (e.key === "Escape") {
              e.preventDefault();
              if (!pinned) onClose();
            }
          }}
          placeholder={t(language, "mmb.filter", "Filter commands…")}
          aria-label={t(language, "mmb.filterAria", "Filter popup commands")}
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

      <div style={{ overflowY: "auto", minHeight: 0, padding: "8px 8px 10px" }}>
        {visible.length === 0 ? (
          <div style={{ padding: 14, fontSize: 12, color: "var(--text-2)", textAlign: "center" }}>
            {t(language, "mmb.noMatch", "No commands match")} “{filter}”.
          </div>
        ) : (
          groups.map((group) => (
            <div key={group.category} style={{ marginBottom: 8 }}>
              <div
                style={{
                  padding: "2px 4px 5px",
                  fontSize: 9.5,
                  fontWeight: 800,
                  letterSpacing: "0.1em",
                  textTransform: "uppercase",
                  color: "var(--text-3)",
                }}
              >
                {group.category}
              </div>
              <div
                style={{
                  display: "grid",
                  gridTemplateColumns: "repeat(4, 1fr)",
                  gap: 4,
                }}
              >
                {group.items.map(({ name, spec }) => {
                  const Icon = iconForCommand(spec?.name ?? name);
                  const canonical = spec?.name ?? name;
                  const aliasHint =
                    spec && spec.aliases.length > 0 ? ` [${spec.aliases.join("] [")}]` : "";
                  const shortcutHint = spec?.shortcut ? ` (${spec.shortcut})` : "";
                  return (
                    <button
                      key={name}
                      type="button"
                      title={`${canonical}${aliasHint}${shortcutHint}${spec ? ` — ${spec.summary}` : ""}`}
                      onClick={(e) => {
                        /* Blur so a following Space/Enter never re-fires this
                           button, and stop the click reaching the viewport. */
                        e.currentTarget.blur();
                        e.stopPropagation();
                        e.preventDefault();
                        runCommand(canonical);
                      }}
                      onPointerDown={(e) => {
                        e.stopPropagation();
                      }}
                      onMouseDown={(e) => {
                        e.stopPropagation();
                      }}
                      style={{
                        display: "flex",
                        flexDirection: "column",
                        alignItems: "center",
                        justifyContent: "center",
                        gap: 4,
                        minHeight: 52,
                        padding: "7px 2px 5px",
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
                      <Icon size={19} />
                      <span
                        style={{
                          width: "100%",
                          fontSize: 9.5,
                          lineHeight: 1.15,
                          textAlign: "center",
                          overflow: "hidden",
                          textOverflow: "ellipsis",
                          whiteSpace: "nowrap",
                        }}
                      >
                        {canonical}
                      </span>
                    </button>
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
