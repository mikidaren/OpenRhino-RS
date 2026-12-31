import { Studio } from "../sheets/Studio";
import { useEffect, useMemo, useState } from "react";
import { clearLayoutPrint, printLayoutSvg } from "../viewport/layoutPrint";
import type { CurveData, TriMeshData } from "../types/blueprint";
import {
  PAPER_SIZES_MM,
  buildSheetDxf,
  buildSheetSvg,
  buildSheetDetailSvg,
} from "../viewport/drafting";
import type { DetailViewConfig, DraftingAnnotation, LayoutSheet, PaperSize } from "../viewport/drafting";

export interface LayoutSheetViewProps {
  open: boolean;
  north?: number;
  source?: import('../sheets/Content').Inputs;
  zh?: boolean;
  sheet: LayoutSheet;
  meshes: TriMeshData[];
  curves: CurveData[];
  annotations?:readonly DraftingAnnotation[];
  onSheetChange: (sheet: LayoutSheet) => void;
  onClose: () => void;
}

const DETAIL_VIEWS = ["top", "front", "right", "perspective"] as const;
const DETAIL_SCALES = [50, 100, 200];
const PAPER_SIZES: PaperSize[] = ["A4", "A3", "A1"];

function downloadFile(filename: string, content: string, mime: string): void {
  const blob = new Blob([content], { type: mime });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  a.remove();
  URL.revokeObjectURL(url);
}

const inputStyle: React.CSSProperties = {
  background: "#141a22",
  border: "1px solid #2b3644",
  borderRadius: 4,
  color: "#e6edf3",
  fontSize: 12,
  padding: "5px 7px",
  minWidth: 0,
};

const labelStyle: React.CSSProperties = {
  display: "flex",
  flexDirection: "column",
  gap: 3,
  fontSize: 10,
  letterSpacing: 0.06,
  textTransform: "uppercase",
  color: "#8b9bb4",
};

const buttonStyle: React.CSSProperties = {
  background: "#1b2532",
  border: "1px solid #33445c",
  borderRadius: 4,
  color: "#dbe7f5",
  cursor: "pointer",
  fontSize: 12,
  padding: "6px 12px",
};

function DetailPreview({
  sheet,
  index,
  meshes,
  curves,annotations,
}: {
  sheet: LayoutSheet;
  index: number;
  meshes: TriMeshData[];
  curves: CurveData[];
  annotations:readonly DraftingAnnotation[];
}) {
  const svg = useMemo(
    () => buildSheetDetailSvg(sheet, index, meshes, curves,annotations),
    [sheet, index, meshes, curves,annotations],
  );
  return (
    <div
      style={{ width: "100%", height: "100%", minHeight: 0 }}
      dangerouslySetInnerHTML={{ __html: svg }}
    />
  );
}

export default function LayoutSheetView({
  open,
  sheet,
  meshes,
  curves,annotations=[],
  onSheetChange,
  onClose,
  source,
  north = 0,
  zh = false,
}: LayoutSheetViewProps) {
  const [album, setAlbum] = useState<boolean | null>(null);
  const [printProblem, setPrintProblem] = useState(false);
  useEffect(() => {
    setPrintProblem(false);
    return () => clearLayoutPrint();
  }, [open]);
  if (!open) return null;
  if (album ?? ("album" in sheet || !!source?.view)) {
    return (
      <Studio source={source?{...source,annotations,dimensionStyle:sheet.dimensionStyle}:source} sheet={sheet} write={onSheetChange} zh={zh} north={north}
        close={onClose} legacy={() => setAlbum(false)} />
    );
  }

  const paper = PAPER_SIZES_MM[sheet.paperSize] ?? PAPER_SIZES_MM.A4;
  const cols = Math.max(1, Math.ceil(Math.sqrt(Math.max(1, sheet.details.length))));

  const patchSheet = (patch: Partial<LayoutSheet>): void => onSheetChange({ ...sheet, ...patch });
  const patchDetail = (id: string, patch: Partial<DetailViewConfig>): void =>
    onSheetChange({
      ...sheet,
      details: sheet.details.map((d) => (d.id === id ? { ...d, ...patch } : d)),
    });
  const removeDetail = (id: string): void =>
    onSheetChange({ ...sheet, details: sheet.details.filter((d) => d.id !== id) });
  const addDetail = (): void => {
    const view = DETAIL_VIEWS[sheet.details.length % DETAIL_VIEWS.length];
    onSheetChange({
      ...sheet,
      details: [
        ...sheet.details,
        {
          id: `detail-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 7)}`,
          name: `Detail ${sheet.details.length + 1}`,
          view,
          scale: 100,
        },
      ],
    });
  };

  const exportSvg = (): void =>
    downloadFile(`${sheet.drawingNo || "layout"}.svg`, buildSheetSvg(sheet, meshes, curves,annotations), "image/svg+xml");
  const exportDxf = (): void =>
    downloadFile(`${sheet.drawingNo || "layout"}.dxf`, buildSheetDxf(sheet, meshes, curves,annotations), "application/dxf");

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="Paper-space layout sheet"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
      style={{
        position: "fixed",
        inset: 0,
        background: "rgba(4,6,9,0.66)",
        display: "grid",
        placeItems: "center",
        zIndex: 80,
        padding: 16,
      }}
    >
      <div
        style={{
          display: "flex",
          flexDirection: "column",
          gap: 10,
          width: "min(1080px, 96vw)",
          maxHeight: "94vh",
          overflowY: "auto",
          background: "#0d1218",
          border: "1px solid #263242",
          borderRadius: 8,
          padding: 14,
          color: "#e6edf3",
        }}
      >
        <div style={{ display: "flex", flexWrap: "wrap", gap: 8, alignItems: "center" }}>
          <button type="button" style={buttonStyle} onClick={() => setAlbum(true)}>
            {zh ? "建筑图册" : "Drawing set"}
          </button>
          <strong style={{ fontSize: 14, marginRight: 4 }}>Layout — Paper Space</strong>
          <button type="button" style={buttonStyle} onClick={exportSvg}>
            Export SVG
          </button>
          <button type="button" style={buttonStyle} onClick={exportDxf}>
            Export DXF
          </button>
          <button type="button" style={buttonStyle} onClick={() => {
            setPrintProblem(false);
            void printLayoutSvg(sheet.paperSize, buildSheetSvg(sheet, meshes, curves,annotations))
              .catch(() => setPrintProblem(true));
          }}>
            Print
          </button>
          {printProblem && <span role="alert">Unable to print. Try Export SVG.</span>}
          <button type="button" style={buttonStyle} onClick={addDetail}>
            Add Detail
          </button>
          <span style={{ flex: 1 }} />
          <button type="button" style={buttonStyle} onClick={onClose}>
            Close
          </button>
        </div>

        <div style={{ display: "flex", flexWrap: "wrap", gap: 10 }}>
          <label style={labelStyle}>
            Paper size
            <select
              style={inputStyle}
              value={sheet.paperSize}
              onChange={(e) => patchSheet({ paperSize: e.target.value as PaperSize })}
            >
              {PAPER_SIZES.map((size) => (
                <option key={size} value={size}>
                  {size} ({PAPER_SIZES_MM[size].width}×{PAPER_SIZES_MM[size].height} mm)
                </option>
              ))}
            </select>
          </label>
          <label style={labelStyle}>
            Project
            <input
              style={inputStyle}
              value={sheet.project}
              onChange={(e) => patchSheet({ project: e.target.value })}
            />
          </label>
          <label style={labelStyle}>
            Date
            <input
              style={inputStyle}
              type="date"
              value={sheet.date}
              onChange={(e) => patchSheet({ date: e.target.value })}
            />
          </label>
          <label style={labelStyle}>
            Drawing No.
            <input
              style={inputStyle}
              value={sheet.drawingNo}
              onChange={(e) => patchSheet({ drawingNo: e.target.value })}
            />
          </label>
        </div>

        <div
          style={{
            background: "#ffffff",
            border: "1px solid #33445c",
            borderRadius: 2,
            boxShadow: "0 10px 36px rgba(0,0,0,0.55)",
            padding: 14,
          }}
        >
          <div
            style={{
              border: "1.5px solid #111",
              padding: 10,
              display: "flex",
              flexDirection: "column",
              gap: 10,
            }}
          >
            {sheet.details.length === 0 ? (
              <div
                style={{
                  aspectRatio: `${paper.width} / ${paper.height}`,
                  display: "grid",
                  placeItems: "center",
                  color: "#666",
                  fontSize: 13,
                  border: "1px dashed #999",
                }}
              >
                No detail viewports — use “Add Detail” to place a Make2D viewport.
              </div>
            ) : (
              <div
                style={{
                  display: "grid",
                  gridTemplateColumns: `repeat(${cols}, minmax(0, 1fr))`,
                  gap: 10,
                }}
              >
                {sheet.details.map((detail, index) => (
                  <div
                    key={detail.id}
                    style={{
                      border: "1px solid #999",
                      display: "flex",
                      flexDirection: "column",
                      minWidth: 0,
                      background: "#ffffff",
                      color: "#111",
                    }}
                  >
                    <div
                      style={{
                        display: "flex",
                        flexWrap: "wrap",
                        gap: 6,
                        alignItems: "center",
                        padding: "6px 8px",
                        borderBottom: "1px solid #bbb",
                        fontSize: 11,
                      }}
                    >
                      <input
                        aria-label="Detail name"
                        style={{ ...inputStyle, background: "#f2f2f2", color: "#111", borderColor: "#bbb", flex: "1 1 90px" }}
                        value={detail.name}
                        onChange={(e) => patchDetail(detail.id, { name: e.target.value })}
                      />
                      <select
                        aria-label="Detail view"
                        style={{ ...inputStyle, background: "#f2f2f2", color: "#111", borderColor: "#bbb" }}
                        value={detail.view}
                        onChange={(e) =>
                          patchDetail(detail.id, { view: e.target.value as DetailViewConfig["view"] })
                        }
                      >
                        {DETAIL_VIEWS.map((v) => (
                          <option key={v} value={v}>
                            {v[0].toUpperCase() + v.slice(1)}
                          </option>
                        ))}
                      </select>
                      <select
                        aria-label="Detail scale"
                        style={{ ...inputStyle, background: "#f2f2f2", color: "#111", borderColor: "#bbb" }}
                        value={detail.scale}
                        onChange={(e) => patchDetail(detail.id, { scale: Number(e.target.value) })}
                      >
                        {(DETAIL_SCALES.includes(detail.scale) ? DETAIL_SCALES : [...DETAIL_SCALES, detail.scale].sort((a, b) => a - b)).map((s) => (
                          <option key={s} value={s}>
                            1:{s}
                          </option>
                        ))}
                      </select>
                      <button
                        type="button"
                        aria-label={`Remove ${detail.name}`}
                        style={{ ...buttonStyle, background: "#f2f2f2", color: "#111", borderColor: "#bbb", padding: "5px 9px" }}
                        onClick={() => removeDetail(detail.id)}
                      >
                        ×
                      </button>
                    </div>
                    <div style={{ aspectRatio: `${paper.width} / ${paper.height}`, maxHeight: 320, width: "100%" }}>
                      <DetailPreview sheet={sheet} index={index} meshes={meshes} curves={curves} annotations={annotations} />
                    </div>
                  </div>
                ))}
              </div>
            )}

            <div
              style={{
                alignSelf: "flex-end",
                display: "grid",
                gridTemplateColumns: "1fr 1fr",
                border: "1.5px solid #111",
                color: "#111",
                fontSize: 11,
                minWidth: 280,
              }}
            >
              <div style={{ padding: "5px 8px", borderRight: "1px solid #111", borderBottom: "1px solid #111" }}>
                <strong>{sheet.project || "—"}</strong>
              </div>
              <div style={{ padding: "5px 8px", borderBottom: "1px solid #111" }}>
                Drawing No. <strong>{sheet.drawingNo || "—"}</strong>
              </div>
              <div style={{ padding: "5px 8px", borderRight: "1px solid #111" }}>
                Scale: see details · {sheet.date || "—"}
              </div>
              <div style={{ padding: "5px 8px" }}>{sheet.paperSize} sheet</div>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
