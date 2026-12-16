import type { DrawingSheetReadout, SheetRegionReadout, SheetSourceWitness } from "./drawingSheetReadout";
import type { DrawingReference, PairedDrawingReport } from "./paired-drawing-evidence/read-paired-drawing.mjs";

const numberLabel=(n:number)=>String(Number(n.toPrecision(6)));
const unitNames:Readonly<Record<string,string>>={mm:"mm",cm:"cm",m:"m",in:"in",ft:"ft"};
const region=(id:string, extents:readonly [number,number]|null)=>
  extents?.every(value=>Number.isFinite(value)&&value>0) ? `${id} · ${extents.map(numberLabel).join(" × ")} m` : id;
function refs(items:readonly DrawingReference[], label:string):SheetSourceWitness[] {
  const seen=new Set<string>();
  const list:SheetSourceWitness[]=[];
  for(const item of items) {
    if(!Number.isSafeInteger(item.ordinal) || item.ordinal<1 || !/^[0-9a-f]+$/i.test(item.handle)) continue;
    const ref=`#${item.ordinal} · ${item.handle}`;
    if(seen.has(ref)) continue;
    seen.add(ref);
    list.push({ref,label});
  }
  return list;
}

/** Adapts only the trusted browser reader's source evidence. No raw drawing text,
 * offsets, geometry buffers or write rights are returned to the panel. */
export function projectPairedDrawingSheet(report:PairedDrawingReport):DrawingSheetReadout {
  const regions:SheetRegionReadout[]=report.views.map(view=>({
    id:view.id,kind:view.kind,confidence:"supported",
    region:region(view.id,view.extentsM),
    witnesses:[...refs([view.title],"图名 / Title"),...refs(view.outline,"图框 / Outline")],
  }));
  let units:DrawingSheetReadout["units"]={kind:"missing"};
  const u=report.units;
  const name=u.unit && Object.prototype.hasOwnProperty.call(unitNames,u.unit) ? unitNames[u.unit] : null;
  if(u.status==="confirmed" && name && u.metresPerRawUnit && u.metresPerRawUnit>0 && Number.isFinite(u.metresPerRawUnit)){
    const provenance=report.unitProvenance;
    const witnesses=provenance?.kind==="dxf-header" ? [{ref:provenance.tag,label:"DXF 文件头 / Header"}] :
      provenance?.kind==="verified-dimstyle" ? refs(provenance.records,"模型尺寸 / Model dimensions") : [];
    if(witnesses.length) units={kind:"supported",value:{name,metresPerSourceUnit:u.metresPerRawUnit},witnesses};
  }
  if(u.status==="review" && report.unitConflict){
    const witness=report.unitConflict;
    const witnesses=refs(witness.records,"模型单位依据 / Model unit evidence");
    if(witness.header) witnesses.unshift({ref:"$INSUNITS",label:"DXF 文件头 / Header"});
    if(witnesses.length===2) units={kind:"conflict",witnesses};
  }
  let pairing:DrawingSheetReadout["pairing"]={kind:"missing"};
  let height:DrawingSheetReadout["height"]={kind:"missing"};
  const section=report.section;
  if(section) {
    const question=section.question?.code;
    const cutConfirmed=section.status==="confirmed" || question==="section-datum-conflict" || question==="unverified-section-datums";
    const titleConflict=question==="conflicting-qualified-section-title";
    const titles=section.titles.flatMap(title=>refs([title.source],
      /^[A-Z0-9_-]{1,32}$/i.test(title.building)
        ? `剖面图名 · 建筑 ${title.building} / Building ${title.building}`
        : "剖面图名 / Section title"));
    const outlines=refs(section.outline,"原轮廓 / Original outline");
    const questionRefs=refs(section.question?.evidence??[],"冲突依据 / Conflict evidence");
    if (!regions.some(item=>item.id===section.id)) {
      regions.push({id:section.id,kind:"section",confidence:titleConflict?"conflict":cutConfirmed?"supported":"candidate",
        region:region(section.id,section.extentsM),witnesses:[...titles,...outlines]});
    }
    const planIds=section.cuts.map(cut=>cut.id);
    const cuts=section.cuts.flatMap(cut=>[cut.centerline,...cut.arrowheads,...cut.endNames]);
    if(titleConflict) pairing={kind:"conflict",reason:"section-title",witnesses:questionRefs};
    else if(cutConfirmed && planIds.length && planIds.every(id=>regions.some(row=>row.id===id && row.kind==="plan"))) {
      pairing={kind:"supported",value:{planIds,verticalId:section.id},witnesses:refs(cuts,"剖切线、箭头和编号 / Section cut marks")};
    }
    // The core can return a generic unverified section while the paired
    // level rows retain the actual elevation/dimension conflict.
    const conflicts=report.levels.filter(level=>planIds.includes(level.id+":plan") &&
      level.status==="review" &&
      (level.reason==="cross-view-datum-conflict" || level.reason==="dimension-override-conflict"));
    if(pairing.kind==="supported" && conflicts.length) {
      height={kind:"conflict",witnesses:refs(conflicts.flatMap(level=>level.witnesses),"标高或尺寸冲突 / Level or dimension conflict")};
    }
    else if(question==="section-datum-conflict") height={kind:"conflict",witnesses:questionRefs};
    else if (section.status==="confirmed" && pairing.kind==="supported" && section.levels.length===2) {
      const [base,top]=[...section.levels].sort((a,b)=>(a.elevationM??Infinity)-(b.elevationM??Infinity));
      const baseMetres=base.elevationM,topMetres=top.elevationM;
      const from=refs(base.witnesses,"下标高 / Base level");
      const to=refs(top.witnesses,"上标高 / Top level");
      const basePlanId=base.id+":plan",topPlanId=top.id+":plan";
      // Do not choose an arbitrary storey from a sheet or accept two unrelated levels.
      if(baseMetres!==null && topMetres!==null && base.aboveBaseM===0 && top.aboveBaseM!==null && Number.isFinite(top.aboveBaseM) && top.aboveBaseM>0 &&
        planIds.includes(basePlanId) && planIds.includes(topPlanId) && planIds.length===2 &&
        from.length && to.length && Number.isFinite(topMetres-baseMetres) && topMetres>baseMetres) {
        const delta=topMetres-baseMetres;
        const witnesses=[...from,...to];
        // Match the evidence core's relative tolerance for metric comparisons.
        height=Math.abs(delta-top.aboveBaseM)<=1e-7*Math.max(1,delta,top.aboveBaseM)
          ? {kind:"supported",value:{verticalId:section.id,baseMetres,topMetres},witnesses}
          : {kind:"conflict",witnesses};
      }
    }
  }
  return {regions,units,pairing,height};
}
