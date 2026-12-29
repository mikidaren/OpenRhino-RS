import { useEffect } from "react";
import { Keyboard, X } from "lucide-react";
import type { AppLanguage } from "../i18n";
import ShortcutsPanel from "./ShortcutsPanel";

export default function WorkspaceShortcutsDialog({lang, commandCount, close}: {
  lang: AppLanguage; commandCount: number; close: () => void;
}) {
  const zh = lang === "zh-CN";
  useEffect(() => {
    const prev = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    return () => { prev?.focus?.({ preventScroll: true }); };
  }, []);
  return (
        <div
          role="dialog"
          aria-modal="true"
          aria-label={zh ? "Rhino 快捷键与命令别名" : "Rhino shortcuts and aliases"}
          onMouseDown={(e) => {
            if (e.target === e.currentTarget) close();
          }}
          style={{
            position: "fixed",
            inset: 0,
            background: "rgba(4,6,9,0.62)",
            display: "grid",
            placeItems: "center",
            zIndex: 90,
            padding: 18,
          }}
        >
          <div
            style={{
              width: "min(680px, 96vw)",
              maxHeight: "92dvh",
              display: "flex",
              flexDirection: "column",
              borderRadius: 12,
              border: "1px solid var(--line-strong)",
              background: "linear-gradient(180deg, var(--bg-3), var(--bg-2))",
              boxShadow: "0 26px 70px rgba(0,0,0,0.7)",
              overflow: "hidden",
            }}
          >
            <div
              style={{
                flex: "none",
                display: "flex",
                alignItems: "center",
                gap: 8,
                padding: "10px 12px",
                borderBottom: "1px solid var(--line)",
                fontWeight: 800,
                fontSize: 13,
              }}
            >
              <Keyboard size={15} style={{ color: "var(--amber)" }} />
              {zh ? "Rhino 快捷键与命令别名" : "Rhino Shortcuts & Command Aliases"}
              <span style={{ color: "var(--text-3)", fontWeight: 500, fontSize: 11 }}>
                {zh ? `${commandCount} 条命令 · Esc 关闭` : `${commandCount} commands · Esc closes`}
              </span>
              <span style={{ flex: 1 }} />
              <button
                type="button"
                aria-label={zh ? "关闭快捷键弹窗" : "Close shortcuts dialog"}
                title={zh ? "关闭 (Esc)" : "Close (Esc)"}
                onClick={() => close()}
                style={{
                  display: "grid",
                  placeItems: "center",
                  width: 26,
                  height: 26,
                  borderRadius: 6,
                  border: "1px solid transparent",
                  background: "transparent",
                  color: "var(--text-2)",
                }}
              >
                <X size={15} />
              </button>
            </div>
            <div style={{ overflowY: "auto", padding: "12px 14px 16px" }}>
              <ShortcutsPanel lang={lang} />
            </div>
          </div>
        </div>
  );
}
