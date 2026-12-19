import type { CadReferenceRenderState } from "../viewport/cadReferenceRenderOwner";

interface ViewportCadReferenceCueProps {
  hasCadReferences: boolean;
  cadClipped: boolean;
  isZh: boolean;
  cadRenderState: CadReferenceRenderState;
}

export function ViewportCadReferenceCue({
  hasCadReferences,
  cadClipped,
  isZh,
  cadRenderState,
}: ViewportCadReferenceCueProps) {
  return (
    <>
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
