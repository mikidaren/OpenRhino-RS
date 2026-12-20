import type { Viewport3DProps } from "./Viewport3D";

interface ViewportGumballFeedbackProps {
  wallCut: Viewport3DProps["wallCut"];
  cutHover: boolean;
  cutStatus: { distance: number; ready: boolean } | null;
  isZh: boolean;
  surfaceExtrude: Viewport3DProps["surfaceExtrude"];
  gumballEnabled: boolean;
  isInteractive: boolean;
  subObjectSelection: Viewport3DProps["subObjectSelection"];
  gumballDraggingUi: boolean;
  hasNumericInput: boolean;
  exactScaleFeedback?:{axis:string;factor:number}|null;
  surfaceAxisHover: number | null;
  gumballCopyUi: boolean;
  viewportLayout: Viewport3DProps["viewportLayout"];
  physicalEdgeSelection: Viewport3DProps["physicalEdgeSelection"];
}

export function ViewportGumballFeedback({
  wallCut,
  cutHover,
  cutStatus,
  isZh,
  surfaceExtrude,
  gumballEnabled,
  isInteractive,
  subObjectSelection,
  gumballDraggingUi,
  hasNumericInput,
  exactScaleFeedback,
  surfaceAxisHover,
  gumballCopyUi,
  viewportLayout,
  physicalEdgeSelection,
}: ViewportGumballFeedbackProps) {
  const pushPullSubLabel = subObjectSelection
    ? `Face ${subObjectSelection.triangleIndices.length} tris · ${(subObjectSelection.area ?? 0).toFixed(2)}`
    : null;
  return (
    <>
      {wallCut && (cutHover || cutStatus) && <div className="vp-chip" style={{position:"absolute",top:56,left:12,zIndex:7,pointerEvents:"none"}}>
        {(() => {
          const format = (m: number) => m < .01 ? `${+(m * 1000).toPrecision(3)} mm` : `${+m.toPrecision(4)} m`;
          const target = format(wallCut.thickness);
          if (!cutStatus) return isZh ? `切割 · 向墙内拖过 ${target}` : `Cut · drag inward through ${target}`;
          const inward = wallCut.inwardDistance(cutStatus.distance);
          if (cutStatus.ready) return isZh ? "已拖穿 · 松开预览" : "Through wall · release to review";
          if (inward < 0) return isZh ? "正在向外拖 · 请反向" : "Dragging outward · reverse direction";
          if (inward >= wallCut.thickness || !Number.isFinite(inward)) {
            return isZh ? "当前拖拽路径不可切割" : "Cut unavailable along this drag path";
          }
          const progress = format(inward);
          return isZh ? `向内拖 · ${progress} / ${target}` : `Drag inward · ${progress} / ${target}`;
        })()}
      </div>}

      {surfaceExtrude && gumballEnabled && !isInteractive && !subObjectSelection && !gumballDraggingUi && !hasNumericInput && (
        <div className="vp-chip" role="status" style={{position:"absolute",top:56,left:12,zIndex:7,pointerEvents:"none"}}>
          {surfaceAxisHover !== null
            ? (isZh ? `沿 ${"XYZ"[surfaceAxisHover]} 轴拉伸 · 拖动或点击输入距离` : `Extrude along ${"XYZ"[surfaceAxisHover]} · drag or click to enter a distance`)
            : (isZh ? "金色圆点可拉伸；平行的轴不可拉伸" : "Gold dots extrude; axes parallel to the surface are unavailable")}
        </div>
      )}

      {exactScaleFeedback && gumballDraggingUi && <div className="vp-chip" role="status" data-testid="exact-gumball-scale-preview"
        style={{position:"absolute",top:56,left:12,zIndex:7,pointerEvents:"none"}}>
        {isZh ? "缩放预览" : "Scale preview"} · {exactScaleFeedback.axis} × {exactScaleFeedback.factor}
      </div>}

      {/* Alt/Ctrl tap/hold Copy while dragging the Gumball */}
      {gumballCopyUi && (
        <div
          aria-hidden
          style={{
            position: "absolute",
            top: viewportLayout === "4view" ? 44 : 14,
            left: "50%",
            transform: "translateX(-50%)",
            zIndex: 10,
            pointerEvents: "none",
            background: "rgba(6, 78, 59, 0.92)",
            border: "1px solid rgba(52, 211, 153, 0.85)",
            color: "#d1fae5",
            padding: "4px 12px",
            borderRadius: 999,
            fontSize: 11,
            fontWeight: 700,
            whiteSpace: "nowrap",
            boxShadow: "0 4px 14px rgba(0,0,0,0.4)",
          }}
        >
          {isZh ? "+ 复制 (Alt)" : "+ Copy (Alt)"}
        </div>
      )}

      {!!physicalEdgeSelection?.length && <div role="status" className="vp-chip" data-testid="viewport-physical-edge-selection"
        style={{position:"absolute",left:10,bottom:viewportLayout === "4view" ? 10 : 86,zIndex:6,pointerEvents:"none"}}>
        {isZh ? `已选边：${physicalEdgeSelection.length}` : `Edges selected: ${physicalEdgeSelection.length}`}
      </div>}
      {/* Active sub-object chip */}
      {subObjectSelection && pushPullSubLabel && (
        <div
          style={{
            position: "absolute",
            left: 10,
            bottom: viewportLayout === "4view" ? 10 : 86,
            zIndex: 6,
            pointerEvents: "none",
          }}
        >
          <span className="vp-chip" title="Ctrl+Shift+Click a face to change sub-object">
            Sub-object · {pushPullSubLabel}
            <span className="vp-chip__dim">
              · n ({subObjectSelection.normal[0].toFixed(2)}, {subObjectSelection.normal[1].toFixed(2)},{" "}
              {subObjectSelection.normal[2].toFixed(2)})
            </span>
          </span>
        </div>
      )}
    </>
  );
}
