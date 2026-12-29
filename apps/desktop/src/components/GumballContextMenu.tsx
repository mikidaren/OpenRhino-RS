import { useEffect, useRef } from "react";
import { resetGumballPivot, setGumballSettings, useGumballSettings } from "../viewport/gumballSettings";

export interface GumballContextMenuProps {
  position: { x: number; y: number };
  isZh: boolean;
  onClose: () => void;
  onResetPivot?: () => void;
}

export function GumballContextMenu({ position, isZh, onClose, onResetPivot }: GumballContextMenuProps) {
  const gumball = useGumballSettings();
  const root = useRef<HTMLDivElement>(null);
  const closeAndFocus = () => {
    onClose();
    document.querySelector<HTMLCanvasElement>("[data-testid='viewport-canvas'], canvas")?.focus({ preventScroll: true });
  };

  useEffect(() => {
    root.current?.querySelector<HTMLButtonElement>("button")?.focus({ preventScroll: true });
  }, []);

  useEffect(() => {
    const outside = (event: PointerEvent) => {
      if (event.target instanceof Node && !root.current?.contains(event.target)) onClose();
    };
    const escape = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.isComposing) return;
      event.preventDefault();
      event.stopPropagation();
      closeAndFocus();
    };
    document.addEventListener("pointerdown", outside, true);
    document.addEventListener("keydown", escape, true);
    window.addEventListener("blur", onClose);
    return () => {
      document.removeEventListener("pointerdown", outside, true);
      document.removeEventListener("keydown", escape, true);
      window.removeEventListener("blur", onClose);
    };
  }, [onClose]);

  const vw = typeof window !== "undefined" ? window.innerWidth : 1280;
  const vh = typeof window !== "undefined" ? window.innerHeight : 720;
  const itemStyle = {
    display: "flex",
    alignItems: "center",
    gap: 8,
    width: "100%",
    padding: "8px 12px",
    textAlign: "left" as const,
    fontSize: 13,
    color: "var(--text-0)",
    border: "none",
    borderRadius: 5,
    background: "transparent",
    cursor: "pointer",
  };
  const checkStyle = { display: "inline-block", width: 14, textAlign: "center" as const, flexShrink: 0 };

  return (
    <div
      role="menu"
      tabIndex={-1}
      ref={root}
      data-testid="gumball-context-menu"
      aria-label={isZh ? "操作轴设置" : "Gumball settings"}
      onContextMenu={(e) => e.preventDefault()}
      onKeyDown={(e) => {
        e.stopPropagation();
        if (e.key === "Tab") { onClose(); return; }
        if (!["ArrowDown", "ArrowUp", "Home", "End"].includes(e.key)) return;
        e.preventDefault();
        const buttons = Array.from(e.currentTarget.querySelectorAll("button"));
        const i = buttons.findIndex((b) => b === document.activeElement);
        const n = buttons.length;
        buttons[e.key === "Home" ? 0 : e.key === "End" ? n - 1 : (i + (e.key === "ArrowDown" ? 1 : -1) + n) % n]?.focus();
      }}
      style={{
        position: "fixed",
        zIndex: 84,
        left: Math.max(8, Math.min(position.x, vw - 244)),
        top: Math.max(8, Math.min(position.y, vh - 196)),
        width: 236,
        padding: 5,
        border: "1px solid var(--line-strong)",
        borderRadius: 9,
        background: "var(--bg-2)",
        boxShadow: "0 8px 24px #0006",
      }}
    >
      <div style={{ padding: "4px 12px 6px", fontSize: 11, fontWeight: 600, color: "var(--text-2)", letterSpacing: "0.02em" }}>
        {isZh ? "操作轴对齐" : "Gumball Alignment"}
      </div>
      <button
        type="button"
        role="menuitemradio"
        aria-checked={gumball.space === "object"}
        data-testid="gumball-menu-object"
        style={itemStyle}
        onMouseEnter={(e) => { e.currentTarget.style.background = "var(--accent-soft)"; }}
        onMouseLeave={(e) => { e.currentTarget.style.background = "transparent"; }}
        onClick={() => { setGumballSettings({ space: "object" }); closeAndFocus(); }}
      >
        <span style={checkStyle}>{gumball.space === "object" ? "✓" : ""}</span>
        <span>{isZh ? "对齐对象（以物体为中心）" : "Align to Object"}</span>
      </button>
      <button
        type="button"
        role="menuitemradio"
        aria-checked={gumball.space === "world"}
        data-testid="gumball-menu-world"
        style={itemStyle}
        onMouseEnter={(e) => { e.currentTarget.style.background = "var(--accent-soft)"; }}
        onMouseLeave={(e) => { e.currentTarget.style.background = "transparent"; }}
        onClick={() => { setGumballSettings({ space: "world" }); closeAndFocus(); }}
      >
        <span style={checkStyle}>{gumball.space === "world" ? "✓" : ""}</span>
        <span>{isZh ? "对齐世界坐标" : "Align to World"}</span>
      </button>
      <button
        type="button"
        role="menuitemradio"
        aria-checked={gumball.space === "cplane"}
        data-testid="gumball-menu-cplane"
        style={itemStyle}
        onMouseEnter={(e) => { e.currentTarget.style.background = "var(--accent-soft)"; }}
        onMouseLeave={(e) => { e.currentTarget.style.background = "transparent"; }}
        onClick={() => { setGumballSettings({ space: "cplane" }); closeAndFocus(); }}
      >
        <span style={checkStyle}>{gumball.space === "cplane" ? "✓" : ""}</span>
        <span>{isZh ? "对齐工作平面" : "Align to CPlane"}</span>
      </button>
      <div style={{ height: 1, margin: "4px 8px", background: "var(--line)" }} />
      <button
        type="button"
        role="menuitemcheckbox"
        aria-checked={gumball.angleSnap}
        data-testid="gumball-menu-angle-snap"
        style={itemStyle}
        onMouseEnter={(e) => { e.currentTarget.style.background = "var(--accent-soft)"; }}
        onMouseLeave={(e) => { e.currentTarget.style.background = "transparent"; }}
        onClick={() => { setGumballSettings({ angleSnap: !gumball.angleSnap }); closeAndFocus(); }}
      >
        <span style={checkStyle}>{gumball.angleSnap ? "✓" : ""}</span>
        <span>{isZh ? "45° 角度捕捉" : "Angle Snap (45°)"}</span>
      </button>
      <button
        type="button"
        role="menuitem"
        data-testid="gumball-menu-reset"
        style={itemStyle}
        onMouseEnter={(e) => { e.currentTarget.style.background = "var(--accent-soft)"; }}
        onMouseLeave={(e) => { e.currentTarget.style.background = "transparent"; }}
        onClick={() => { if (onResetPivot) onResetPivot(); else resetGumballPivot(); closeAndFocus(); }}
      >
        <span style={checkStyle} />
        <span>{isZh ? "复位操作轴" : "Reset Gumball"}</span>
      </button>
    </div>
  );
}
export default GumballContextMenu;
