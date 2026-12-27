import {useState} from "react";
import type {AgentAttachment} from "../app/nativeTomoAiAttachments";
import type {NativeDwgOverlayView} from "../viewport/nativeDwgReferenceOverlay";
import {captureMetadata,KERNEL_SESSION_PROJECT_VERSION_V2,decodeKernelSessionProjectV2} from "../app/kernelSessionProjectHostV2";
import {downloadProject} from "../app/projectPersistence";
import type {AppLanguage} from "../i18n";

export type DwgEditableCopy={schema:"tomoai.dwg-editable-layer-copy/1";attachment_id:string;source_sha256:string;source_layer:string;source_units:string;resolved_units:string;revision:number;checkpoint:string;imported:number;selected_omitted:number;source_unchanged:true;project_writes:0;provider_calls:0;whole_file_imported:false};
export function editableDwgProject(copy:DwgEditableCopy,attachment:AgentAttachment,layer:string,count:number):string{
  if(copy.schema!=="tomoai.dwg-editable-layer-copy/1"||copy.attachment_id!==attachment.id||copy.source_sha256!==attachment.sha256||copy.source_layer!==layer||copy.imported!==count||copy.source_unchanged!==true||copy.whole_file_imported!==false||copy.project_writes!==0||copy.provider_calls!==0||copy.revision!==1||!copy.checkpoint)throw Error("Native editable copy receipt differs.");
  const name=attachment.name.replace(/\.dwg$/i,"")+" - "+layer+" - editable copy";
  const text=JSON.stringify({app:"TOMO3D",schemaVersion:KERNEL_SESSION_PROJECT_VERSION_V2,kernelRevision:copy.revision,kernelCheckpoint:copy.checkpoint,projectMetadata:captureMetadata({name})})+"\n";
  if(decodeKernelSessionProjectV2(text).kind!=="session")throw Error("Native editable project could not be packaged.");
  return text;
}

/** Only a real native unsupported-class warning triggers the TianZheng guidance. */
export function hasUnsupportedTianZheng(warnings:readonly string[]|undefined):boolean{
  return !!warnings?.some(w=>/unsupported\/proxy/i.test(w)&&/\bTCH_[A-Z0-9_]+\b/i.test(w));
}
export function NativeDwgSourceWarning({view,language}:{view:NativeDwgOverlayView|undefined;language:AppLanguage}){
  const t=(en:string,cn:string)=>language==="zh-CN"?cn:en;
  return hasUnsupportedTianZheng(view?.source.parser_warnings)&&<p className="native-tomoai__source-warning" role="alert">{t("TianZheng proprietary objects were not decoded; these walls/openings or other objects may be missing. In TianZheng, use TExplode/FJDX to explode all TianZheng objects, including those inside Block references, save a standard CAD copy, then re-import. The current view is incomplete.","检测到未解析的天正专有对象，墙、门窗等可能缺失。请在天正中用 TExplode/FJDX 分解本图所有天正对象（含块参照内对象），另存标准 CAD 副本后重新导入。当前参考图不完整。")}</p>;
}
export function NativeDwgSourceTools({view,attachment,language,selectLayer,copy}:{view:NativeDwgOverlayView;attachment:AgentAttachment;language:AppLanguage;selectLayer:(layer?:string)=>void;copy?:(attachment:AgentAttachment,layer:string)=>Promise<DwgEditableCopy>}){
  const t=(en:string,cn:string)=>language==="zh-CN"?cn:en;
  const [busy,setBusy]=useState(false),[note,setNote]=useState("");
  const visibleLayers=[...new Set(view.source.groups.map(g=>g.source_layer))].sort();
  const selected=view.source.source_layers?.find(row=>row.layer===view.selectedLayer);
  const count=selected?.exact_curve_count??0;
  const available=!!copy&&!!selected&&count>0&&count<=(view.source.max_editable_copy_curves??0)&&(!view.source.unitless_display_only||!!attachment.units);
  return <details><summary>{t("Reference layers / editable copy","参考图层 / 可编辑副本")}</summary>
    <label>{t("Isolate reference layer","单独显示参考图层")}<select aria-label={t("Isolate reference layer","单独显示参考图层")} value={view.selectedLayer??""} onChange={e=>{setNote("");selectLayer(e.target.value||undefined);}}>
      <option value="">{t("All visible reference layers","全部可见参考图层")}</option>{visibleLayers.map(layer=><option key={layer}>{layer}</option>)}
    </select></label>
    <small>{t("Reference selection is separate from model object selection. SelLast does not select the reference.","参考图层选择与模型对象选择分离；SelLast 不会选择只读参考图。")}</small>
    {selected&&<small>{t("Exact model-space curves","可复制的精确模型空间曲线")} {count} · {t("Non-exact / unsupported rows","仅显示 / 不支持记录")} {selected.display_only_or_unsupported_count}</small>}
    {view.source.parser_warnings?.length? <details><summary>{t("Source decoder limitations","源图解码限制")}</summary>{view.source.parser_warnings.map((w,i)=><small key={i}>{w}</small>)}</details>:null}
    {copy&&selected&&<><button type="button" disabled={busy||!available} onClick={async()=>{
      const layer=selected.layer;setBusy(true);setNote("");
      try{const result=await copy(attachment,layer);const text=editableDwgProject(result,attachment,layer,count);downloadProject(text,attachment.name.replace(/\.dwg$/i,"")+"-"+layer.replace(/[<>:"/\\|?*]/g,"_")+"-editable.tomo3d.json");setNote(t("Downloaded editable native copy. Open it separately, then click objects or use SelAll. Current project and original are unchanged.","已下载原生可编辑副本。单独打开后可点选对象或用 SelAll 全选；当前工程与原图未修改。"));}
      catch(e){setNote(typeof e==="string"?e:e instanceof Error?e.message:t("Could not create editable copy.","无法创建可编辑副本。"));}finally{setBusy(false);}
    }}>{busy?t("Creating native copy…","正在创建原生副本…"):t("Download editable copy of layer","下载图层可编辑副本")}</button>
    <small>{view.source.unitless_display_only&&!attachment.units?t("Choose nominal source units above before copying.","复制前请在上方指定名义源图单位。"):count>(view.source.max_editable_copy_curves??0)?t("This layer exceeds one native atomic copy. Select a smaller scope.","该层超出单次原生复制范围，请选较小范围。"):t("Copies admitted curves only, not virtual Blocks, text, or proprietary objects. No project changes or model calls.","仅复制已识别精确曲线，不包含虚拟图块、文字或专有对象；不修改项目、不调用模型。")}</small></>}
    {note&&<small role="status">{note}</small>}
  </details>;
}
