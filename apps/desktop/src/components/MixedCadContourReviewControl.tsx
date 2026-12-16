import {useEffect,useRef,useState} from "react";
import type {MixedCadWorkerSession} from "../cad/mixedCadWorkerClient";
import {MixedCadContourPreview} from "./MixedCadContourPreview";

type ReadOnlySession=Pick<MixedCadWorkerSession,"canPreviewContours"|"previewContours"|
  "readContourPreview"|"chooseContourPreview"|"closeContourPreview">;

/** Lives only under an established mixed scale review in the actual CAD
 * import picker. No App state, commands, geometry store, history or save. */
export function MixedCadContourReviewControl({session,reviewReceipt,zh}:{
  session:ReadOnlySession;reviewReceipt:string;zh:boolean;
}){
  const t=(cn:string,en:string)=>zh?cn:en;
  const sequence=useRef(0),busy=useRef(false);
  const [phase,setPhase]=useState<"closed"|"pending"|"shown"|"refused">("closed");
  const [,refresh]=useState(0);
  function invalidate(){
    sequence.current++;
    busy.current=false;
    session.closeContourPreview(reviewReceipt);
  }
  useEffect(()=>()=>invalidate(),[reviewReceipt,session]);
  async function open(){
    if(busy.current||!session.canPreviewContours(reviewReceipt)) return;
    const claim=++sequence.current;
    busy.current=true;
    setPhase("pending");
    try{
      const success=await session.previewContours(reviewReceipt);
      if(claim===sequence.current && session.canPreviewContours(reviewReceipt))
        setPhase(success?"shown":"refused");
    } catch {
      if(claim===sequence.current && session.canPreviewContours(reviewReceipt)) setPhase("refused");
    } finally {if(claim===sequence.current) busy.current=false;}
  }

  if(!session.canPreviewContours(reviewReceipt)) return null;
  const snapshot=phase==="shown"?session.readContourPreview(reviewReceipt):null;
  return <div>
    {(phase==="closed"||phase==="refused") && <button type="button" onClick={()=>void open()}>
      {t("阅读闭合轮廓（只读）","Read closed contours (read-only)")}
    </button>}
    {(phase==="pending"||phase==="shown") && <button type="button" onClick={()=>{invalidate();setPhase("closed");}}>
      {t("关闭轮廓预览","Close contour preview")}
    </button>}
    {phase==="pending" && <p role="status">{t("正在核对轮廓。不导入或修改工程。","Checking contours. Nothing is imported or edited.")}</p>}
    {phase==="refused" && <p role="status">{t("未能核对这份轮廓预览。工程没有改变。","No contour preview could be verified. The project is unchanged.")}</p>}
    <MixedCadContourPreview snapshot={snapshot} zh={zh} onChoose={id=>{
      if(session.chooseContourPreview(reviewReceipt,id)) refresh(v=>v+1);
    }}/>
  </div>;
}
