import type { InteractivePreview, SnapHit } from "../types/blueprint";
import { PREPARING_PACKED_CAD_SNAP } from "../viewport/packedCadSnapLifecycle";

type ScreenPoint = { x: number; y: number };

interface ViewportPointHudProps {
  isInteractive: boolean;
  hoverScreen: ScreenPoint | null;
  packedProofStatus: "preparing" | "ready" | null;
  packedProofSupports: boolean;
  osnapEnabled: boolean;
  language: "en" | "zh-CN";
  hoverSnap: SnapHit | null;
  smartTrackHud: { label: string } | null;
  interactivePreview: InteractivePreview | null;
  dimensionScreen: ScreenPoint | null;
  sketchHint: string;
}

export function ViewportPointHud({
  isInteractive,
  hoverScreen,
  packedProofStatus,
  packedProofSupports,
  osnapEnabled,
  language,
  hoverSnap,
  smartTrackHud,
  interactivePreview,
  dimensionScreen,
  sketchHint,
}: ViewportPointHudProps) {
  /* Q-9B: SmartTrack snaps take the cyan (#22d3ee) HUD accent. */
  const osnapBadgeColor = smartTrackHud
    ? "#22d3ee"
    : hoverSnap?.kind === "End"
      ? "#f5b93d"
      : hoverSnap?.kind === "Mid"
        ? "#38bdf8"
        : hoverSnap?.kind === "Cen"
          ? "#34d399"
          : "#e2e8f0";
  const osnapBadgePos =
    hoverSnap?.screenX != null && hoverSnap?.screenY != null
      ? { x: hoverSnap.screenX, y: hoverSnap.screenY }
      : hoverScreen;
  return (
    <>
      {/* Interactive crosshair pick indicator */}
      {isInteractive && hoverScreen && (
        <div
          aria-hidden
          style={{
            position: "absolute",
            left: hoverScreen.x,
            top: hoverScreen.y,
            width: 18,
            height: 18,
            transform: "translate(-50%, -50%)",
            pointerEvents: "none",
            zIndex: 8,
          }}
        >
          <div
            style={{
              position: "absolute",
              left: 0,
              right: 0,
              top: "50%",
              height: 1,
              marginTop: -0.5,
              background: "rgba(255,255,255,0.75)",
            }}
          />
          <div
            style={{
              position: "absolute",
              top: 0,
              bottom: 0,
              left: "50%",
              width: 1,
              marginLeft: -0.5,
              background: "rgba(255,255,255,0.75)",
            }}
          />
          <div
            style={{
              position: "absolute",
              left: "50%",
              top: "50%",
              width: 3,
              height: 3,
              transform: "translate(-50%, -50%)",
              borderRadius: "50%",
              background: "#fff",
            }}
          />
        </div>
      )}

      {packedProofStatus && packedProofSupports && osnapEnabled && (
        <div className="vp-chip" role="status" data-packed-dxf-snap={packedProofStatus}
          style={{position:"absolute",left:12,top:58,zIndex:9,pointerEvents:"none"}}>
          {packedProofStatus==="preparing" ? (language==="zh-CN"?PREPARING_PACKED_CAD_SNAP.zh:PREPARING_PACKED_CAD_SNAP.en)
            : (language==="zh-CN"?"对象捕捉已就绪":"Object snaps ready")}
        </div>
      )}

      {/* Osnap marker: crisp hollow square + End/Mid/Cen/Grid tag.
          Q-9B: a winning SmartTrack snap reuses this badge with the cyan
          accent and its SmartTrack Ortho/Polar/Ext/Int label. */}
      {isInteractive && osnapBadgePos && hoverSnap?.sourceScreen &&
        Math.hypot(hoverSnap.sourceScreen.x-osnapBadgePos.x,hoverSnap.sourceScreen.y-osnapBadgePos.y) > 1 && (
        <svg aria-hidden="true" style={{position:"absolute", inset:0, width:"100%", height:"100%", pointerEvents:"none"}}>
          <line x1={hoverSnap.sourceScreen.x} y1={hoverSnap.sourceScreen.y} x2={osnapBadgePos.x} y2={osnapBadgePos.y}
            stroke="white" strokeWidth="1" strokeDasharray="4 3" />
        </svg>
      )}
      {isInteractive && osnapBadgePos && (hoverSnap || smartTrackHud) && (
        <div
          aria-hidden
          style={{
            position: "absolute",
            left: osnapBadgePos.x,
            top: osnapBadgePos.y,
            transform: "translate(-50%, -50%)",
            zIndex: 9,
            pointerEvents: "none",
          }}
        >
          <div
            style={{
              width: 10,
              height: 10,
              boxSizing: "border-box",
              border: `2px solid ${osnapBadgeColor}`,
              background: "rgba(0,0,0,0.25)",
            }}
          />
          <span
            style={{
              position: "absolute",
              left: 14,
              top: -7,
              color: osnapBadgeColor,
              border: `1px solid ${osnapBadgeColor}`,
              background: "rgba(10,14,20,0.88)",
              padding: "1px 5px",
              borderRadius: 4,
              fontSize: 10,
              fontFamily: "ui-monospace, SFMono-Regular, Menlo, monospace",
              fontWeight: 700,
              lineHeight: "14px",
              whiteSpace: "nowrap",
            }}
          >
            {hoverSnap?.sourcePoint ? `${language === "zh-CN" ? "已投影" : "Projected"} ${hoverSnap.kind}` : smartTrackHud?.label ?? hoverSnap?.kind}
          </span>
        </div>
      )}

      {/* Floating dimension readout pill */}
      {isInteractive && interactivePreview?.dimensionLabel && dimensionScreen && (
        <div
          aria-hidden
          style={{
            position: "absolute",
            left: dimensionScreen.x,
            top: dimensionScreen.y,
            transform: "translate(14px, 14px)",
            zIndex: 9,
            pointerEvents: "none",
            background: "rgba(10, 14, 20, 0.85)",
            border: "1px solid rgba(94, 234, 212, 0.45)",
            color: "#e6fff8",
            padding: "4px 9px",
            borderRadius: 999,
            fontSize: 11,
            fontFamily: "ui-monospace, SFMono-Regular, Menlo, monospace",
            fontVariantNumeric: "tabular-nums",
            whiteSpace: "nowrap",
            boxShadow: "0 4px 14px rgba(0,0,0,0.35)",
          }}
        >
          {interactivePreview.dimensionLabel}
        </div>
      )}

      {sketchHint && <div role="status" data-sketch-pull=""
        style={{ position:"absolute", zIndex:20, top:42, left:"50%", transform:"translateX(-50%)",
          background:"var(--surface, #fff)", color:"var(--text, #172030)", border:"1px solid #8896a4",
          borderRadius:6, padding:"6px 12px", fontSize:12, width:"max-content", maxWidth:"90%", pointerEvents:"none" }}>
        {sketchHint}
      </div>}
    </>
  );
}
