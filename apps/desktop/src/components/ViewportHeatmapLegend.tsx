import { useMemo, useState } from "react";
import type { HeatmapMetadata, TriMeshData } from "../types/blueprint";
import { resolveHeatmapMeta, resolveVertexColors } from "../viewport/materials";

interface ViewportHeatmapLegendProps {
  allMeshes: readonly TriMeshData[];
  hiddenMeshIds: readonly string[];
}

export function ViewportHeatmapLegend({
  allMeshes,
  hiddenMeshIds,
}: ViewportHeatmapLegendProps) {
  /* Q-25B: heatmap legend dismissed per current heatmap title. */
  const [dismissedHeatmapTitle, setDismissedHeatmapTitle] = useState<string | null>(null);
  /* Q-25B: scientific heatmap legend meta from the first visible mesh that
     carries heatmap metadata; fallback for vertex-colored meshes without
     meta (title from the mesh name, 0..1 range, depthmapX palette). */
  const heatmapMeta = useMemo((): HeatmapMetadata | null => {
    const hidden = new Set(hiddenMeshIds);
    const visible = allMeshes.filter(
      (m) => m && !hidden.has(m.id),
    );
    for (const m of visible) {
      const meta = resolveHeatmapMeta(m);
      if (meta) return meta;
    }
    const colored = visible.find((m) => resolveVertexColors(m) !== null);
    if (colored) {
      return {
        title: colored.name || "Heatmap",
        unit: "",
        minValue: 0,
        maxValue: 1,
        palette: "depthmapx",
      };
    }
    return null;
  }, [allMeshes, hiddenMeshIds]);
  const heatmapGradient =
    heatmapMeta?.palette === "turbo"
      ? "linear-gradient(90deg, #30123b 0%, #28bceb 25%, #a4fc3c 50%, #fb7e21 75%, #7a0403 100%)"
      : heatmapMeta?.palette === "viridis"
        ? "linear-gradient(90deg, #440154 0%, #3b528b 25%, #21918c 50%, #5ec962 75%, #fde725 100%)"
        : "linear-gradient(90deg, #1d4ed8 0%, #06b6d4 25%, #22c55e 50%, #eab308 75%, #dc2626 100%)";
  const showHeatmapLegend =
    heatmapMeta !== null && dismissedHeatmapTitle !== heatmapMeta.title;
  return (
    <>
      {/* Q-25B: scientific heatmap legend (bottom-right, dismissible) */}
      {showHeatmapLegend && heatmapMeta && (
        <div
          data-testid="viewport-heatmap-legend"
          style={{
            position: "absolute",
            right: 12,
            bottom: 12,
            zIndex: 36,
            width: 220,
            padding: "8px 10px 9px",
            borderRadius: 10,
            background: "rgba(8, 15, 26, 0.78)",
            border: "1px solid rgba(148, 163, 184, 0.35)",
            color: "#e2e8f0",
            pointerEvents: "auto",
            backdropFilter: "blur(6px)",
            WebkitBackdropFilter: "blur(6px)",
            boxShadow: "0 2px 12px rgba(0, 0, 0, 0.35)",
            fontSize: 11,
          }}
        >
          <div style={{ display: "flex", alignItems: "center", gap: 6, marginBottom: 6 }}>
            <span style={{ flex: 1, fontWeight: 600, whiteSpace: "nowrap", overflow: "hidden", textOverflow: "ellipsis" }}>
              {heatmapMeta.title}
            </span>
            {heatmapMeta.unit && (
              <span
                style={{
                  padding: "0 6px",
                  borderRadius: 999,
                  background: "rgba(148, 163, 184, 0.18)",
                  border: "1px solid rgba(148, 163, 184, 0.5)",
                  fontSize: 10,
                  lineHeight: "16px",
                }}
              >
                {heatmapMeta.unit}
              </span>
            )}
            <button
              type="button"
              aria-label="Dismiss heatmap legend"
              onClick={() => setDismissedHeatmapTitle(heatmapMeta.title)}
              style={{
                border: "none",
                background: "transparent",
                color: "#94a3b8",
                fontSize: 13,
                lineHeight: 1,
                padding: "1px 3px",
                cursor: "pointer",
              }}
            >
              ×
            </button>
          </div>
          <div
            style={{
              height: 10,
              borderRadius: 5,
              background: heatmapGradient,
              border: "1px solid rgba(255, 255, 255, 0.25)",
            }}
          />
          <div
            style={{
              display: "flex",
              justifyContent: "space-between",
              marginTop: 4,
              color: "#cbd5e1",
              fontVariantNumeric: "tabular-nums",
            }}
          >
            <span>{heatmapMeta.minValue.toFixed(2)}</span>
            <span>{((heatmapMeta.minValue + heatmapMeta.maxValue) / 2).toFixed(2)}</span>
            <span>{heatmapMeta.maxValue.toFixed(2)}</span>
          </div>
        </div>
      )}
    </>
  );
}
