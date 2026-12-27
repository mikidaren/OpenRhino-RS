import {DRAWING_UNITS,isCadDrawing,type AgentAttachment,type AttachmentOptions,type DrawingProblem} from "../app/nativeTomoAiAttachments";
import type {AppLanguage} from "../i18n";

export function attachmentProblemMessage(problem:DrawingProblem,language:AppLanguage){
  const labels:Record<DrawingProblem,readonly [string,string]>={
    singleDrawingOnly:["Use one local drawing per run (one selected PDF page); remove other attachments.","每次仅处理一份本地图纸（PDF 选一页），请移除其他附件。"],
    recognitionPending:["Drawing recognition is unavailable or pending. No drawing data will be sent.","图纸识别暂不可用或尚未完成，不会发送图纸数据。"],
    pageRequired:["Select an actual PDF page.","请选择实际 PDF 页码。"],
    unitsRequired:["The drawing declares no physical unit. Select its intended unit.","图纸未声明物理单位，请选择其实际使用的单位。"],
    scaleInvalid:["Specify a positive integer nominal scale denominator, or leave it unspecified.","请填写正整数名义比例尺分母，或暂不指定。"],
    derivedGrantRequired:["Authorize derived drawing text and coordinates to the configured model.","请授权向已配置模型发送图纸派生文字及坐标。"],
    localOnly:["Local drawing runs do not search online. Turn off public research for this run.","本地图纸任务不进行网络检索，请关闭公开资料检索。"],
    dwgArchitectureUnavailable:["The installed host cannot build architectural concepts from DWG yet. Use exact reference editing instead.","当前原生服务还不支持 DWG 建筑概念建模，请使用精确参考编辑。"],
    quickOnly:["Use Quick for reference editing or enable DWG architectural concepts for Professional.","参考图纸编辑请使用快速模式；专业模式可启用 DWG 建筑概念建模。"],
  };
  return labels[problem][language==="zh-CN"?1:0];
}
export function NativeTomoAIAttachmentCard({attachment:a,language,disabled,edit,remove,dwgArchitecture}:{attachment:AgentAttachment;language:AppLanguage;disabled:boolean;edit:(patch:AttachmentOptions)=>void;remove:()=>void;dwgArchitecture?:{enabled:boolean;setEnabled:(enabled:boolean)=>void}}){
  const t=(en:string,cn:string)=>language==="zh-CN"?cn:en;
  const isDxf=a.kind==="dxf";
  const visualConcept=dwgArchitecture?.enabled===true;
  const countAvailable=(n:unknown):n is number=>typeof n==="number"&&Number.isSafeInteger(n)&&n>=0;
  const counts=countAvailable(a.recognizedRows)&&countAvailable(a.unsupportedRows);
  const dxfDetails=[a.sourceInsunits!=null?`$INSUNITS ${a.sourceInsunits}`:undefined,countAvailable(a.recognizedRows)?t("Reviewed native curve fragments","已审查原生曲线片段")+": "+a.recognizedRows:undefined,countAvailable(a.omittedSourceRecords)?t("Omitted source records","遗漏源记录")+": "+a.omittedSourceRecords:undefined,countAvailable(a.omittedSessionSegments)?t("Omitted native segments","遗漏原生线段")+": "+a.omittedSessionSegments:undefined,countAvailable(a.excludedBlockRecords)?t("Excluded block records","未纳入的图块记录")+": "+a.excludedBlockRecords:undefined].filter(Boolean);
  return <article className="native-tomoai__attachment">
    <div><strong>{a.name}</strong> <button type="button" disabled={disabled} aria-label={t("Remove","移除")+" "+a.name} onClick={remove}>×</button></div>
    {a.state==="local"&&<small>{t("Local attachment","本地附件")}</small>}
    {a.state==="needs_local_recognition"&&<small>{a.message??t("Local recognition pending","待本地识别")}</small>}
    {a.kind==="pdf"&&a.state==="recognized"&&<div>
      <small>{t("Native page count","本地实际页数")}: {a.pageCount??t("Unknown","未知")} · {t("One selected page per run","每次仅处理一页")}</small>
      <label>{t("PDF page","PDF 页码")}
        <input type="number" aria-label={t("PDF page","PDF 页码")} min={1} max={a.pageCount??undefined} step={1} disabled={disabled||!a.pageCount} value={a.page??""}
          onChange={e=>{const n=e.target.valueAsNumber;edit({page:Number.isSafeInteger(n)&&n>0&&n<=(a.pageCount??0)?n:undefined});}}/>
      </label>
      <label>{t("Nominal scale 1 :","名义比例尺 1 :")}
        <input type="number" aria-label={t("Nominal scale denominator","名义比例尺分母")} min={1} max={100000} step={1} disabled={disabled} placeholder={t("Unspecified","未指定")} value={a.scale??""}
          onChange={e=>{const n=e.target.valueAsNumber;edit({scale:e.target.value===""||!Number.isFinite(n)?undefined:n});}}/>
      </label>
      <small>{t("Scale is an adjustable assumption, not a verified measurement. Agent selects actual line IDs.","比例尺是可调整假设，非实测。由 Agent 选择真实线段。")}</small>
    </div>}
    {isCadDrawing(a)&&a.state==="recognized"&&<div>
      <small>{t("Native declared units","原生声明单位")}: {a.sourceUnits??t("Unknown","未知")}</small>
      {isDxf&&dxfDetails.length>0&&<div><small>{dxfDetails.join(" · ")}</small></div>}
      {!isDxf&&counts&&<div><small>{t("Recognized model-space rows","已识别模型空间记录")}: {a.recognizedRows} · {t("Unsupported / display-only","未支持 / 仅显示")}: {a.unsupportedRows}</small></div>}
      {dwgArchitecture&&<div><label><input type="checkbox" checked={visualConcept} disabled={disabled} onChange={e=>dwgArchitecture.setEnabled(e.target.checked)}/>{t("Build architectural concept from DWG","根据 DWG 生成建筑概念模型")}</label>
        <small>{visualConcept?t("Approved: send native drawing images, derived text and coordinates to the configured model. The original DWG stays local; no web search.","已授权：向配置的模型发送原生图纸影像、派生文字和坐标。原始 DWG 保留本机，不联网检索。"):t("Enable to authorize native drawing images, derived text and coordinates (not the raw DWG); otherwise use exact selected-reference editing.","启用即授权发送原生图纸影像、派生文字和坐标（不发送原始 DWG）；否则使用精确参考编辑。")}</small></div>}
      {a.sourceUnits==="Unitless"&&<label>{(visualConcept?t("Nominal drawing units (optional)","名义图纸单位（可选）"):t("Intended drawing units","图纸实际单位"))}<select aria-label={(visualConcept?t("Nominal drawing units (optional)","名义图纸单位（可选）"):t("Intended drawing units","图纸实际单位"))} value={a.units??""} disabled={disabled}
        onChange={e=>edit({units:DRAWING_UNITS.find(u=>u===e.target.value)})}>
        <option value="">{(visualConcept?t("Unspecified — concept assumption","未指定 — 概念假设"):t("Choose units","选择单位"))}</option>{DRAWING_UNITS.map(unit=><option key={unit}>{unit}</option>)}
      </select></label>}
      {isDxf&&a.sourceUnits==="Unitless"&&<small>{t("Choose physical units before native curve recognition.","请先指定物理单位，再识别原生曲线。")}</small>}
      <small>{visualConcept?t("Editable concept, not verified dimensions or an as-built survey. Unknown units remain an adjustable assumption.","可编辑概念模型，并非核实尺寸或实测模型；未知单位仅作为可调假设。"):t("Agent selects recognized source geometry; this is not full-file import.","由 Agent 选择已识别的源图元，不等同整图导入。")}</small>
    </div>}
  </article>;
}
