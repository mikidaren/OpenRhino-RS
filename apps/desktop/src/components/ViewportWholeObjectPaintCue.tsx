

interface ViewportWholeObjectPaintCueProps {
  paintingWholeObject: boolean;
  paintingFace?:boolean;
  isZh: boolean;
}

export function ViewportWholeObjectPaintCue({
  paintingWholeObject,paintingFace,
  isZh,
}: ViewportWholeObjectPaintCueProps) {
  return (
    <>
      {(paintingWholeObject||paintingFace) && <div role="status" data-whole-object-paint=""
        style={{position:"absolute",bottom:18,left:"50%",transform:"translateX(-50%)",pointerEvents:"none",
          background:"var(--bg-1)",color:"var(--text-1)",border:"1px solid var(--line)",padding:"6px 10px",borderRadius:4}}>
        {paintingFace?(isZh?"单击面 · 双击整件 · 拖框刷面 · Esc 退出":"Click face · Double-click object · Drag to paint faces · Esc to exit"):isZh?"点击一个可编辑对象，涂整件对象。Esc 取消。":"Click one editable object to paint the whole object. Esc cancels."}
      </div>}
    </>
  );
}
