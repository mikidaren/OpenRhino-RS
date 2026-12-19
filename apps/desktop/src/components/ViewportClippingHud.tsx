import type { Box3 } from "three";
import type { Viewport3DProps } from "./Viewport3D";

interface ViewportClippingHudProps {
  clippingPlane: Viewport3DProps["clippingPlane"];
  computeModelBox: () => Box3 | null;
  isZh: boolean;
  onChangeClippingPlane: Viewport3DProps["onChangeClippingPlane"];
}

export function ViewportClippingHud({
  clippingPlane,
  computeModelBox,
  isZh,
  onChangeClippingPlane,
}: ViewportClippingHudProps) {
  /* Clipping Plane HUD: slider bounded to the live model bbox on the cut
     axis (fallback -20..80), always expanded to include the cut position. */
  const clipCfg = clippingPlane?.enabled ? clippingPlane : null;
  const clipRange = ((): { min: number; max: number } => {
    if (!clipCfg) return { min: -20, max: 80 };
    const box = computeModelBox();
    let min = -20;
    let max = 80;
    if (box) {
      const idx = clipCfg.axis === "x" ? 0 : clipCfg.axis === "y" ? 1 : 2;
      const lo = box.min.getComponent(idx);
      const hi = box.max.getComponent(idx);
      if (Number.isFinite(lo) && Number.isFinite(hi) && hi - lo > 1e-6) {
        min = lo;
        max = hi;
      }
    }
    if (Number.isFinite(clipCfg.position)) {
      min = Math.min(min, clipCfg.position);
      max = Math.max(max, clipCfg.position);
    }
    return { min, max };
  })();

  return (
    <>
      {/* Floating Clipping Plane section-cut pill (Rhino 9 dark HUD) */}
      {clipCfg && (
        <div
          role="group"
          aria-label={isZh ? "剖切平面控制" : "Clipping Plane controls"}
          onPointerDown={(e) => e.stopPropagation()}
          style={{
            position: "absolute",
            right: 12,
            bottom: 64,
            zIndex: 15,
            display: "flex",
            alignItems: "center",
            flexWrap: "nowrap",
            whiteSpace: "nowrap",
            width: "auto",
            gap: 6,
            background: "rgba(10, 14, 20, 0.88)",
            border: "1px solid rgba(34, 211, 238, 0.55)",
            borderRadius: 999,
            padding: "4px 8px",
            color: "#cffafe",
            fontSize: 11,
            fontWeight: 600,
            boxShadow: "0 4px 16px rgba(0,0,0,0.45)",
          }}
        >
          <span style={{ whiteSpace: "nowrap", letterSpacing: 0.2 }}>
            {isZh ? "剖切平面" : "Clipping Plane"}
          </span>
          {(["z", "x", "y"] as const).map((axis) => {
            const isActive = clipCfg.axis === axis;
            return (
              <button
                key={axis}
                type="button"
                aria-pressed={isActive}
                title={`${isZh ? "剖切轴" : "Cut axis"} ${axis.toUpperCase()}`}
                onClick={() => onChangeClippingPlane?.({ ...clipCfg, axis })}
                style={{
                  padding: "2px 8px",
                  borderRadius: 999,
                  border: `1px solid ${isActive ? "rgba(34,211,238,0.9)" : "rgba(255,255,255,0.22)"}`,
                  background: isActive ? "rgba(34,211,238,0.28)" : "rgba(255,255,255,0.06)",
                  color: isActive ? "#a5f3fc" : "#e2e8f0",
                  fontSize: 11,
                  fontWeight: 700,
                  cursor: "pointer",
                }}
              >
                {axis.toUpperCase()}
              </button>
            );
          })}
          <input
            type="range"
            aria-label={isZh ? "剖切位置" : "Clipping plane position"}
            title={`${clipCfg.axis.toUpperCase()} = ${Number.isFinite(clipCfg.position) ? clipCfg.position.toFixed(2) : "0.00"}`}
            min={clipRange.min}
            max={clipRange.max}
            step={(clipRange.max - clipRange.min) / 200 || 0.1}
            value={Number.isFinite(clipCfg.position) ? clipCfg.position : clipRange.min}
            onChange={(e) =>
              onChangeClippingPlane?.({ ...clipCfg, position: Number(e.target.value) })
            }
            style={{ width: 88, accentColor: "#22d3ee", cursor: "pointer" }}
          />
          <span
            style={{
              fontVariantNumeric: "tabular-nums",
              color: "#a5f3fc",
              minWidth: 42,
              textAlign: "right",
            }}
          >
            {Number.isFinite(clipCfg.position) ? clipCfg.position.toFixed(2) : "0.00"}
          </span>
          <button
            type="button"
            aria-pressed={!!clipCfg.flip}
            title={isZh ? "翻转剖切方向" : "Flip cut direction"}
            onClick={() => onChangeClippingPlane?.({ ...clipCfg, flip: !clipCfg.flip })}
            style={{
              padding: "2px 9px",
              borderRadius: 999,
              border: `1px solid ${clipCfg.flip ? "rgba(34,211,238,0.9)" : "rgba(255,255,255,0.22)"}`,
              background: clipCfg.flip ? "rgba(34,211,238,0.28)" : "rgba(255,255,255,0.06)",
              color: clipCfg.flip ? "#a5f3fc" : "#e2e8f0",
              fontSize: 11,
              fontWeight: 700,
              cursor: "pointer",
            }}
          >
            Flip
          </button>
          <button
            type="button"
            aria-label={isZh ? "关闭剖切平面" : "Close Clipping Plane"}
            title={isZh ? "关闭剖切平面" : "Close Clipping Plane"}
            onClick={() => onChangeClippingPlane?.({ ...clipCfg, enabled: false })}
            style={{
              width: 22,
              height: 22,
              padding: 0,
              borderRadius: 999,
              border: "1px solid rgba(255,255,255,0.22)",
              background: "rgba(255,255,255,0.06)",
              color: "#e2e8f0",
              fontSize: 12,
              lineHeight: "20px",
              fontWeight: 700,
              cursor: "pointer",
            }}
          >
            ×
          </button>
        </div>
      )}
    </>
  );
}
