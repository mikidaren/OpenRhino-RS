import {ExactDxfChooserAction} from "./ExactDxfChooserAction";
import type {DxfSource,DxfReviewFlow} from "../app/exchange/exactDxfReview";
import React, { useEffect, useMemo, useRef, useState } from "react";
import { Layers, Upload, CheckSquare, Square, AlertTriangle, Compass, X, FileCode2 } from "lucide-react";
import { MixedCadCalibrationPanel,type MixedCadUiReview,type MixedCadUiSummary } from "./MixedCadCalibrationPanel";
import type {MixedCadWorkerSession} from "../cad/mixedCadWorkerClient";
import { CadCalibrationProof } from "./CadCalibrationProof";
import { calibrateCadByKnownLength } from "../cad/calibrateCadByKnownLength";
import type { CalibrationImportConfirmation, PendingCadCalibrationImport } from "../cad/pendingCadCalibrationImport";
import type { PreviewCalibrationRequest } from "../cad/calibrationRawPreview";
import { hatchNotice } from "../cad/hatchNotices";
import type { CadImportOptions, CadParsedDocument, DwgHeaderInfo } from "../cad/tomoCad";
import { largeCadCoordinates, resolveCadAutoUnit } from "../cad/cadUnits";

/*
 * Wave C-1D — Bilingual CAD Import & Layer Picker Modal.
 *
 * Dark architectural-studio themed dialog matching RhinoOptionsModal and
 * ShowcaseGalleryModal. Two modes:
 *   1. DWG diagnostic mode — binary .dwg detected, DXF save-as guidance.
 *   2. DXF layer picker    — header summary, georeference banner, unit scale,
 *      selectable / searchable AutoCAD layer list, import footer.
 *
 * CRITICAL: every React hook (useState / useEffect / useMemo) is declared
 * strictly BEFORE the `if (!open) return null;` early return. Zero hooks after.
 */

const autoLayer = (layer: CadParsedDocument["layers"][number]) =>
  layer.entityCount > 0 && layer.visible && !layer.frozen;

export type MixedCadImportLane=Readonly<{session:MixedCadWorkerSession;summary:MixedCadUiSummary;current:()=>boolean}>;
export type MixedCadImportConfirmation=Readonly<{review:MixedCadUiReview;current:()=>boolean}>;

export interface CadImportModalProps {
  exactDxf?:{source:DxfSource;flow:DxfReviewFlow};
  open: boolean;
  fileName: string;
  parsedDoc: CadParsedDocument | null;
  dwgInfo?: DwgHeaderInfo | null;
  pilot?: {problem?: string};
  conversionProblem?: string | null;
  readProblem?: string;
  zh?: boolean;
  onConfirm: (options: CadImportOptions) => void;
  calibration?: PendingCadCalibrationImport;
  onConfirmCalibrated?: (options:CadImportOptions, confirmation:CalibrationImportConfirmation) => void;
  mixedCalibration?: MixedCadImportLane;
  onConfirmMixedCalibrated?: (options:CadImportOptions, confirmation:MixedCadImportConfirmation) => void;
  mixedCalibrationBusy?: boolean;
  mixedCalibrationUnavailable?:boolean;
  onConfirmReadOnlyReferences?: (options: CadImportOptions) => void;
  readOnlyReferenceProblem?: string;
  readOnlyReferenceBusy?: boolean;
  dwgSession?: {
    bytes: Uint8Array;
    engine?: "native" | "converter";
    converterName?: string;
    detectedConverters: Array<{ kind: "odaFileConverter" | "libreDwg"; name: string; path: string }>;
    nativeError?: string;
    busyConverter?: boolean;
    converterError?: string;
    onRetryConverter?: (customPath?: string) => Promise<void>;
  };
  onClose: () => void;
}

/* ------------------------------------------------------------------ */
/* Static styles                                                      */
/* ------------------------------------------------------------------ */

const overlayStyle: React.CSSProperties = {
  position: "fixed",
  inset: 0,
  background: "rgba(8,10,14,0.7)",
  zIndex: 140,
  display: "flex",
  alignItems: "center",
  justifyContent: "center",
};

const panelStyle: React.CSSProperties = {
  width: "min(920px, 95vw)",
  maxHeight: "90vh",
  overflowY: "auto",
  background: "#161a20",
  color: "#e6ebf2",
  border: "1px solid #2c333e",
  borderRadius: 12,
  boxShadow: "0 20px 70px rgba(0,0,0,0.6)",
  fontFamily: "Segoe UI, system-ui, sans-serif",
};

const iconBadgeStyle: React.CSSProperties = {
  display: "flex",
  alignItems: "center",
  justifyContent: "center",
  width: 36,
  height: 36,
  borderRadius: 9,
  border: "1px solid #3a4553",
  background: "linear-gradient(160deg,#243040,#1b232d)",
  color: "#7fb0ff",
  flexShrink: 0,
};

const closeButtonStyle: React.CSSProperties = {
  display: "flex",
  alignItems: "center",
  justifyContent: "center",
  width: 32,
  height: 32,
  borderRadius: 8,
  border: "1px solid #39424f",
  background: "#20262f",
  color: "#c6d0dc",
  cursor: "pointer",
  flexShrink: 0,
};

const batchButtonStyle: React.CSSProperties = {
  display: "inline-flex",
  alignItems: "center",
  gap: 5,
  padding: "5px 10px",
  borderRadius: 6,
  border: "1px solid #39424f",
  background: "#20262f",
  color: "#c6d0dc",
  fontSize: 12,
  cursor: "pointer",
};

const badgeBase: React.CSSProperties = {
  display: "inline-flex",
  alignItems: "center",
  padding: "1px 6px",
  borderRadius: 4,
  fontSize: 10,
  fontWeight: 700,
  letterSpacing: 0.4,
  lineHeight: 1.5,
};

/* ------------------------------------------------------------------ */
/* Tiny presentational helper                                         */
/* ------------------------------------------------------------------ */

// Parsed source bounds include every layer and can approximate arcs.
// Do not infer the source unit or measure the selected building from them.
function sourceSpan({ valid, min, max }: CadParsedDocument["bounds"], scale: number) {
  if (!valid) return null;
  const spans = [0, 1].map(i => (max[i] - min[i]) * scale);
  if (!spans.every(n => Number.isFinite(n) && n >= 0) || !spans.some(n => n > 0)) return null;
  return spans.map(n => Number(n.toPrecision(6))).join(" × ") + " m";
}

function Stat({ label, value }: { label: string; value: string }) {
  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 3, minWidth: 0 }}>
      <span style={{ fontSize: 10, textTransform: "uppercase", letterSpacing: 0.5, color: "#8290a3" }}>{label}</span>
      <span style={{ fontSize: 13, fontWeight: 600, color: "#e6ebf2", overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
        {value}
      </span>
    </div>
  );
}

/* ------------------------------------------------------------------ */
/* Component                                                          */
/* ------------------------------------------------------------------ */

export function CadImportModal({
  open,
  fileName,
  parsedDoc,
  dwgInfo,
  pilot,
  conversionProblem,
  readProblem,
  zh = false,
  onConfirm,exactDxf,
  calibration,
  onConfirmCalibrated,
  mixedCalibration,
  onConfirmMixedCalibrated,
  mixedCalibrationBusy=false,
  mixedCalibrationUnavailable=false,
  onConfirmReadOnlyReferences,
  readOnlyReferenceProblem,
  readOnlyReferenceBusy = false,
  dwgSession,
  onClose,
}: CadImportModalProps) {
  // ---- ALL hooks strictly above the `if (!open) return null` early return ----

  const [query, setQuery] = useState("");
  const [unitScale, setUnitScale] = useState("auto");
  const [calibrationOpen,setCalibrationOpen]=useState(false);
  const activeAdoption=useRef<object|null>(null);
  const [adoption,setAdoption]=useState<{request:PreviewCalibrationRequest;scale:number;layers:string[];source:PendingCadCalibrationImport;claim:object}|null>(null);
  const updateAdoption=(value:Omit<NonNullable<typeof adoption>,"claim">|null)=>{
    const claim=value ? {} : null;
    activeAdoption.current=claim;
    setAdoption(value && claim ? {...value,claim} : null);
  };
  const [mixedOpen,setMixedOpen]=useState(false);
  const activeMixed=useRef<object|null>(null);
  const [mixedDraft,setMixedDraft]=useState<{review:MixedCadUiReview;source:MixedCadImportLane;claim:object}|null>(null);
  const updateMixedDraft=(review:MixedCadUiReview|null)=>{
    const claim=review && mixedCalibration ? {} : null;
    activeMixed.current=claim;
    setMixedDraft(review && mixedCalibration && claim ? {review,source:mixedCalibration,claim} : null);
  };
  const closeMixed=()=>{
    updateMixedDraft(null);
    setMixedOpen(false);
    mixedCalibration?.session.invalidateDraft();
  };
  const autoUnit = useMemo(() => (parsedDoc ? resolveCadAutoUnit(parsedDoc) : null), [parsedDoc]);
  const autoLargeCoordinates = useMemo(
    () => !!parsedDoc && !!autoUnit && largeCadCoordinates(parsedDoc.bounds, autoUnit.scale),
    [parsedDoc, autoUnit],
  );
  const [shiftToOrigin, setCenterToOrigin] = useState(autoLargeCoordinates);
  const [requestReferences, setRequestReferences] = useState(false);
  const offersReferences = !!onConfirmReadOnlyReferences && /\.dxf$/i.test(fileName)
    && (parsedDoc?.entityBreakdown.INSERT ?? 0) > 0;
  const useReferences = offersReferences && requestReferences;
  const centerToOrigin = !useReferences && !calibrationOpen && !mixedOpen && shiftToOrigin;
  const [showSkipped, setShowSkipped] = useState(false);
  const [converterPathInput, setConverterPathInput] = useState(
    () => dwgSession?.detectedConverters[0]?.path ?? "",
  );
  const defaults = useMemo(() => (parsedDoc?.layers ?? []).filter(autoLayer).map(l => l.name), [parsedDoc]);
  const [selectedLayerNames, writeLayerNames] = useState<string[]>(defaults);
  const setSelectedLayerNames=(value:React.SetStateAction<string[]>)=>{
    updateAdoption(null);
    if(mixedOpen) closeMixed();
    writeLayerNames(value);
  };
  const adopted=calibration && calibrationOpen && adoption?.source===calibration &&
    adoption.layers===selectedLayerNames && activeAdoption.current===adoption.claim && calibration.current() ? adoption : null;
  const [calibrationDraftVersion,setCalibrationDraftVersion]=useState(0);
  useEffect(()=>{
    updateAdoption(null);
    setCalibrationDraftVersion(version=>version+1);
  },[selectedLayerNames]);

  // Reset when the picker opens or the document changes.
  useEffect(() => {
    if (!open) return;
    setCenterToOrigin(autoLargeCoordinates);
    setRequestReferences(false);
    setSelectedLayerNames(defaults);
    setShowSkipped(false);
    setUnitScale("auto");
    setCalibrationOpen(false);
    closeMixed();
    updateAdoption(null);
    setQuery("");
  }, [open, defaults, calibration, mixedCalibration, autoLargeCoordinates]);

  const busyCancel = useRef<HTMLButtonElement>(null);
  const refusalAction = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    if (!open || !useReferences) return;
    if (readOnlyReferenceBusy) busyCancel.current?.focus();
    else if (readOnlyReferenceProblem) refusalAction.current?.focus();
  }, [open, useReferences, readOnlyReferenceBusy, readOnlyReferenceProblem]);

  // Escape-to-close while the dialog is open.
  useEffect(() => {
    if (!open) return undefined;
    const prev = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape" && !event.isComposing) {
        event.preventDefault();
        event.stopPropagation();
        onClose();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
      prev?.focus?.({ preventScroll: true });
    };
  }, [open, onClose]);

  const unitScaleOptions = useMemo(
    () => [
      {
        value: "auto",
        label: parsedDoc && autoUnit
          ? autoUnit.inferred
            ? (zh
                ? `自动换算（${autoUnit.labelZh} → m, ×${autoUnit.scale}）`
                : `Auto (${autoUnit.labelEn} → m, ×${autoUnit.scale})`)
            : (zh
                ? `自动（${autoUnit.labelZh} → m, ×${autoUnit.scale}）`
                : `Auto (${autoUnit.labelEn} → m, ×${autoUnit.scale})`)
          : "Auto",
      },
      { value: "0.001", label: "mm → m (×0.001)" },
      { value: "0.01", label: "cm → m (×0.01)" },
      { value: "1", label: "m → m (×1.0)" },
      { value: "0.0254", label: "inch → m (×0.0254)" },
      { value: "0.3048", label: "feet → m (×0.3048)" },
    ],
    [parsedDoc, autoUnit, zh],
  );

  const unitScaleOverride = useMemo(
    () => (unitScale === "auto" ? undefined : Number(unitScale)),
    [unitScale],
  );

  const selectedSet = useMemo(() => new Set(selectedLayerNames), [selectedLayerNames]);
  const canStageMixed=!!mixedCalibration && mixedCalibration.current() &&
    selectedSet.size===mixedCalibration.summary.layers.length && mixedCalibration.summary.layers.every(l=>selectedSet.has(l.name));
  const adoptedMixed=mixedOpen && canStageMixed && mixedDraft?.source===mixedCalibration &&
    activeMixed.current===mixedDraft.claim ? mixedDraft : null;
  const skipped = (parsedDoc?.layers.length ?? 0) - defaults.length;
  const filteredLayers = useMemo(() => {
    const layers = parsedDoc?.layers ?? [];
    const needle = query.trim().toLowerCase();
    // Search the whole drawing. Keep manually restored layers visible on collapse.
    if (!needle) return showSkipped ? layers : layers.filter(l => autoLayer(l) || selectedSet.has(l.name));
    return layers.filter((layer) => layer.name.toLowerCase().includes(needle));
  }, [parsedDoc, query, showSkipped, selectedSet]);

  const selectionStats = useMemo(() => {
    const layers = parsedDoc?.layers ?? [];
    const selectedLayers = layers.filter((layer) => selectedSet.has(layer.name));
    return {
      selected: selectedLayers.length,
      hasSourceRestrictions: selectedLayers.some(layer => layer.locked || layer.frozen || !layer.visible),
      total: layers.length,
      entities: selectedLayers.reduce((sum, layer) => sum + layer.entityCount, 0),
    };
  }, [parsedDoc, selectedSet]);

  // ---- Early return AFTER every hook ----
  if (!open) return null;

  // ---- Non-hook helpers below this point ----
  const isZh = !!zh;
  const dwg = dwgInfo;
  const blockNotice = isZh
    ? "块参照会展开为独立对象，不保留共享块定义。修改一处不会同步到其他位置。"
    : "Block references become independent objects. The shared definition is not retained, so edits affect only one instance.";

  const header = (titleZh: string, titleEn: string, subtitle: string) => (
    <div
      style={{
        display: "flex",
        alignItems: "center",
        justifyContent: "space-between",
        gap: 12,
        padding: "16px 20px 14px",
        borderBottom: "1px solid #2a313b",
        background: "linear-gradient(120deg,#1b2028,#171b21)",
      }}
    >
      <div style={{ display: "flex", alignItems: "center", gap: 10, minWidth: 0 }}>
        <span style={iconBadgeStyle}>
          <Layers size={18} />
        </span>
        <div style={{ minWidth: 0 }}>
          <h2 style={{ margin: 0, fontSize: 17, fontWeight: 650, letterSpacing: 0.2 }}>
            {isZh ? titleZh : titleEn}
          </h2>
          <p style={{ margin: "3px 0 0", fontSize: 12, color: "#93a0b1", overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
            {subtitle}
          </p>
        </div>
      </div>
      <button type="button" onClick={onClose} title={isZh ? "关闭 (Esc)" : "Close (Esc)"} aria-label={isZh ? "关闭" : "Close"} style={closeButtonStyle}>
        <X size={16} />
      </button>
    </div>
  );

  const toggleLayer = (name: string) => {
    setSelectedLayerNames((prev) => (prev.includes(name) ? prev.filter((n) => n !== name) : [...prev, name]));
  };

  const filteredNames = filteredLayers.filter(l => l.entityCount > 0).map((layer) => layer.name);

  const selectAll = () => setSelectedLayerNames((prev) => Array.from(new Set([...prev, ...filteredNames])));

  const selectVisible = () => {
    const names = filteredLayers.filter(autoLayer).map((layer) => layer.name);
    setSelectedLayerNames((prev) => Array.from(new Set([...prev, ...names])));
  };

  const selectNone = () => setSelectedLayerNames((prev) => prev.filter((n) => !filteredNames.includes(n)));

  const invertSelection = () =>
    setSelectedLayerNames((prev) => {
      const next = new Set(prev);
      for (const name of filteredNames) {
        if (next.has(name)) next.delete(name);
        else next.add(name);
      }
      return Array.from(next);
    });

  // Zero-friction auto unit conversion: never disable Import for unitless drawings.
  const requiresUnit = parsedDoc?.unitLabel === "Unitless";
  const resolvedUnitScale = unitScaleOverride ?? (autoUnit?.inferred ? autoUnit.scale : undefined);
  const displayScale = adoptedMixed?.review.metresPerRawUnit ?? adopted?.scale ?? resolvedUnitScale;
  const effectiveScale = displayScale ?? autoUnit?.scale ?? 1;
  const largeCoordinates = !!parsedDoc && largeCadCoordinates(parsedDoc.bounds, effectiveScale);
  const noModel = parsedDoc?.skippedPaperSpace && !parsedDoc.layers.some(layer => layer.entityCount > 0);
  const cannotImport = readOnlyReferenceBusy || mixedCalibrationBusy || selectionStats.selected === 0 || !!noModel;
  const handleConfirm = () => {
    if (cannotImport) return;
    const options = {
      unitScaleOverride: resolvedUnitScale,
      centerToOrigin,
      includeLayers: selectedLayerNames,
      curveSegments: 32,
    };
    if(adoptedMixed){
      onConfirmMixedCalibrated?.(options,{review:adoptedMixed.review,current:()=>activeMixed.current===adoptedMixed.claim});
      return;
    }
    if(adopted){
      onConfirmCalibrated?.(options,{request:adopted.request,current:()=>activeAdoption.current===adopted.claim});
      return;
    }
    const confirm = (useReferences ? onConfirmReadOnlyReferences : undefined) ?? onConfirm;
    confirm(options);
  };

  /* ----- DXF layer-picker mode ----- */
  if (parsedDoc) {
    const hasInserts = parsedDoc.entityBreakdown.INSERT > 0;
    // cadDocumentToScene subtracts the full drawing offset before filtering layers.
    const { min, max, valid } = parsedDoc.bounds;
    const offset = !exactDxf && centerToOrigin && valid && !hasInserts
      ? [(min[0]+max[0])/2, (min[1]+max[1])/2, min[2]].map(v => v * effectiveScale)
      : null;
    const span = hasInserts ? null : sourceSpan(parsedDoc.bounds, effectiveScale);
    const fileUnit = requiresUnit
      ? (parsedDoc.insunits
          ? (isZh ? "未知" : "Unknown") + " (" + parsedDoc.insunits + ")"
          : autoUnit?.inferred
            ? (isZh ? `未声明 → ${autoUnit.labelZh}` : `Unitless → ${autoUnit.labelEn}`)
            : (isZh ? "未声明" : "Unitless"))
      : parsedDoc.unitLabel;
    return (
      <div style={overlayStyle} role="presentation" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
        <div style={panelStyle} role="dialog" aria-modal="true" aria-label={isZh ? "导入 CAD 图层" : "Import CAD Layers"}
          onKeyDown={event => {
            // Keep native activation and tab navigation out of the viewport's repeat/SubD shortcuts.
            if (event.key === "Enter" || event.key === " " || event.key === "Tab") event.stopPropagation();
          }}>
          {header(isZh ? "导入 CAD 图层" : "Import CAD Layers", isZh ? "导入 CAD 图层" : "Import CAD Layers", fileName)}

          {pilot && <div role="status" style={{padding:"8px 20px",color:"#f0c675",fontSize:12}}>
            {isZh ? "本地 DWG 线条试验 · 仅直线和无弧轻量多段线。请核对单位、图层和颜色。"
              : "Local DWG line pilot · LINE and straight LWPOLYLINE only. Check units, layers and colors."}
          </div>}
          {/* Header summary strip */}
          <div
            style={{
              display: "grid",
              gridTemplateColumns: "repeat(auto-fit,minmax(110px,1fr))",
              gap: 12,
              padding: "14px 20px",
              borderBottom: "1px solid #2a313b",
              background: "#171c23",
            }}
          >
            <Stat label={isZh ? "文件" : "File"} value={fileName} />
            <Stat label="AutoCAD" value={parsedDoc.acadVersion} />
            <Stat label={isZh ? "原图单位" : "File units"} value={fileUnit} />
            <Stat label={isZh ? "图元" : "Entities"} value={String(parsedDoc.entityCount)} />
            <Stat label={isZh ? "图层" : "Layers"} value={String(parsedDoc.layers.length)} />
            <Stat label={isZh ? "源文件块定义" : "Source blocks"} value={String(parsedDoc.blocksCount)} />
          </div>

          {/* Show current settings, not just the initial suggestions. */}
          {(centerToOrigin || largeCoordinates || (autoUnit?.inferred && unitScale === "auto") || hasInserts || parsedDoc.skippedPaperSpace) && (
            <div
              style={{
                display: "flex",
                alignItems: "flex-start",
                gap: 9,
                margin: "14px 20px 0",
                padding: "10px 12px",
                borderRadius: 8,
                border: "1px solid #6b5424",
                background: "rgba(178,132,32,0.12)",
                color: "#f0c675",
                fontSize: 12,
                lineHeight: 1.5,
              }}
            >
              <AlertTriangle size={16} style={{ flexShrink: 0, marginTop: 1 }} />
              <div role="status">
                {centerToOrigin ? (
                  <div>
                    {isZh
                      ? "将平移导入几何的 XY 和 Z 标高，不是移动镜头。工程不保存还原偏移量。"
                      : "Moves the imported XY coordinates and Z elevations, not the camera. The project does not store the offset for reversal."}
                    {exactDxf && <div>{isZh?"审核摘要将显示所有已核准精确曲线范围的实际偏移，不计注释等省略项。":"The native review shows the applied offset from all admitted exact curve bounds; omitted annotations are excluded."}</div>}
                    {!exactDxf && hasInserts && <div>{isZh
                      ? "块展开后按所有模型图层计算偏移；实际数值见导入日志。"
                      : "Offset uses all model layers after expanding blocks. See the import log for the applied offset."}</div>}
                    {offset?.every(Number.isFinite) && (
                      <div>{isZh ? "按全图范围减去 (X, Y, Z)：" : "Offset subtracted (all layers, X, Y, Z): "}({offset.join(", ")}) m</div>
                    )}
                  </div>
                ) : largeCoordinates && (
                  <div>{isZh ? "坐标较大，保留原坐标。图形可能远离原点。" : "Original coordinates retained. Objects may be far from the origin."}</div>
                )}
                {parsedDoc.skippedPaperSpace && <div>
                  {isZh ? "已跳过布局图纸空间的图元，仅导入模型空间。" : "Paper space entities skipped. Only model space is imported."}
                  {noModel && (isZh ? "没有可导入的模型图元。" : " No importable model entities found.")}
                </div>}
                {hasInserts && <div>{blockNotice}</div>}
                {autoUnit?.inferred && unitScale === "auto" && !adopted && !adoptedMixed && (
                  <div>{isZh
                    ? `${autoUnit.reasonZh ?? "已自动识别单位比例"}（×${autoUnit.scale}），如需调整可在下方下拉框切换。`
                    : `${autoUnit.reasonEn ?? "Auto-selected unit scale"} (×${autoUnit.scale}). You can change it in the dropdown below.`}</div>
                )}
              </div>
            </div>
          )}
          {parsedDoc.unreadModelRecords && (
            <div role="note" style={{ margin: "10px 20px 0", color: "#f0c675", fontSize: 12 }}>
              {isZh
                ? `部分导入：${parsedDoc.unreadModelRecords.total} 条顶层模型记录无法读取，不会导入。 `
                : `Partial import: ${parsedDoc.unreadModelRecords.total} top-level model records could not be read and will not be imported. `}
              {parsedDoc.unreadModelRecords.types.map(({kind,count})=>`${kind} × ${count}`).join(" · ")}
            </div>
          )}
          {parsedDoc.warnings.length > 0 && (
            <details style={{ margin: "10px 20px 0", color: "#f0c675", fontSize: 12 }}>
              <summary style={{ cursor: "pointer" }}>
                {parsedDoc.skippedMInsert && (isZh
                  ? "部分导入：不支持的阵列块将被跳过。"
                  : "Partial import: unsupported MINSERT array blocks will be skipped. ")}
                {isZh ? `解析提示（${parsedDoc.warnings.length}）` : `DXF notices (${parsedDoc.warnings.length})`}
                {/\.dxf$/i.test(fileName) && " " + hatchNotice(parsedDoc, isZh, !cannotImport && selectionStats.entities > 0)}
              </summary>
              <ul style={{ maxHeight: 100, overflowY: "auto", overflowWrap: "anywhere" }}>
                {parsedDoc.warnings.map((message, i) => <li key={i}>{message}</li>)}
              </ul>
            </details>
          )}

          {/* Import settings row */}
          <div
            style={{
              display: "flex",
              flexWrap: "wrap",
              alignItems: "center",
              gap: 18,
              padding: "16px 20px",
              borderBottom: "1px solid #2a313b",
            }}
          >
            <label style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 12, color: "#aeb9c8" }}>
              <Compass size={15} style={{ color: "#7fb0ff" }} />
              <span style={{ whiteSpace: "nowrap" }}>{isZh ? "单位比例" : "Unit Scale"}</span>
              <select
                value={unitScale}
                onChange={(e) => {
                  setUnitScale(e.target.value);
                  setCalibrationOpen(false);
                  closeMixed();
                  updateAdoption(null);
                }}
                style={{
                  padding: "6px 9px",
                  borderRadius: 7,
                  border: "1px solid #39424f",
                  background: "#1e242c",
                  color: "#e6ebf2",
                  fontSize: 12,
                  outline: "none",
                  cursor: "pointer",
                }}
              >
                {unitScaleOptions.map((option) => (
                  <option key={option.value} value={option.value}>
                    {option.label}
                  </option>
                ))}
              </select>
            </label>

            <label style={{ display: "flex", alignItems: "center", gap: 7, fontSize: 12, color: "#c6d0dc", cursor: "pointer" }}>
              <input
                type="checkbox"
                checked={centerToOrigin}
                disabled={useReferences||calibrationOpen||mixedOpen}
                onChange={(e) => setCenterToOrigin(e.target.checked)}
                style={{ width: 15, height: 15, accentColor: "#5b8cff", cursor: "pointer" }}
              />
              <span>{isZh ? "移动几何至原点（含标高）" : "Move geometry to origin (including Z)"}</span>
            </label>
            {offersReferences && (
              <label style={{ display: "flex", alignItems: "flex-start", gap: 7, fontSize: 12, color: "#c6d0dc" }}>
                <input type="checkbox" checked={useReferences} disabled={readOnlyReferenceBusy}
                  onChange={(event) => setRequestReferences(event.currentTarget.checked)} />
                <span>
                  <strong>{isZh ? "以只读参照导入块（试用）" : "Import blocks as read-only references (pilot)"}</strong>
                  <br />{isZh
                    ? "保留原图坐标。受支持的非块图元仍可编辑。关闭此选项可按常规导入。"
                    : "Keeps source coordinates. Supported non-block entities remain editable. Uncheck for regular import."}
                </span>
              </label>
            )}
            {span && (
              <span role="status" style={{ color: "#b6d6ff", fontSize: 12, fontVariantNumeric: "tabular-nums" }}>
                {isZh ? "原图 XY 坐标跨度（全部图层）" : "Source XY span (all layers)"} ≈ {span}
              </span>
            )}
          </div>

          {calibration && onConfirmCalibrated && <div style={{margin:"12px 20px"}}>
            <button type="button" style={batchButtonStyle} aria-expanded={calibrationOpen} onClick={()=>{
              setCalibrationOpen(!calibrationOpen);
              setUnitScale("auto");
              setCenterToOrigin(false);
              updateAdoption(null);
            }}>{calibrationOpen ? (isZh ? "关闭两点校准" : "Close two-point calibration")
              : (isZh ? "用已知长度校准（两点）" : "Calibrate with a known length (two points)")}</button>
            {calibrationOpen && <CadCalibrationProof key={calibrationDraftVersion} zh={isZh} stage={calibrateCadByKnownLength}
              pending={{load:calibration.preview,onAdopt:value=>updateAdoption(value ? {...value,layers:selectedLayerNames,source:calibration}:null)}}/>}
          </div>}

          {mixedCalibrationUnavailable && <p role="status" style={{margin:"12px 20px",fontSize:12,color:"#f0c675"}}>
            {isZh ? "未能核验完整源图，无法使用两点混合校准。手动选择比例的普通导入仍可用，但可能略过不支持的图元。"
              : "This file could not be fully verified for mixed calibration. Ordinary import with a manually chosen scale is still available, and may skip unsupported entities."}
          </p>}
          {mixedCalibration && onConfirmMixedCalibrated && <div>
            <button type="button" style={{...batchButtonStyle,margin:"12px 20px"}} disabled={!canStageMixed}
              aria-expanded={mixedOpen} onClick={()=>{
                if(mixedOpen){closeMixed();return;}
                setUnitScale("auto");
                setCenterToOrigin(false);
                setMixedOpen(true);
              }}>{mixedOpen ? (isZh ? "关闭混合图纸校准" : "Close mixed DXF calibration")
                : (isZh ? "用已知长度校准混合图纸（两点）" : "Calibrate mixed DXF with a known length (two points)")}</button>
            {!canStageMixed && <p role="status" style={{margin:"0 20px 10px"}}>
              {isZh ? "混合校准须保留整份已核验图纸的图层，且工程不能改变。" :
                "Mixed calibration requires all verified drawing layers and an unchanged document."}
            </p>}
            {mixedOpen && canStageMixed && <MixedCadCalibrationPanel session={mixedCalibration.session}
              summary={mixedCalibration.summary} onDraft={updateMixedDraft} zh={isZh}/>}
            {mixedCalibrationBusy && <p role="status" style={{margin:"0 20px 10px"}}>
              {isZh ? "正在复核并导入，可取消。" : "Rechecking the calibrated import. You can still cancel."}
            </p>}
          </div>}

          {/* Layer toolbar: search + batch actions */}
          <div style={{ display: "flex", flexWrap: "wrap", alignItems: "center", justifyContent: "space-between", gap: 10, padding: "14px 20px 8px" }}>
            <div style={{ position: "relative", flex: "1 1 220px", minWidth: 180 }}>
              <Layers
                size={14}
                style={{ position: "absolute", left: 10, top: "50%", transform: "translateY(-50%)", color: "#7d8b9c", pointerEvents: "none" }}
              />
              <input
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder={isZh ? "搜索图层名称…" : "Search layers…"}
                aria-label={isZh ? "搜索图层" : "Search layers"}
                style={{
                  width: "100%",
                  boxSizing: "border-box",
                  padding: "7px 11px 7px 30px",
                  borderRadius: 7,
                  border: "1px solid #39424f",
                  background: "#1e242c",
                  color: "#e6ebf2",
                  fontSize: 12,
                  outline: "none",
                }}
              />
            </div>
            <div style={{ display: "flex", flexWrap: "wrap", gap: 6 }}>
              {query.trim() && filteredNames.length > 0 && (
                <button type="button" onClick={() => setSelectedLayerNames(filteredNames)} style={batchButtonStyle}>
                  {isZh ? "仅选搜索结果" : "Select only matches"}
                </button>
              )}
              <button type="button" onClick={selectAll} style={batchButtonStyle}>
                <CheckSquare size={13} /> {isZh ? "全选" : "All"}
              </button>
              <button type="button" onClick={selectVisible} style={batchButtonStyle}>
                {isZh ? "可见" : "Visible"}
              </button>
              <button type="button" onClick={selectNone} style={batchButtonStyle}>
                <Square size={13} /> {isZh ? "无" : "None"}
              </button>
              <button type="button" onClick={invertSelection} style={batchButtonStyle}>
                {isZh ? "反选" : "Invert"}
              </button>
            </div>
          </div>

          {skipped > 0 && !query.trim() && (
            <div style={{ margin: "0 20px 8px", fontSize: 12, color: "#a9b7c9" }}>
              {isZh ? `默认略过 ${skipped} 个空、关闭或冻结图层。` : `Skipped ${skipped} empty, off or frozen layers by default. `}
              <button type="button" style={batchButtonStyle} aria-expanded={showSkipped}
                onClick={() => setShowSkipped(v => !v)}>
                {showSkipped ? (isZh ? "收起" : "Collapse") : (isZh ? "查看略过图层" : "Show skipped")}
              </button>
            </div>
          )}

          {/* Interactive CAD layer list */}
          <div
            style={{
              margin: "0 20px",
              maxHeight: "min(42vh, 380px)",
              overflowY: "auto",
              border: "1px solid #2c333e",
              borderRadius: 8,
              background: "#12161b",
            }}
          >
            {filteredLayers.length === 0 && (
              <div style={{ padding: 20, textAlign: "center", fontSize: 12, color: "#7d8b9c" }}>
                {!query.trim() && skipped ? (isZh ? "没有默认可选图层" : "No layers selected by default")
                  : (isZh ? "无匹配图层" : "No matching layers")}
              </div>
            )}
            {filteredLayers.map((layer) => {
              const checked = selectedSet.has(layer.name);
              return (
                <label
                  key={layer.name}
                  style={{
                    display: "flex",
                    alignItems: "center",
                    gap: 9,
                    padding: "8px 12px",
                    borderBottom: "1px solid #1e242c",
                    cursor: "pointer",
                    background: checked ? "rgba(91,140,255,0.05)" : "transparent",
                  }}
                >
                  <input
                    type="checkbox"
                    disabled={!layer.entityCount}
                    checked={checked}
                    onChange={() => toggleLayer(layer.name)}
                    style={{ width: 15, height: 15, accentColor: "#5b8cff", cursor: "pointer", flexShrink: 0 }}
                  />
                  <span
                    title={`ACI ${layer.aciColor}`}
                    style={{
                      width: 14,
                      height: 14,
                      borderRadius: 3,
                      background: layer.colorHex,
                      border: "1px solid rgba(255,255,255,0.25)",
                      flexShrink: 0,
                    }}
                  />
                  <span
                    style={{
                      ...badgeBase,
                      padding: "1px 5px",
                      border: "1px solid #39424f",
                      background: "#20262f",
                      color: "#9aa7b8",
                      flexShrink: 0,
                    }}
                  >
                    ACI {layer.aciColor}
                  </span>
                  <span
                    style={{
                      flex: 1,
                      minWidth: 0,
                      fontSize: 12,
                      color: checked ? "#e6ebf2" : "#aeb9c8",
                      overflow: "hidden",
                      textOverflow: "ellipsis",
                      whiteSpace: "nowrap",
                    }}
                  >
                    {layer.name}
                  </span>
                  {!layer.visible && (
                    <span style={{ ...badgeBase, border: "1px solid #5a3340", background: "#3a2029", color: "#ef8fa5" }}>OFF</span>
                  )}
                  {layer.frozen && (
                    <span style={{ ...badgeBase, border: "1px solid #2f4a63", background: "#1c2c3a", color: "#7fb7ea" }}>
                      {isZh ? "冻结" : "FROZEN"}
                    </span>
                  )}
                  {layer.locked && (
                    <span style={{ ...badgeBase, border: "1px solid #5a4b2b", background: "#332b1a", color: "#e0bd6f" }}>
                      {isZh ? "锁定" : "LOCKED"}
                    </span>
                  )}
                  <span
                    style={{
                      padding: "1px 8px",
                      borderRadius: 999,
                      border: "1px solid #39424f",
                      background: "#20262f",
                      color: "#aeb9c8",
                      fontSize: 11,
                      fontVariantNumeric: "tabular-nums",
                      whiteSpace: "nowrap",
                      flexShrink: 0,
                    }}
                  >
                    {layer.entityCount}
                  </span>
                </label>
              );
            })}
          </div>

          {readOnlyReferenceBusy && (
            <p role="status" style={{ margin: "12px 20px 0", color: "#b6d6ff" }}>
              {isZh ? "正在检查只读块。可取消并关闭。" : "Checking read-only blocks. You can cancel and close."}
            </p>
          )}
          {!readOnlyReferenceBusy && useReferences && readOnlyReferenceProblem && (
            <div role="alert" style={{ margin: "12px 20px 0", color: "#f0c675", fontSize: 13, lineHeight: 1.5 }}>
              <div>{isZh ? "无法按只读参照导入，本次没有写入模型。" : "Read-only reference import was refused. Nothing was added to the model."}</div>
              <div>{readOnlyReferenceProblem}</div>
              <button type="button" ref={refusalAction} style={batchButtonStyle} onClick={() => setRequestReferences(false)}>
                {isZh ? "改用常规导入" : "Switch to regular import"}
              </button>
            </div>
          )}
              {conversionProblem && (
            <p role="alert" style={{ margin: "12px 20px 0", color: "#f0c675", fontSize: 13, lineHeight: 1.5 }}>
              {conversionProblem}
            </p>
          )}
          {dwgSession?.engine && (
            <div role="status" style={{ margin: "10px 20px 0", display: "flex", alignItems: "center", justifyContent: "space-between", flexWrap: "wrap", gap: 8, fontSize: 12, color: "#7fb7ea" }}>
              <span>
                {dwgSession.engine === "converter"
                  ? (isZh ? `已通过本地转换器解析：${dwgSession.converterName || "DWG Converter"}` : `Parsed via local converter: ${dwgSession.converterName || "DWG Converter"}`)
                  : (isZh ? "已通过 TOMO3D 原生纯 Rust DWG 引擎解析（无需外部工具）。" : "Parsed via native pure-Rust DWG engine (zero external dependencies).")}
              </span>
              {dwgSession.onRetryConverter && (
                <button
                  type="button"
                  disabled={!!dwgSession.busyConverter}
                  onClick={() => void dwgSession.onRetryConverter?.(converterPathInput)}
                  style={{ ...batchButtonStyle, padding: "4px 10px", fontSize: 11 }}
                >
                  {dwgSession.busyConverter
                    ? (isZh ? "正在转换…" : "Converting…")
                    : (isZh ? "使用本地转换器重解析 (ODA / dwg2dxf)" : "Re-parse via local converter (ODA / dwg2dxf)")}
                </button>
              )}
            </div>
          )}
          {dwgSession?.converterError && (
            <p role="alert" style={{ margin: "6px 20px 0", color: "#f0c675", fontSize: 12 }}>
              {dwgSession.converterError}
            </p>
          )}
          {/* Footer */}
          <div
            style={{
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              flexWrap: "wrap",
              gap: 12,
              padding: "16px 20px 18px",
              marginTop: 14,
              borderTop: "1px solid #2a313b",
              background: "linear-gradient(120deg,#1b2028,#171b21)",
            }}
          >
            <span style={{ fontSize: 12, color: "#93a0b1", flex: "1 1 240px" }}>
              {isZh
                ? `已选 ${selectionStats.selected} / ${selectionStats.total} 图层 · 约 ${selectionStats.entities} 个图元`
                : `${selectionStats.selected} / ${selectionStats.total} layers selected`}
              {selectionStats.hasSourceRestrictions && (
                <span role="status" style={{ display: "block", color: "#f0c675", lineHeight: 1.5 }}>
                  {isZh ? "原图的锁定、冻结和关闭状态不会导入。新图层可见且可编辑。"
                    : "Source locks, freeze and off states are not preserved. New layers are visible and editable."}
                </span>
              )}
            </span>
            <div style={{ display: "flex", gap: 9 }}>
              <button
                type="button"
                ref={busyCancel}
                onClick={onClose}
                style={{ ...batchButtonStyle, padding: "8px 16px", fontSize: 13 }}
              >
                {isZh ? "取消" : "Cancel"}
              </button>
              {exactDxf&&!useReferences?<ExactDxfChooserAction key={JSON.stringify([unitScale,centerToOrigin,selectedLayerNames,displayScale])} source={exactDxf.source} flow={exactDxf.flow}
                options={{unitScaleOverride:displayScale,centerToOrigin,includeLayers:selectedLayerNames}} disabled={cannotImport} zh={isZh} done={onClose} onFallbackOrdinary={cannotImport?undefined:handleConfirm}/>:              <button
                type="button"
                autoFocus={!cannotImport}
                onClick={handleConfirm}
                disabled={cannotImport}
                style={{
                  ...batchButtonStyle,
                  padding: "8px 16px",
                  fontSize: 13,
                  fontWeight: 600,
                  borderColor: "#3d6fd6",
                  background: cannotImport ? "#2a2f38" : "linear-gradient(160deg,#3f6fd6,#2f56ac)",
                  color: cannotImport ? "#6b7787" : "#ffffff",
                  cursor: cannotImport ? "not-allowed" : "pointer",
                }}
              >
                <Upload size={15} /> {isZh ? "导入 CAD" : "Import CAD"}
              </button>}
            </div>
          </div>
        </div>
      </div>
    );
  }

  /* ----- Binary DWG diagnostic mode ----- */
  if (dwg) {
    return (
      <div style={overlayStyle} role="presentation" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
        <div style={{ ...panelStyle, width: "min(640px, 95vw)" }} role="dialog" aria-modal="true" aria-label={isZh ? "DWG 文件诊断" : "DWG Diagnostic"}>
          {header("未导入 DWG", "DWG not imported", fileName)}

          <div style={{ padding: "26px 24px 8px", display: "flex", flexDirection: "column", alignItems: "center", gap: 14, textAlign: "center" }}>
            <span
              style={{
                display: "flex",
                alignItems: "center",
                justifyContent: "center",
                width: 58,
                height: 58,
                borderRadius: 14,
                border: "1px solid #6b5424",
                background: "rgba(178,132,32,0.12)",
                color: "#f0c675",
              }}
            >
              <AlertTriangle size={28} />
            </span>

            <span
              style={{
                display: "inline-flex",
                alignItems: "center",
                gap: 7,
                padding: "5px 12px",
                borderRadius: 999,
                border: "1px solid #3a4553",
                background: "#20262f",
                color: "#c6d0dc",
                fontSize: 12,
                fontFamily: "Consolas, Menlo, monospace",
              }}
            >
              <Compass size={14} style={{ color: "#7fb0ff" }} />
              {dwg.isDwg ? (isZh ? "文件头" : "File header") + " · " + dwg.versionCode
                : (isZh ? "未识别 DWG 文件头" : "Unrecognized DWG header")}
            </span>

            <p style={{ margin: 0, maxWidth: 520, fontSize: 13, lineHeight: 1.7, color: "#c6d0dc" }}>
              {pilot?.problem ? (isZh
                ? "本地 DWG 线条试验："+pilot.problem+" 未导入或上传文件。"
                : "Local DWG line pilot: "+pilot.problem+" No geometry imported. File not uploaded.")
                : <>{dwg.isDwg
                ? (isZh ? "当前版本只识别了 DWG 文件头。" : "This version recognized only the DWG header. ")
                : (isZh ? dwg.hintZh : dwg.hintEn + " ")}
              {isZh ? "未解析或导入几何，文件也没有上传。"
                : "No geometry was decoded or imported. The file was not uploaded."}</>}
            </p>
            {dwgSession?.nativeError && (
              <p role="alert" style={{ margin: 0, maxWidth: 520, fontSize: 12, lineHeight: 1.5, color: "#f0c675" }}>
                {dwgSession.nativeError}
              </p>
            )}
            {dwgSession?.onRetryConverter && (
              <div style={{ width: "100%", maxWidth: 540, display: "flex", flexDirection: "column", gap: 8, textAlign: "left" }}>
                <label style={{ fontSize: 12, color: "#c6d0dc" }}>
                  {isZh ? "本地转换器路径（ODAFileConverter.exe 或 dwg2dxf.exe，可留空自动检测）：" : "Local converter path (ODAFileConverter or dwg2dxf; leave blank to auto-detect):"}
                </label>
                <div style={{ display: "flex", gap: 8 }}>
                  <input
                    type="text"
                    value={converterPathInput}
                    onChange={(e) => setConverterPathInput(e.target.value)}
                    placeholder={isZh ? "例如 C:\\Program Files\\ODA\\...\\ODAFileConverter.exe" : "e.g. C:\\Program Files\\ODA\\...\\ODAFileConverter.exe"}
                    style={{ flex: 1, minWidth: 0, padding: "6px 10px", borderRadius: 6, border: "1px solid #39424f", background: "#0f1318", color: "#e6ebf2", fontSize: 12 }}
                  />
                  <button
                    type="button"
                    disabled={!!dwgSession.busyConverter}
                    onClick={() => void dwgSession.onRetryConverter?.(converterPathInput)}
                    style={{ ...batchButtonStyle, padding: "6px 12px", fontSize: 12, borderColor: "#3d6fd6", color: "#ffffff", background: dwgSession.busyConverter ? "#2a2f38" : "#2f56ac" }}
                  >
                    {dwgSession.busyConverter
                      ? (isZh ? "转换中…" : "Converting…")
                      : (isZh ? "使用本地转换器导入" : "Import via local converter")}
                  </button>
                </div>
                {dwgSession.converterError && (
                  <span role="alert" style={{ fontSize: 12, color: "#f0c675" }}>{dwgSession.converterError}</span>
                )}
              </div>
            )}

            <div
              style={{
                display: "flex",
                alignItems: "flex-start",
                gap: 10,
                width: "100%",
                maxWidth: 540,
                marginTop: 4,
                padding: "13px 15px",
                borderRadius: 9,
                border: "1px solid #2f4a63",
                background: "rgba(64,128,200,0.09)",
                textAlign: "left",
              }}
            >
              <FileCode2 size={18} style={{ flexShrink: 0, color: "#7fb7ea", marginTop: 1 }} />
              <span style={{ fontSize: 12, lineHeight: 1.65, color: "#b8cde3" }}>
                {dwg.isDwg
                  ? (isZh
                    ? "在能打开此图的 CAD 软件中，选择「另存为」或「导出」，另存为 ASCII DXF。回到 TOMO3D 导入该副本，并核对图纸单位。"
                    : "Open this drawing in a CAD application that can read it. Use Save As or Export to create an ASCII DXF copy, then import the copy into TOMO3D and check the drawing units.")
                  : (isZh
                    ? "请先用原 CAD 软件打开此图，确认格式和文件是否完整。不要只改文件后缀。"
                    : "Open the file in its original CAD application to verify the format and whether it is intact. Do not just rename the extension.")}
              </span>
            </div>
          </div>

          <div style={{ display: "flex", justifyContent: "flex-end", padding: "18px 24px" }}>
            <button type="button" onClick={onClose} style={{ ...batchButtonStyle, padding: "8px 18px", fontSize: 13 }}>
              {isZh ? "关闭" : "Close"}
            </button>
          </div>
        </div>
      </div>
    );
  }

  /* ----- Fallback: nothing parsed and no binary-DWG info ----- */
  return (
    <div style={overlayStyle} role="presentation" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div style={{ ...panelStyle, width: "min(520px, 95vw)" }} role="dialog" aria-modal="true"
        onKeyDown={readProblem ? (event) => {
          if (event.key !== "Escape" || event.nativeEvent.isComposing) return;
          event.preventDefault();
          event.stopPropagation();
          onClose();
        } : undefined}
        aria-label={readProblem ? (isZh ? "无法读取 DXF" : "Cannot read DXF") : (isZh ? "导入 CAD" : "Import CAD")}>
        {header(readProblem ? "无法读取 DXF" : "导入 CAD", readProblem ? "Cannot read DXF" : "Import CAD", fileName)}
        <div style={{ padding: "40px 24px", textAlign: "center", color: "#93a0b1", fontSize: 13, lineHeight: 1.6 }}>
          <FileCode2 size={30} style={{ color: "#5b6b7d", marginBottom: 12 }} />
          {readProblem ? <div role="alert" style={{ color: "#f0c675", overflowWrap: "anywhere" }}>
            <div>{fileName}</div>
            <div>{readProblem}</div>
          </div> : <div>{isZh ? "尚未解析到可导入的 CAD 文档。" : "No CAD document has been parsed yet."}</div>}
        </div>
        <div style={{ display: "flex", justifyContent: "flex-end", padding: "16px 24px" }}>
          <button type="button" autoFocus={!!readProblem} onClick={onClose} style={{ ...batchButtonStyle, padding: "8px 18px", fontSize: 13 }}>
            {isZh ? "关闭" : "Close"}
          </button>
        </div>
      </div>
    </div>
  );
}

export default CadImportModal;
