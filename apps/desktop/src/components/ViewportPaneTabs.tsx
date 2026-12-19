import type { CameraPreset, ViewportLayout } from "../types/blueprint";
import { FOUR_POS, FOUR_PRESETS, PRESET_LABEL } from "../viewport/constants";

interface ViewportPaneTabsProps {
  viewportLayout: ViewportLayout;
  activePane: CameraPreset;
  onActivatePane: (preset: CameraPreset) => void;
  onMaximizePane: (preset: CameraPreset) => void;
  onHoverPane: (preset: CameraPreset) => void;
}

export function ViewportPaneTabs({
  viewportLayout,
  activePane,
  onActivatePane,
  onMaximizePane,
  onHoverPane,
}: ViewportPaneTabsProps) {
  return (
    <>
      {/* 4View viewport title tabs */}
      {viewportLayout === "4view" &&
        FOUR_PRESETS.map((preset) => {
          const pos = FOUR_POS[preset];
          const isActive = activePane === preset;
          return (
            <div
              key={preset}
              role="tab"
              aria-selected={isActive}
              title={`${PRESET_LABEL[preset]} view — double-click to maximize`}
              onClick={() => onActivatePane(preset)}
              onDoubleClick={() => onMaximizePane(preset)}
              onPointerEnter={() => onHoverPane(preset)}
              style={{
                position: "absolute",
                left: pos.col === 0 ? 0 : "50%",
                top: pos.row === 0 ? 0 : "50%",
                zIndex: 6,
                padding: "4px 12px 5px",
                background: isActive ? "rgba(47, 111, 179, 0.95)" : "rgba(13, 17, 23, 0.85)",
                color: "#fff",
                border: "1px solid rgba(255, 255, 255, 0.22)",
                borderTop: pos.row === 0 ? "none" : undefined,
                borderLeft: pos.col === 0 ? "none" : undefined,
                borderRadius:
                  pos.col === 0 && pos.row === 0
                    ? "0 0 8px 0"
                    : pos.col === 1 && pos.row === 0
                      ? "0 0 0 8px"
                      : pos.col === 0
                        ? "0 8px 0 0"
                        : "8px 0 0 0",
                fontSize: 11,
                fontWeight: 700,
                letterSpacing: 0.2,
                cursor: "pointer",
                userSelect: "none",
                pointerEvents: "auto",
                boxShadow: isActive ? "0 2px 10px rgba(47, 111, 179, 0.55)" : undefined,
              }}
            >
              {PRESET_LABEL[preset]} ▾
            </div>
          );
        })}
    </>
  );
}
