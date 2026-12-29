import { useEffect, useState } from "react";
import type { CSSProperties } from "react";
import { Bookmark, Camera, Trash2 } from "lucide-react";
import type { AppLanguage } from "../i18n/index";

export interface NamedViewBookmark {
  scene?:import("../scenes/model").SceneData;
  render?:import("../core/projectIO").RenderViewSettings;
  id: string;
  name: string;
  position: [number, number, number];
  target: [number, number, number];
  createdAt: number;
}

export interface NamedViewsPopoverProps {
  open: boolean;
  views: NamedViewBookmark[];
  language?: AppLanguage;
  onSaveCurrent: (name: string) => void;
  onRestore: (view: NamedViewBookmark) => void;
  onDelete: (id: string) => void;
  onClose: () => void;
}

const panelStyle: CSSProperties = {
  position: "absolute",
  top: 12,
  right: 12,
  width: 260,
  zIndex: 30,
  display: "flex",
  flexDirection: "column",
  borderRadius: 10,
  border: "1px solid var(--line-strong, rgba(255,255,255,0.14))",
  background: "linear-gradient(180deg, #242c37, #171d26)",
  boxShadow: "0 18px 44px rgba(0,0,0,0.6), 0 0 0 1px rgba(255,255,255,0.04)",
  overflow: "hidden",
  fontFamily: "var(--sans)",
  color: "var(--text-1, #e6edf3)",
};

const headerBtnStyle: CSSProperties = {
  display: "inline-grid",
  placeItems: "center",
  width: 24,
  height: 24,
  borderRadius: 6,
  border: "1px solid transparent",
  background: "transparent",
  color: "var(--text-2, #9fb0c3)",
  flex: "none",
  cursor: "pointer",
  fontSize: 16,
  lineHeight: 1,
  padding: 0,
};

function formatCoord(value: number): string {
  return value.toFixed(1);
}

function formatPos(pos: [number, number, number]): string {
  return `pos ${formatCoord(pos[0])}, ${formatCoord(pos[1])}, ${formatCoord(pos[2])}`;
}

export default function NamedViewsPopover({
  open,
  views,
  language = "en",
  onSaveCurrent,
  onRestore,
  onDelete,
  onClose,
}: NamedViewsPopoverProps) {
  const [draft, setDraft] = useState("");
  const zh = language === "zh-CN";

  useEffect(() => {
    if (open) setDraft("");
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const prev = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || e.isComposing) return;
      e.preventDefault();
      e.stopPropagation();
      onClose();
    };
    document.addEventListener("keydown", onKeyDown, true);
    return () => {
      document.removeEventListener("keydown", onKeyDown, true);
      prev?.focus?.({ preventScroll: true });
    };
  }, [open, onClose]);

  if (!open) return null;

  const saveCurrent = () => {
    const name = draft.trim() || `View ${views.length + 1}`;
    onSaveCurrent(name);
    setDraft("");
  };

  return (
    <div
      role="dialog"
      aria-label={zh ? "命名视图" : "Named Views"}
      onPointerDown={(e) => e.stopPropagation()}
      onMouseDown={(e) => e.stopPropagation()}
      style={panelStyle}
    >
      <div
        style={{
          display: "flex",
          alignItems: "center",
          gap: 7,
          height: 34,
          padding: "0 6px 0 10px",
          background: "linear-gradient(180deg, #2b333f, #20262f)",
          borderBottom: "1px solid rgba(0,0,0,0.55)",
        }}
      >
        <Bookmark size={14} style={{ color: "var(--amber, #f5b93d)", flex: "none" }} />
        <span
          style={{
            flex: 1,
            minWidth: 0,
            fontSize: 11.5,
            fontWeight: 700,
            letterSpacing: "0.04em",
            color: "var(--text-1, #e6edf3)",
            overflow: "hidden",
            textOverflow: "ellipsis",
            whiteSpace: "nowrap",
          }}
        >
          {zh ? "命名视图" : "Named Views"}
        </span>
        <button
          type="button"
          aria-label={zh ? "关闭" : "Close"}
          title={zh ? "关闭 (Esc)" : "Close (Esc)"}
          onClick={onClose}
          style={headerBtnStyle}
        >
          ×
        </button>
      </div>

      <div
        style={{
          display: "flex",
          alignItems: "center",
          gap: 6,
          padding: "8px 10px",
          background: "#141a21",
          borderBottom: "1px solid rgba(0,0,0,0.55)",
        }}
      >
        <input
          autoFocus
          value={draft}
          onChange={(e) => setDraft(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") {
              e.preventDefault();
              saveCurrent();
            }
          }}
          placeholder="Hero 3/4"
          aria-label={zh ? "视角名称" : "View name"}
          title={zh ? "视角名称（如 Hero 3/4、Atrium Entry）" : "View name (e.g. Hero 3/4, Atrium Entry)"}
          spellCheck={false}
          autoComplete="off"
          style={{
            flex: 1,
            minWidth: 0,
            height: 26,
            borderRadius: 6,
            border: "1px solid rgba(255,255,255,0.12)",
            background: "#0e1319",
            color: "var(--text-0, #f2f6fb)",
            fontSize: 12,
            padding: "0 8px",
            outline: "none",
          }}
        />
        <button
          type="button"
          onClick={saveCurrent}
          style={{
            display: "inline-flex",
            alignItems: "center",
            gap: 5,
            height: 26,
            padding: "0 9px",
            borderRadius: 6,
            border: "1px solid rgba(255,255,255,0.14)",
            background: "#27384c",
            color: "#bfe3ff",
            fontSize: 11.5,
            fontWeight: 600,
            whiteSpace: "nowrap",
            cursor: "pointer",
            flex: "none",
          }}
        >
          <Camera size={13} />
          {zh ? "保存视角" : "Save View"}
        </button>
      </div>

      <div style={{ overflowY: "auto", maxHeight: 280, padding: "6px 6px 8px" }}>
        {views.length === 0 ? (
          <div
            style={{
              padding: "14px 10px",
              fontSize: 12,
              lineHeight: 1.5,
              color: "var(--text-2, #9fb0c3)",
              textAlign: "center",
            }}
          >
            {zh
              ? `点击“保存视角”，收藏当前的相机角度。`
              : 'Click "Save View" to bookmark your current camera angle.'}
          </div>
        ) : (
          views.map((view) => (
            <div
              key={view.id}
              style={{
                display: "flex",
                alignItems: "stretch",
                gap: 4,
                borderRadius: 7,
                padding: 2,
              }}
            >
              <button
                type="button"
                title={zh ? "恢复此视角" : "Restore this view"}
                onClick={() => onRestore(view)}
                style={{
                  flex: 1,
                  minWidth: 0,
                  display: "flex",
                  flexDirection: "column",
                  alignItems: "flex-start",
                  gap: 2,
                  padding: "6px 8px",
                  borderRadius: 6,
                  border: "1px solid transparent",
                  background: "transparent",
                  color: "var(--text-1, #e6edf3)",
                  textAlign: "left",
                  cursor: "pointer",
                }}
                onMouseEnter={(e) => {
                  e.currentTarget.style.background = "#27384c";
                  e.currentTarget.style.borderColor = "rgba(255,255,255,0.1)";
                }}
                onMouseLeave={(e) => {
                  e.currentTarget.style.background = "transparent";
                  e.currentTarget.style.borderColor = "transparent";
                }}
              >
                <span
                  style={{
                    width: "100%",
                    fontSize: 12.5,
                    fontWeight: 600,
                    overflow: "hidden",
                    textOverflow: "ellipsis",
                    whiteSpace: "nowrap",
                  }}
                >
                  {view.name}
                </span>
                <span
                  style={{
                    fontSize: 10.5,
                    fontVariantNumeric: "tabular-nums",
                    color: "var(--text-3, #72879f)",
                  }}
                >
                  {formatPos(view.position)}
                </span>
              </button>
              <button
                type="button"
                aria-label={zh ? `删除视角 ${view.name}` : `Delete view ${view.name}`}
                title={zh ? "删除此视角" : "Delete this view"}
                onClick={() => onDelete(view.id)}
                style={{
                  ...headerBtnStyle,
                  alignSelf: "center",
                  width: 28,
                  height: 28,
                }}
                onMouseEnter={(e) => {
                  e.currentTarget.style.color = "#ff9d9d";
                  e.currentTarget.style.background = "rgba(255,90,90,0.14)";
                }}
                onMouseLeave={(e) => {
                  e.currentTarget.style.color = "var(--text-2, #9fb0c3)";
                  e.currentTarget.style.background = "transparent";
                }}
              >
                <Trash2 size={14} />
              </button>
            </div>
          ))
        )}
      </div>
    </div>
  );
}
