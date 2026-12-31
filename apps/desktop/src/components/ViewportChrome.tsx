import { useSyncExternalStore,useEffect, useMemo, useRef } from "react";
import { useState, type Dispatch, type SetStateAction } from "react";
import { ChevronDown, MousePointer2 } from "lucide-react";
import type { CameraPreset, CurveData, DisplayMode, TriMeshData } from "../types/blueprint";
import { CAMERA_PRESETS, DISPLAY_MODES, PRESET_LABEL } from "../viewport/constants";
import type { KernelViewportBinding, KernelViewportV2Binding } from "../viewport/kernelReadDisplay";
import { viewportHudStats } from "../viewport/viewportHudStats";
import type { WorldAxis } from "../viewport/sketchAxis";
import { ViewportTools } from "./ViewportTools";
import type { Viewport3DProps } from "./Viewport3D";

const emptySubscribe=()=>()=>{};
interface ViewportChromeProps {
  assetContext?:Viewport3DProps["assetContext"];
  allMeshes: readonly TriMeshData[];
  allCurves: readonly CurveData[];
  legacyView: KernelViewportBinding["view"] | undefined;
  exactView: KernelViewportV2Binding["view"] | undefined;
  hasNativePreview?:boolean; hasNativeReference?:boolean; blueprintVisuals?:readonly import("../types/blueprintPreviewVisual").BlueprintPreviewVisual[];
  referenceImages: Viewport3DProps["referenceImages"];
  selectedOrganization?: string;
  selectedMeshIds: readonly string[];
  selectedCurveIds: readonly string[];
  aids: Viewport3DProps["aids"];
  interactiveSession: Viewport3DProps["interactiveSession"];
  subObjectSelection: Viewport3DProps["subObjectSelection"];
  displayMode: DisplayMode;
  viewportLayout: Viewport3DProps["viewportLayout"];
  activePane: CameraPreset;
  cameraPreset: CameraPreset;
  onCameraPresetChange: Viewport3DProps["onCameraPresetChange"];
  setActivePanePreset: (preset: CameraPreset) => void;
  onViewportLayoutChange: Viewport3DProps["onViewportLayoutChange"];
  isZh: boolean;
  isInteractive: boolean;
  onDisplayModeChange: Viewport3DProps["onDisplayModeChange"];
  fitAllPanes: (usePresetDir: boolean) => void;
  fitSelectedPanes: () => void;
  interactionProfile: Viewport3DProps["interactionProfile"];
  handlePresetPillDoubleClick: (preset: CameraPreset) => void;
  showText: boolean;
  setShowText: Dispatch<SetStateAction<boolean>>;
  result: Viewport3DProps["result"];
  softwareRenderer: boolean;
  gumballDraggingUi: boolean;
  referenceCue: { kind: "parallel" | "perpendicular"; locked: boolean } | null;
  axisEndOn: boolean;
  axisCue: WorldAxis | null;
  axisLock: Viewport3DProps["axisLock"];
  inferredAxis: WorldAxis | null;
}

export function ViewportChrome({assetContext,
  allMeshes,
  allCurves,
  legacyView,
  exactView,
  hasNativePreview,hasNativeReference,blueprintVisuals,
  referenceImages,
  selectedOrganization, selectedMeshIds,
  selectedCurveIds,
  aids,
  interactiveSession,
  subObjectSelection,
  displayMode,
  viewportLayout,
  activePane,
  cameraPreset,
  onCameraPresetChange,
  setActivePanePreset,
  onViewportLayoutChange,
  isZh,
  isInteractive,
  onDisplayModeChange,
  fitAllPanes,
  fitSelectedPanes,
  interactionProfile,
  handlePresetPillDoubleClick,
  showText,
  setShowText,
  result,
  softwareRenderer,
  gumballDraggingUi,
  referenceCue,
  axisEndOn,
  axisCue,
  axisLock,
  inferredAxis,
}: ViewportChromeProps) {
  /* Rhino 9 viewport title dropdown: anchored at the top-left title pill
     ("title") or above the bottom-left active-mode badge ("badge"). */
  const [titleMenuAnchor, setTitleMenuAnchor] = useState<"title" | "badge" | null>(null);
  const titleMenuRef = useRef<HTMLDivElement | null>(null);
  const badgeMenuRef = useRef<HTMLDivElement | null>(null);
  useEffect(() => {
    if (!titleMenuAnchor) return;
    const onPointerDown = (event: PointerEvent) => {
      const target = event.target as Node | null;
      if (!target) return;
      if (titleMenuRef.current?.contains(target) || badgeMenuRef.current?.contains(target)) return;
      setTitleMenuAnchor(null);
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") setTitleMenuAnchor(null);
    };
    document.addEventListener("pointerdown", onPointerDown);
    document.addEventListener("keydown", onKeyDown);
    return () => {
      document.removeEventListener("pointerdown", onPointerDown);
      document.removeEventListener("keydown", onKeyDown);
    };
  }, [titleMenuAnchor]);
  const count=()=>assetContext?.w.instances.filter(i=>!assetContext.hidden.has(i.layer)).length??0;
  const assets=useSyncExternalStore(assetContext?.w.subscribe??emptySubscribe,count,count);
  const { objectCount, triangleCount, vertexCount, showEmpty } = useMemo(
    () => viewportHudStats(allMeshes, allCurves, legacyView, exactView, referenceImages,hasNativePreview,blueprintVisuals),
    [allMeshes, allCurves, legacyView, exactView, referenceImages,hasNativePreview,blueprintVisuals],
  );
  const firstSelected = useMemo(() => {
    if (!selectedMeshIds.length) return null;
    const ids = new Set(selectedMeshIds);
    return allMeshes.find((m) => ids.has(m.id)) ?? null;
  }, [allMeshes, selectedMeshIds]);
  const firstSelectedCurve = useMemo(() => {
    if (!selectedCurveIds.length) return null;
    const ids = new Set(selectedCurveIds);
    return allCurves.find((c, idx) => ids.has(c.id || "curve_" + idx)) ?? null;
  }, [allCurves, selectedCurveIds]);
  const gumballActive =
    aids.gumball &&
    !interactiveSession &&
    (selectedMeshIds.length > 0 || selectedCurveIds.length > 0 || !!subObjectSelection);
  const activeDisplayMode =
    DISPLAY_MODES.find((m) => m.id === displayMode) ?? { id: "shaded" as DisplayMode, label: "Shaded" };
  const DISPLAY_MODE_ZH: Partial<Record<DisplayMode, string>> = {
    wireframe: "线框",
    shaded: "着色",
    ghosted: "幽灵",
    xray: "X光",
    rendered: "渲染",
    arctic: "北极",
    technical: "技术",
    pen: "钢笔",
    zebra: "斑马线",
    "curvature-gaussian": "高斯曲率",
    "curvature-mean": "平均曲率",
    "curvature-minimum": "最小曲率",
    "curvature-maximum": "最大曲率",
    emap: "环境贴图",
    draftangle: "拔模角",
    artistic: "艺术模式",
    monochrome: "单色模式",
    concept: "概念模式",
  };
  const VIEW_ZH: Partial<Record<CameraPreset, string>> = {
    perspective: "透视",
    top: "顶视",
    front: "前视",
    right: "右视",
    bottom: "底视",
    back: "后视",
    left: "左视",
    isometric: "等轴测",
  };
  const activeTitlePreset = viewportLayout === "4view" ? activePane : cameraPreset;
  const applyTitleMenuPreset = (preset: CameraPreset) => {
    onCameraPresetChange?.(preset);
    setActivePanePreset(preset);
    if (viewportLayout === "4view") onViewportLayoutChange?.("single");
    if (interactionProfile === "sketchup") {
      const anchor = titleMenuAnchor === "badge" ? badgeMenuRef : titleMenuRef;
      anchor.current?.closest(".viewport3d")?.querySelector<HTMLCanvasElement>("canvas[data-model-viewport=true]")?.focus({preventScroll:true});
    }
    setTitleMenuAnchor(null);
  };
  const renderTitleMenu = () => (
    <div
      className={`vp-title-menu${titleMenuAnchor === "badge" ? " vp-title-menu--above" : ""}`}
      role="menu"
      aria-label={isZh ? "视图与显示模式" : "Viewport menu"}
    >
      <div className="vp-title-menu__heading">
        {isZh ? "显示模式 · Display Modes" : "Display Modes"}
      </div>
      {DISPLAY_MODES.map((m) => {
        const isActiveMode = displayMode === m.id;
        const zhLabel = DISPLAY_MODE_ZH[m.id];
        return (
          <button
            key={m.id}
            type="button"
            role="menuitemradio"
            aria-checked={isActiveMode}
            className={`vp-title-menu__item${isActiveMode ? " is-active" : ""}`}
            onClick={() => {
              onDisplayModeChange?.(m.id);
              setTitleMenuAnchor(null);
            }}
            title={zhLabel ? `${m.label} · ${zhLabel}` : m.label}
          >
            <span className="vp-title-menu__check">{isActiveMode ? "✓" : ""}</span>
            <span>{isZh && zhLabel ? zhLabel : m.label}</span>
            {isZh && zhLabel ? <span className="vp-title-menu__dim">{m.label}</span> : null}
          </button>
        );
      })}
      <div className="vp-title-menu__divider" role="separator" />
      <div className="vp-title-menu__heading">{isZh ? "设置视图 · Set View" : "Set View"}</div>
      {CAMERA_PRESETS.map((p) => {
        const isActiveView = activeTitlePreset === p.id;
        const zhLabel = VIEW_ZH[p.id];
        return (
          <button
            key={p.id}
            type="button"
            role="menuitemradio"
            aria-checked={isActiveView}
            className={`vp-title-menu__item${isActiveView ? " is-active" : ""}`}
            onClick={() => applyTitleMenuPreset(p.id)}
            title={zhLabel ? `${p.label} · ${zhLabel}` : p.label}
          >
            <span className="vp-title-menu__check">{isActiveView ? "✓" : ""}</span>
            <span>{isZh && zhLabel ? zhLabel : p.label}</span>
            {isZh && zhLabel ? <span className="vp-title-menu__dim">{p.label}</span> : null}
          </button>
        );
      })}
      <button
        type="button"
        role="menuitemcheckbox"
        aria-checked={viewportLayout === "4view"}
        className={`vp-title-menu__item${viewportLayout === "4view" ? " is-active" : ""}`}
        onClick={() => {
          onViewportLayoutChange?.(viewportLayout === "4view" ? "single" : "4view");
          setTitleMenuAnchor(null);
        }}
        title={isZh ? "4View 四视图布局" : "Toggle Rhino 4View layout"}
      >
        <span className="vp-title-menu__check">{viewportLayout === "4view" ? "✓" : ""}</span>
        <span>4View</span>
        {isZh ? <span className="vp-title-menu__dim">四视图</span> : null}
      </button>
      <div className="vp-title-menu__divider" role="separator" />
      <button
        type="button"
        role="menuitem"
        className="vp-title-menu__item"
        onClick={() => {
          fitAllPanes(false);
          setTitleMenuAnchor(null);
        }}
        title={isZh ? "缩放以显示全部对象 (ZE)" : "Zoom Extents (ZE) — fit all objects"}
      >
        <span className="vp-title-menu__check" />
        <span>{isZh ? "缩放至全部" : "Zoom Extents"}</span>
        <span className="vp-title-menu__shortcut">ZE</span>
      </button>
      <button
        type="button"
        role="menuitem"
        className="vp-title-menu__item"
        onClick={() => {
          fitSelectedPanes();
          setTitleMenuAnchor(null);
        }}
        title={isZh ? "缩放以显示选中对象 (ZS)" : "Zoom Selected (ZS) — fit selected objects"}
      >
        <span className="vp-title-menu__check" />
        <span>{isZh ? "缩放至选中" : "Zoom Selected"}</span>
        <span className="vp-title-menu__shortcut">ZS</span>
      </button>
    </div>
  );
  const navigationHint = interactionProfile === "sketchup"
    ? isInteractive
      ? (isZh ? "单击取点 · 中键拖动旋转 · Shift+中键平移 · Enter 确认 · Esc 取消"
        : "Click to pick · MMB orbit · Shift+MMB pan · Enter confirm · Esc cancel")
      : (isZh ? "中键拖动旋转 · Shift+中键平移 · 滚轮缩放 · 右键菜单 · P 后单击面推拉"
        : "MMB orbit · Shift+MMB pan · Wheel zoom · RMB menu · P then click a face to push/pull")
    : isInteractive
    ? (isZh ? "单击取点 · 右键完成或取消 · 拖动右键旋转 · 输入数值或 x,y · Esc 取消"
      : "Click viewport to pick · RMB click finish/cancel · RMB drag orbit · type value or x,y · Esc cancel")
    : (isZh ? "右键拖动旋转或平移 · Shift+右键切换平移或旋转 · Ctrl+右键或滚轮缩放 · 右键单击重复 · 中键打开菜单 · Ctrl+Shift+单击选面 · 空白处拖动框选或交叉选择 · 拖动 Gumball 时按 Ctrl 复制"
      : "RMB orbit / pan · Shift+RMB pan / orbit · Ctrl+RMB & wheel zoom · RMB click repeat · MMB popup · Ctrl+Shift+Click face: sub-object · drag empty: blue window / green crossing · Ctrl tap/hold while dragging Gumball: copy");
  return (
    <>
      {/* Top-left Rhino 9 title pill: `Perspective ▾` dropdown (single view;
          in 4View the per-pane tabs replace it). Double-click toggles 4View. */}
      {viewportLayout === "single" && (
        <div className="vp-hud vp-hud--top-left">
          <div className="vp-title-wrap" ref={titleMenuRef}>
            <button
              type="button"
              className="vp-title-pill"
              aria-haspopup="menu"
              aria-expanded={titleMenuAnchor === "title"}
              onClick={() => setTitleMenuAnchor((prev) => (prev === "title" ? null : "title"))}
              onDoubleClick={() => {
                handlePresetPillDoubleClick(cameraPreset);
                setTitleMenuAnchor(null);
              }}
              title={
                isZh
                  ? "视图与显示模式 — 双击切换 4View"
                  : "View & display modes — double-click toggles 4View"
              }
            >
              {PRESET_LABEL[cameraPreset]}
              <ChevronDown size={12} />
            </button>
            {titleMenuAnchor === "title" && renderTitleMenu()}
          </div>
        </div>
      )}

      {/* Top-right: layout toggle, ZE / ZS, selection chip */}
      <div
        className="vp-hud vp-hud--top-right"
        style={viewportLayout === "4view" ? { top: 38 } : undefined}
      >
        <ViewportTools
          zh={isZh}
          four={viewportLayout === "4view"}
          gumball={aids.gumball && !isInteractive}
          toggleLayout={() => onViewportLayoutChange?.(viewportLayout === "4view" ? "single" : "4view")}
          fitAll={() => fitAllPanes(false)}
          fitSelected={fitSelectedPanes}
        />
        <button
          type="button"
          className={`vp-pill vp-pill--action${showText ? " is-active" : ""}`}
          aria-label={isZh ? "显示文字" : "Show text"}
          aria-pressed={showText}
          title={isZh
            ? "切换视口文字显示；尺寸和引线保留，不修改工程"
            : "Toggle text in this viewport; dimensions, leaders and project data are unchanged"}
          onClick={() => setShowText(value => !value)}
        >
          {isZh ? (showText ? "文字" : "文字已隐藏") : (showText ? "Text" : "Text hidden")}
        </button>
        {selectedOrganization && <span className="vp-chip" data-testid="viewport-selection-organization"><MousePointer2 size={11} />{selectedOrganization}</span>}
        {!selectedOrganization && firstSelected && (
          <span className="vp-chip">
            <MousePointer2 size={11} /> {firstSelected.name || firstSelected.id}
            <span className="vp-chip__dim">
              · {firstSelected.layer}
              {selectedMeshIds.length > 1 ? ` · +${selectedMeshIds.length - 1}` : ""}
            </span>
          </span>
        )}
        {!selectedOrganization && !firstSelected && firstSelectedCurve && (
          <span className="vp-chip">
            <MousePointer2 size={11} /> {firstSelectedCurve.name || firstSelectedCurve.id || "curve"}
            <span className="vp-chip__dim">
              · curve
              {selectedCurveIds.length > 1 ? ` · +${selectedCurveIds.length - 1}` : ""}
            </span>
          </span>
        )}
      </div>

      {/* Bottom-left stats + display mode HUD */}
      <div className="vp-hud vp-hud--bottom-left">
        <div className="vp-stats">
          <span>
            <strong>{objectCount+assets}</strong> objects
          </span>
          <span>
            <strong>{triangleCount.toLocaleString()}</strong> triangles
          </span>
          <span>
            <strong>{vertexCount.toLocaleString()}</strong> verts
          </span>
          <span>
            eval <strong>{result ? `${result.total_duration_ms.toFixed(1)} ms` : "—"}</strong>
          </span>
          {softwareRenderer && (
            <span className="vp-stats__sync" title={isZh
              ? "浏览器正在用软件渲染。请在浏览器系统设置打开图形加速并重启；可在 chrome://gpu 或 edge://gpu 检查 WebGL。"
              : "The browser is rendering in software. Enable graphics acceleration in browser settings, restart, and check WebGL in chrome://gpu or edge://gpu."}>
              {isZh ? "软件渲染" : "Software rendering"}
            </span>
          )}
          {gumballActive && (
            <span style={gumballDraggingUi ? { color: "#ffd84d" } : undefined}>
              Gumball
              {gumballDraggingUi ? " · dragging" : ""}
            </span>
          )}
        </div>
        {/* Tiny active-mode badge — the full Display Modes list lives in the
            Rhino 9 `Perspective ▾` dropdown (also opened from here). */}
        <div className="vp-title-wrap" ref={badgeMenuRef}>
          <button
            type="button"
            className="vp-pill vp-pill--action vp-display-badge"
            aria-haspopup="menu"
            aria-expanded={titleMenuAnchor === "badge"}
            onClick={() => setTitleMenuAnchor((prev) => (prev === "badge" ? null : "badge"))}
            title={
              isZh
                ? `${DISPLAY_MODE_ZH[displayMode] ?? activeDisplayMode.label} 显示模式 — 打开视图菜单`
                : `${activeDisplayMode.label} display — open viewport menu`
            }
          >
            {isZh ? (DISPLAY_MODE_ZH[displayMode] ?? activeDisplayMode.label) : activeDisplayMode.label}
            <ChevronDown size={11} />
          </button>
          {titleMenuAnchor === "badge" && renderTitleMenu()}
        </div>
      </div>

      <div className="vp-hud vp-hud--bottom-right">
        {referenceCue ? (
          <span className="vp-axes-legend" role="status" data-reference-inference={referenceCue.kind}
                data-reference-locked={referenceCue.locked}>
            <span style={{color:"#d946ef"}}>{referenceCue.kind === "parallel"
              ? (isZh ? "平行于参考边" : "Parallel to Edge")
              : (isZh ? "垂直于参考边" : "Perpendicular to Edge")}</span>
            {axisEndOn ? (isZh ? "请移动鼠标" : "Move to preview")
              : referenceCue.locked ? (isZh ? "已锁定" : "Locked") : (isZh ? "按 ↓ 锁定" : "↓ to lock")}
          </span>
        ) : axisCue !== null ? (
          <span className="vp-axes-legend" role="status" data-locked-axis={"XYZ"[axisCue]}>
            <span className={["axis-x", "axis-y", "axis-z"][axisCue]}>{["→ X", "← Y", "↑ Z"][axisCue]}</span>
            {axisEndOn ? (isZh ? "请旋转视图" : "Orbit to pick")
              : axisLock.current?.source === "shift" ? (isZh ? "松开 Shift 解锁" : "Release Shift to unlock")
              : (isZh ? "再按解锁" : "Press again to unlock")}
          </span>
        ) : inferredAxis !== null ? (
          <span className="vp-axes-legend" role="status" data-inferred-axis={"XYZ"[inferredAxis]}>
            <span className={["axis-x","axis-y","axis-z"][inferredAxis]}>
              {(isZh ? ["沿红轴","沿绿轴","沿蓝轴"] : ["On Red Axis","On Green Axis","On Blue Axis"])[inferredAxis]}
            </span>
            {isZh ? "按住 Shift 锁定" : "Hold Shift to lock"}
          </span>
        ) : <span className="vp-hint" title={navigationHint}>{navigationHint}</span>}
        <span className="vp-axes-legend">
          <span className="axis-x">X</span>
          <span className="axis-y">Y</span>
          <span className="axis-z">Z-up</span>
        </span>
      </div>

      {showEmpty && !assets && !hasNativeReference && (
        <div className="vp-empty">
          <strong>{isZh ? "开始建模" : "Start modeling"}</strong>
          <span>{isZh
            ? "拖入 DXF 或底图，或输入 Polyline 画线"
            : "Drop a DXF or image, or type Polyline to draw"}</span>
        </div>
      )}
    </>
  );
}
