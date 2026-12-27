import type {NativeDwgOverlayView} from "../viewport/nativeDwgReferenceOverlay";
import type { CadReferenceRenderState } from "../viewport/cadReferenceRenderOwner";

interface ViewportCadReferenceCueProps {
  hasCadReferences: boolean;
  dwgReference?:NativeDwgOverlayView; dwgReady?:boolean;
  cadClipped: boolean;
  isZh: boolean;
  cadRenderState: CadReferenceRenderState;
}

export function ViewportCadReferenceCue({
  hasCadReferences,dwgReference,dwgReady,
  cadClipped,
  isZh,
  cadRenderState,
}: ViewportCadReferenceCueProps) {
  return (
    <>
      {dwgReference?.shown&&<div role="status" className="vp-chip" style={{position:"absolute",top:52,left:12,zIndex:7,pointerEvents:"none"}} data-native-dwg-reference={dwgReady?"ready":"pending"}>{cadClipped?(isZh?"剖切期间隐藏参考图纸":"Drawing hidden during clipping"):!dwgReady?(isZh?"参考图纸显示不可用":"Source drawing display unavailable"):(isZh?"TOMOAI 只读源图纸 · ":"TOMOAI source drawing · ")+dwgReference.source.source_units+(dwgReference.source.unitless_display_only?(isZh?"（原始坐标，未校准）":" (raw coordinates, uncalibrated)"):"")}{dwgReady&&(dwgReference.progress?<span data-reference-event={dwgReference.progress.key} data-reference-receipt={dwgReference.progress.receiptId}> · {dwgReference.progress.origin==="tool_result"?(isZh?"实际工具已返回":"Actual tool result"):(isZh?"原生裁图已生成":"Native crop prepared")}: {dwgReference.progress.label} · {isZh?"未配准":"unregistered"}</span>:dwgReference.region&&<span> · {isZh?"已查看候选区域":"Viewed candidate region"}: {dwgReference.region.label} · {isZh?"未配准":"unregistered"}</span>)}</div>}
      {hasCadReferences && <div role="status" className="vp-chip"
        style={{position:"absolute",bottom:36,left:12,zIndex:7,pointerEvents:"none"}}>
        {cadClipped ? (isZh ? "剖切时隐藏只读 CAD 参照" : "Read-only CAD reference hidden while clipping")
          : cadRenderState === "failed" ? (isZh ? "CAD 参照显示失败，数据仍保留" : "CAD reference could not be displayed; data retained")
          : cadRenderState === "context-lost" ? (isZh ? "图形上下文已丢失，CAD 参照仍保留" : "Graphics context lost; CAD reference data retained")
          : cadRenderState === "ready" ? (isZh ? "只读 CAD 参照" : "Read-only CAD reference")
          : (isZh ? "正在准备只读 CAD 参照…" : "Preparing read-only CAD reference…")}
      </div>}
    </>
  );
}
