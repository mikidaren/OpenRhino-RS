

interface ViewportWholeObjectPaintCueProps {
  paintingWholeObject: boolean;
  isZh: boolean;
}

export function ViewportWholeObjectPaintCue({
  paintingWholeObject,
  isZh,
}: ViewportWholeObjectPaintCueProps) {
  return (
    <>
      {paintingWholeObject && <div role="status" data-whole-object-paint=""
        style={{position:"absolute",bottom:18,left:"50%",transform:"translateX(-50%)",pointerEvents:"none",
          background:"var(--bg-1)",color:"var(--text-1)",border:"1px solid var(--line)",padding:"6px 10px",borderRadius:4}}>
        {isZh?"点击一个可编辑对象，涂整件对象。Esc 取消。":"Click one editable object to paint the whole object. Esc cancels."}
      </div>}
    </>
  );
}
