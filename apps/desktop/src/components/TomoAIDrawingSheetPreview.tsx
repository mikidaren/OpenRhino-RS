import { finiteHeight, hasSheetSupport, hasWitness } from "../ai/drawingSheetReadout";
import type { SheetPreviewLease, SheetQuestion, SheetSourceWitness } from "../ai/drawingSheetReadout";

const zhQuestions:Record<SheetQuestion,string>={
  regions:"当前来源不能可靠区分平面图与对应立面图或剖面图。哪一张是这层的平面图？",
  pairing:"图纸中有不止一个可能的对应关系。哪张立面图或剖面图与这张平面图对应？",
  "section-title-conflict":"剖面的图名指向不同建筑，应以哪一个原图标注为准？",
  "unit-conflict":"现有比例证据互相矛盾。以哪一条原图比例或尺寸为准？",
  units:"没有可信的比例。图中哪一段的实际长度可核对？",
  "height-conflict":"现有楼层标高互相矛盾。应以哪一对上下标高为准？",
  height:"未能从对应视图核实这层的上下标高。图上哪一处标出了这层的标高？",
};
const enQuestions:Record<SheetQuestion,string>={
  regions:"The source cannot reliably distinguish the plan from its elevation or section. Which view is this floor’s plan?",
  pairing:"More than one pairing is possible. Which elevation or section belongs to this plan?",
  "section-title-conflict":"The section titles indicate different buildings. Which title on the drawing should take precedence?",
  "unit-conflict":"The scale evidence conflicts. Which dimension or scale on the drawing should take precedence?",
  units:"The scale is unverified. Which known segment length on this drawing can be checked?",
  "height-conflict":"The floor levels conflict. Which top and bottom levels should take precedence?",
  height:"This floor’s levels could not be verified in its related view. Where on the drawing are those levels marked?",
};
const kinds={plan:["平面图","Plan"],elevation:["立面图","Elevation"],section:["剖面图","Section"]} as const;
const confidence={supported:["有来源支持","Source-supported"],candidate:["待核对","Candidate"],conflict:["证据冲突","Conflicting evidence"]} as const;
const fmt=new Intl.NumberFormat(undefined,{maximumSignificantDigits:8,useGrouping:false});
const refs=(items:readonly SheetSourceWitness[],zh:boolean)=>
  items.length ? <ul aria-label={zh?"原图依据":"Source evidence"}>
    {items.map((item,index)=><li key={`${item.ref}:${index}`}>{item.label} <code>{item.ref}</code></li>)}
  </ul> : null;

export function TomoAIDrawingSheetPreview({lease,zh,onAcknowledge,onDismiss}:{
  lease:SheetPreviewLease|"loading";
  zh:boolean;
  onAcknowledge:()=>void;
  onDismiss:()=>void;
}) {
  const view=lease==="loading" ? {kind:"loading" as const} : lease.view();
  const local=zh ? 0 : 1;
  return <section aria-label={zh?"图纸识别预览":"Drawing recognition preview"} style={{display:"grid",gap:6,fontSize:12}}>
    <strong>{zh?"图纸识别预览（只读）":"Drawing recognition preview (read-only)"}</strong>
    {view.kind==="loading" ? <p role="status">{zh?"正在核对本地图纸依据…":"Checking local drawing evidence…"}</p> : null}
    {view.kind==="unavailable" ? <p role="status">{zh
      ?"当前没有可核实的活动图纸证据。未识别图纸、未生成命令，也未发送请求。"
      :"No verifiable live drawing evidence is available. No drawing identified, commands generated or request sent."}</p> : null}
    {view.kind==="expired" ? <p role="status">{zh
      ?"图纸或工程已变化，旧识别结果已作废。请重新识图。"
      :"The drawing or project changed. This preview expired. Generate a new preview."}</p> : null}
    {view.kind==="review" ? <>
      <p>{zh?"按来源识别视图、比例和标高。此预览不创建或修改任何模型。":
        "Views, scale and elevations are evaluated against the source. This preview does not create or modify a model."}</p>
      <ul aria-label={zh?"图纸视图":"Drawing views"}>
      {view.readout.regions.map((region,index)=><li key={`${region.id}:${index}`}>
        <strong>{kinds[region.kind][local]}</strong> · {region.region} · {confidence[region.confidence==="supported" && !hasWitness(region.witnesses) ? "candidate" : region.confidence][local]}
        {refs(region.witnesses,zh)}
      </li>)}
      </ul>
      <dl>
        <dt>{zh?"图纸单位":"Drawing units"}</dt>
        <dd>{hasSheetSupport(view.readout.units) && view.readout.units.value.name.trim() &&
          Number.isFinite(view.readout.units.value.metresPerSourceUnit) && view.readout.units.value.metresPerSourceUnit>0
          ? `${view.readout.units.value.name} · ${fmt.format(view.readout.units.value.metresPerSourceUnit)} m`
          : view.readout.units.kind==="conflict" ? (zh?"证据冲突":"Evidence conflicts") : (zh?"未核实":"Unverified")}
          {refs(view.readout.units.witnesses??[],zh)}</dd>
        <dt>{zh?"平面与立面 / 剖面对应":"Plan-to-elevation / section pairing"}</dt>
        <dd>{hasSheetSupport(view.readout.pairing) && view.question!=="pairing" && view.question!=="regions"
          ? `${view.readout.pairing.value.planIds.join("、")} → ${view.readout.pairing.value.verticalId}`
          : view.readout.pairing.kind==="conflict" ? (zh?"证据冲突":"Evidence conflicts") : (zh?"未核实":"Unverified")}
          {refs(view.readout.pairing.witnesses??[],zh)}</dd>
        <dt>{zh?"剖面楼层标高与层高":"Section storey datums and storey height"}</dt>
        <dd>{hasSheetSupport(view.readout.height) && hasSheetSupport(view.readout.pairing) &&
          view.readout.height.value.verticalId===view.readout.pairing.value.verticalId &&
          view.question!=="pairing" && view.question!=="regions" &&
          finiteHeight(view.readout.height.value.baseMetres,view.readout.height.value.topMetres)
          ? `${fmt.format(view.readout.height.value.baseMetres)} → ${fmt.format(view.readout.height.value.topMetres)} m · ${fmt.format(view.readout.height.value.topMetres-view.readout.height.value.baseMetres)} m`
          : view.readout.height.kind==="conflict" ? (zh?"证据冲突":"Evidence conflicts") : (zh?"未核实":"Unverified")}
          {refs(view.readout.height.witnesses??[],zh)}</dd>
      </dl>
      <p>{zh ? "楼层标高只定位楼层，不能确认单个墙、柱、洞口或板的上下边界。"
        : "Storey datums locate floors. They do not verify the top or bottom of individual walls, columns, openings or slabs."}</p>
      {view.question ? <p role="status">{(zh?zhQuestions:enQuestions)[view.question]}</p>
        : view.acknowledged ? <p role="status">{zh?"已确认识图结果；未创建或修改模型。":"Preview acknowledged. No model was created or changed."}</p>
        : <button type="button" onClick={onAcknowledge}>{zh?"确认识图结果":"Acknowledge drawing preview"}</button>}
    </> : null}
    <button type="button" onClick={onDismiss}>{zh?"关闭预览":"Dismiss preview"}</button>
  </section>;
}
