import {useEffect,useRef,useState} from "react";
import type {CadImportOptions} from "../cad/tomoCad";
import type {DxfReview,DxfReviewFlow,DxfSource} from "../app/exchange/exactDxfReview";
export function ExactDxfChooserAction({source,flow,options,disabled,zh,done,onFallbackOrdinary}:{
  source:DxfSource;flow:DxfReviewFlow;options:CadImportOptions;disabled:boolean;zh:boolean;done:()=>void;onFallbackOrdinary?:()=>void;
}){
  const key=JSON.stringify([options.unitScaleOverride,options.centerToOrigin,options.includeLayers]);
  const identity=useRef({source,key});identity.current={source,key};const live=useRef(true);
  const [result,setResult]=useState<{source:DxfSource;key:string;review?:DxfReview;error?:string}|null>(null),[busy,setBusy]=useState(false);
  useEffect(()=>{live.current=true;return()=>{live.current=false};},[]);
  const shown=result?.source===source&&result.key===key?result:undefined;
  useEffect(()=>()=>shown?.review?.discard(),[shown?.review]);
  async function act(){
    if(busy||disabled)return;
    const current=()=>live.current&&identity.current.source===source&&identity.current.key===key;
    setBusy(true);
    try{
      if(shown?.review){await shown.review.accept();if(current())done();}
      else{
        const review=await flow.prepare(source,options);
        if(current())setResult({source,key,review});else review.discard();
      }
    }catch(e){if(current())setResult({source,key,error:e instanceof Error?e.message:"invalidDxfReview"});}
    finally{if(live.current)setBusy(false);}
  }
  const summary=shown?.review;
  return <div>
    {summary&&<p role="status">{zh?
      `将导入 ${summary.curves} 条原生精确曲线、${summary.layers} 个图层。源单位代码 ${summary.sourceUnits??"未声明"}，采用 ${summary.metresPerUnit} 米/单位。按图层排除 ${summary.excludedByLayers} 段；源记录省略 ${summary.omittedRecords}，原生曲线段省略 ${summary.omittedSegments}，块记录排除 ${summary.excludedBlockRecords}。原点偏移（米）：${summary.shiftMetres.join(", ")}。不保留共享块身份、文字、布局或原图文件。`:
      `Import ${summary.curves} native exact curves on ${summary.layers} layers. Source unit code: ${summary.sourceUnits??"missing"}; ${summary.metresPerUnit} m/unit. Excluded by layers: ${summary.excludedByLayers} segments. Omitted: ${summary.omittedRecords} source records, ${summary.omittedSegments} native segments, ${summary.excludedBlockRecords} block records. Origin shift (m): ${summary.shiftMetres.join(", ")}. Shared block identity, text, layouts and the original file are not retained.`}</p>}
    {shown?.error&&<p role="alert">{shown.error==="nonemptyDxfDestination"?
      (zh?"此工程非空，未修改。新建工程后重新选择本文件；此入口不会覆盖或追加到现有模型。":"This project is not empty and was not changed. Choose New, then select the DXF again. This route does not replace or append to this model."):
      shown.error==="unsupportedDxfScope"?(zh?"Rust 未能核准所选单位或源几何。请核对源文件的单位声明和所选图层。未导入。":"Rust could not admit this unit selection or source geometry. Check the source unit declaration and selected layers. Nothing was imported."):
      shown.error==="dxfReviewTooLarge"?(zh?"原生审核支持不超过 2 MiB 的 DXF。":"Native review accepts DXF files up to 2 MiB."):
      shown.error==="dxfReviewEncoding"?(zh?"本次原生审核需要可核验的 UTF-8 DXF。":"This native review requires a verified UTF-8 DXF."):
      shown.error==="uncertainDxfPublication"?(zh?"未能确认导入结果。请检查当前工程，不要直接重试。":"The import outcome could not be confirmed. Inspect the current project before retrying."):
      (zh?"审核已失效或不可用。请重新审核。":"The review is stale or unavailable. Review the source again.")}</p>}
    {shown?.error==="nonemptyDxfDestination"&&<button type="button" onClick={flow.newProject}>{zh?"新建工程…":"New project…"}</button>}
    {shown?.error&&onFallbackOrdinary&&<button type="button" onClick={onFallbackOrdinary}>{zh?"改用普通 CAD 导入":"Import as ordinary CAD"}</button>}
    <button type="button" disabled={busy||disabled} onClick={()=>void act()}>{busy?(zh?"处理中…":"Working…"):summary?(zh?"确认导入精确曲线":"Import reviewed exact curves"):(zh?"审核原生 DXF":"Review native DXF")}</button>
  </div>;
}
