import {useEffect,useRef,useState} from "react";
import "./NativeDwgReferenceInspector.css";
import type {AppLanguage} from "../i18n";
import type {AgentAttachment} from "../app/nativeTomoAiAttachments";
type CandidateRole={role:string;matched_text:string;lexical_only?:boolean};
type CandidateLevel={raw_level_label:string;lexical_only?:boolean};
type Title={title_occurrence_id:string;raw_title:string;anchor_xyz?:number[];receipt_id?:number;row_index?:number};
type Sheet={sheet_id:string;parent_sheet_id?:string|null;region_xy:number[];sha256:string;pixel_mapping:unknown;width:number;height:number;segmentation_state:string;semantic_role_verified:boolean;registration_state:string;title_association_state?:string;title_occurrences?:Title[];role_candidates?:CandidateRole[];level_candidates?:CandidateLevel[];navigation_origin?:unknown};
type AssemblyGroup={group_id:string;raw_level_label?:string;member_sheet_ids:string[];association_state:string;registration_state:string;level_evidence_refs?:string[]};
export type DwgReferenceSet={schema:string;setId:string;attachmentId:string;source_sha256:string;source_units:unknown;resolved_units:unknown;source_bounds_xy:unknown;overview:Sheet;sheets:Sheet[];assembly:{groups:AssemblyGroup[];unassigned_sheet_ids:string[];unmatched_title_occurrences:Title[];title_bindings?:{title_occurrence_id:string;primary_candidate_sheet_id:string;alternate_sheet_ids:string[];association_state:string;association_verified:boolean}[];registration_state:string;physical_alignment_verified:boolean};inventory_state:string;unprocessed_navigation_candidates:unknown[];annotation_state?:unknown;elevation_state?:unknown;elevation_candidates?:unknown;alignment_candidates?:unknown[];scale_state:string;measurement_verified:boolean;provider_calls:number;geometry_written:boolean;source_unchanged:boolean};
export type DwgReferenceImage={setId:string;sheetId:string;sha256:string;pngBase64:string};
type Props={attachment:AgentAttachment;disabled:boolean;language:AppLanguage;inspect:(attachmentId:string,units?:string)=>Promise<DwgReferenceSet>;readImage:(setId:string,sheetId:string)=>Promise<DwgReferenceImage>};
const labelValue=(v:unknown)=>v==null?"—":typeof v==="string"?v:JSON.stringify(v);
const boundsLabel=(v:unknown)=>Array.isArray(v)&&v.length===4&&v.every(n=>typeof n==="number"&&Number.isFinite(n))?v.map(n=>n.toLocaleString("en-US",{maximumFractionDigits:2})).join(" · "):labelValue(v);
export function NativeDwgReferenceInspector({attachment,disabled,language,inspect,readImage}:Props){
  const t=(en:string,zh:string)=>language==="zh-CN"?zh:en;
  const [set,setSet]=useState<DwgReferenceSet>();
  const [image,setImage]=useState<DwgReferenceImage>();
  const [active,setActive]=useState<string>();
  const [working,setWorking]=useState(false);
  const [failure,setFailure]=useState("");
  const generation=useRef(0);
  useEffect(()=>{generation.current++;setSet(undefined);setImage(undefined);setActive(undefined);setFailure("");setWorking(false);},[attachment.id,attachment.units]);
  const chosen=set&&[set.overview,...set.sheets].find(s=>s.sheet_id===active);
  const parent=chosen?.parent_sheet_id?set?.sheets.find(s=>s.sheet_id===chosen.parent_sheet_id):undefined;
  async function show(result:DwgReferenceSet,sheet:Sheet,epoch:number){
    setActive(sheet.sheet_id);setImage(undefined);
    const png=await readImage(result.setId,sheet.sheet_id);
    if(png.setId!==result.setId||png.sheetId!==sheet.sheet_id||png.sha256!==sheet.sha256)throw Error("Reference image pin differs");
    if(generation.current===epoch)setImage(png);
  }
  async function inspectNow(){
    if(working)return;const epoch=++generation.current;setWorking(true);setFailure("");setSet(undefined);setImage(undefined);setActive(undefined);
    try{
      const result=await inspect(attachment.id,attachment.units);
      if(result.schema!=="tomoai.dwg-reference-set/1"||result.attachmentId!==attachment.id||result.source_sha256!==attachment.sha256||result.provider_calls!==0||result.geometry_written!==false||result.source_unchanged!==true)throw Error("Reference receipt does not match the attached drawing");
      if(generation.current!==epoch)return;setSet(result);await show(result,result.overview,epoch);
    }catch{if(generation.current===epoch)setFailure(t("Local reference inspection did not complete. The original drawing was not edited.","本地参考图纸检查未完成，原图纸没有被编辑。"));}
    finally{if(generation.current===epoch)setWorking(false);}
  }
  async function select(sheet:Sheet){if(!set||working)return;const epoch=++generation.current;setWorking(true);setFailure("");try{await show(set,sheet,epoch);}catch{if(generation.current===epoch)setFailure(t("The genuine native crop is unavailable.","真实原生裁图暂不可用。"));}finally{if(generation.current===epoch)setWorking(false);}}
  return <details className="native-tomoai__attachment native-tomoai__reference"><summary>{t("Reference drawing inspection","参考图纸检查")}</summary>
    <button type="button" disabled={disabled||working} onClick={()=>void inspectNow()}>{working?t("Reading local drawing…","正在本地识别图纸…"):t("Automatically inspect and split candidates","自动识别并分割候选区域")}</button>
    <small>{t("Local-only source inspection. No model request or project changes. Candidate regions are not verified independent sheets.","仅本地检查源图纸，不请求模型、不改工程。候选区域不等同已核实的独立图纸。")}</small>
    {failure&&<p role="alert">{failure}</p>}
    {set&&<>
      <small>{t("Declared units","声明单位")}: {labelValue(set.source_units)} · {t("Resolved units","解析单位")}: {labelValue(set.resolved_units)} · {t("Scale","比例")}: {set.measurement_verified?t("Verified","已核实"):t("Unverified","未核实")}</small>
      <small>{t("Source bounds XY","源图坐标范围 XY")}: {boundsLabel(set.source_bounds_xy)}</small>
      <small>{t("Native crop candidates","原生裁图候选")}: {set.sheets.length} · {t("Unprocessed candidates","未处理候选")}: {set.unprocessed_navigation_candidates.length}</small>
      <label>{t("Inspect native crop","检查原生裁图")}<select value={active??""} disabled={working} onChange={e=>{const sheet=[set.overview,...set.sheets].find(s=>s.sheet_id===e.target.value);if(sheet)void select(sheet);}}>
        <option value={set.overview.sheet_id}>{t("Whole drawing overview","整图总览")}</option>
        {set.sheets.map((sheet,i)=><option value={sheet.sheet_id} key={sheet.sheet_id}>{sheet.parent_sheet_id?"↳ ":""}{i+1}. {sheet.title_occurrences?.map(x=>x.raw_title).join(" / ")||t("Unclassified crop","未分类裁图")}{sheet.parent_sheet_id?" · "+t("Nested candidate","子区域"):sheet.segmentation_state==="parent_with_nested_candidates"?" · "+t("Parent region","父区域"):""}</option>)}
      </select></label>
      {chosen&&<>
        {image?.sheetId===chosen.sheet_id&&<figure><img style={{maxWidth:"100%"}} alt={t("Verified native drawing crop","经校验的原生图纸裁图")} src={"data:image/png;base64,"+image.pngBase64}/><figcaption>{chosen.width} × {chosen.height} · {t("Actual crop SHA256","裁图 SHA256")}: {chosen.sha256.slice(0,16)}…</figcaption></figure>}
        <small>{t("Source crop XY","原裁图坐标 XY")}: {boundsLabel(chosen.region_xy)} · {t("Region ID","区域 ID")}: {chosen.sheet_id}{chosen.parent_sheet_id&&(" · "+t("Parent","父区")+": "+chosen.parent_sheet_id)}</small>
        {parent&&<button type="button" disabled={working} onClick={()=>void select(parent)}>{t("Inspect parent region","检查原父区域")}</button>}
        <small>{t("Role candidates (not verified)","视图角色候选（未核实）")}: {chosen.role_candidates?.map(r=>r.role+" ("+r.matched_text+")").join(", ")||t("Unknown","未知")}</small>
        <small>{t("Level label candidates","楼层标签候选")}: {chosen.level_candidates?.map(l=>l.raw_level_label).join(", ")||t("Unknown","未知")}</small>
        <small>{t("Association","关联")}: {chosen.title_association_state??t("Unknown","未知")} · {t("Registration","配准")}: {chosen.registration_state}</small>
        <details><summary>{t("Original crop mapping and provenance","原始裁图映射与溯源")}</summary>{chosen.title_occurrences?.map(o=><small key={o.title_occurrence_id}>{o.raw_title} · {t("Source anchor","源标注锚点")} {labelValue(o.anchor_xyz)} · {t("Evidence","证据")} {o.receipt_id??"—"}/{o.row_index??"—"}</small>)}<small>{set.source_sha256}</small><small>{chosen.sha256}</small><small>{t("Exact source bounds XY","精确源图坐标范围 XY")}: {labelValue(set.source_bounds_xy)}</small><small>{t("Exact crop bounds XY","精确裁图坐标范围 XY")}: {labelValue(chosen.region_xy)}</small><pre style={{whiteSpace:"pre-wrap"}}>{labelValue(chosen.pixel_mapping)}</pre>{set.assembly.title_bindings?.filter(b=>b.primary_candidate_sheet_id===chosen.sheet_id||b.alternate_sheet_ids.includes(chosen.sheet_id)).map(b=><div key={b.title_occurrence_id}><small>{t("Title association candidate","标题关联候选")}: {b.association_state}</small>{[b.primary_candidate_sheet_id,...b.alternate_sheet_ids].filter(id=>id!==chosen.sheet_id).map(id=>{const row=set.sheets.find(s=>s.sheet_id===id);return row&&<button type="button" key={id} disabled={working} onClick={()=>void select(row)}>{t("Alternative region","其他候选区")} · {id}</button>;})}</div>)}</details>
      </>}
      <details open><summary>{t("Candidate reference groups, not physically aligned","参考关联组（尚未实际配准）")}</summary>
        {set.assembly.groups.map(g=><p key={g.group_id}><strong>{g.raw_level_label??g.group_id}</strong> · {g.association_state} · {t("Registration","配准")}: {g.registration_state}<br/>{g.member_sheet_ids.map(id=>{const sheet=set.sheets.find(s=>s.sheet_id===id);return <button key={id} type="button" disabled={!sheet||working} onClick={()=>sheet&&void select(sheet)}>{sheet?.title_occurrences?.[0]?.raw_title??id}</button>;})}</p>)}
        <small>{t("Unassigned regions","未关联区域")}: {set.assembly.unassigned_sheet_ids.length} · {t("Unmatched title occurrences","未匹配标题")}: {set.assembly.unmatched_title_occurrences.length}</small>
        <small>{t("Registration","配准")}: {set.assembly.registration_state} · {t("Alignment candidates","配准候选")}: {set.alignment_candidates?.length??0} · {t("Physical alignment verified","物理对齐已验证")}: {set.assembly.physical_alignment_verified?t("Yes","是"):t("No","否")}</small>
      </details>
      <details><summary>{t("Elevation evidence & coverage","标高证据与覆盖状态")}</summary><small>{t("Annotation coverage","标注覆盖")}: {labelValue(set.annotation_state)}</small><small>{t("Elevation coverage","标高覆盖")}: {labelValue(set.elevation_state)}</small><pre style={{whiteSpace:"pre-wrap",maxHeight:"15em",overflow:"auto"}}>{labelValue(set.elevation_candidates)}</pre><small>{t("No measured or aligned geometry is implied by these candidates.","候选证据并不代表实测尺寸或已经配准的几何。")}</small></details>
    </>}
  </details>;
}