import {compactReferencePng,pngDataUrl} from "../core/compactReferencePng";
import {useState} from "react";
import type {AppLanguage} from "../i18n";
import type {FloorUnderlayPort} from "../app/useDwgFloorUnderlays";
import {declaredDrawingUnit,placeDwgFloorRaster,rawUnitMetres,similarityFromAnchors,sourcePixel,sourceRasterMapping,sourceRegionXY,type DrawingUnit,type Pair,type XY} from "../core/floorReferenceBinding";
import {inspectReferenceImageBytes,type ReferenceImage} from "../core/referenceImage";
import type {DwgReferenceSet,DwgReferenceImage,Sheet} from "./NativeDwgReferenceInspector";

const emptyPair=["","","",""];
const pairFields=(pair:Pair|undefined)=>pair?pair.flat().map(String):emptyPair;
const readPair=(v:string[]):Pair|undefined=>v.every(x=>x.trim()&&Number.isFinite(Number(x)))?[[Number(v[0]),Number(v[1])],[Number(v[2]),Number(v[3])]]:undefined;
const sha=async(bytes:Uint8Array)=>Array.from(new Uint8Array(await crypto.subtle.digest("SHA-256",new Uint8Array(bytes).buffer)),n=>n.toString(16).padStart(2,"0")).join("");
export function NativeDwgFloorBinding({set,sheet,image,port,disabled,language,onBound,displayName}:{set:Pick<DwgReferenceSet,"source_sha256"|"source_units"|"resolved_units">;sheet:Pick<Sheet,"sheet_id"|"sha256"|"width"|"height"|"title_occurrences"|"level_candidates"|"native_receipt_sha256"|"pixel_mapping"|"region_xy">;image:DwgReferenceImage;port:FloorUnderlayPort;disabled:boolean;language:AppLanguage;onBound?:()=>void;displayName?:string}){
  const t=(en:string,cn:string)=>language==="zh-CN"?cn:en;
  const [level,setLevel]=useState("");const [elevation,setElevation]=useState("");
  const declared=declaredDrawingUnit(set.source_units);
  const [unit,setUnit]=useState<DrawingUnit|undefined>(declared??declaredDrawingUnit(set.resolved_units));
  const [source,setSource]=useState(emptyPair),[world,setWorld]=useState(()=>pairFields(port.latestTargets));
  const [mark,setMark]=useState(0),[busy,setBusy]=useState(false),[message,setMessage]=useState("");
  const mapping=sourceRasterMapping(sheet.pixel_mapping),sourcePair=readPair(source),worldPair=readPair(world);
  const fit=sourcePair&&worldPair?similarityFromAnchors(sourcePair,worldPair):undefined;
  const z=elevation.trim()?Number(elevation):NaN;
  const eligible=!!mapping&&sourceRegionXY(sheet.region_xy)&&!!sourcePair&&!!worldPair&&!!fit&&!!unit&&level.trim()&&Number.isFinite(z)&&!disabled;
  const fields=(values:string[],assign:(v:string[])=>void,prefix:string)=>values.map((v,i)=><label key={i}>{prefix==="Source"?t("Source","源图"):t("World","工程")} {i<2?"A":"B"} {i%2?"Y":"X"}<input aria-label={prefix+" "+(i<2?"A":"B")+" "+(i%2?"Y":"X")} type="number" step="any" value={v} onChange={e=>assign(values.map((n,j)=>i===j?e.target.value:n))}/></label>);
  async function bind(){
    if(!eligible||!mapping||!sourceRegionXY(sheet.region_xy)||!sourcePair||!worldPair||!unit)return;
    setBusy(true);setMessage("");
    try{
      const bytes=Uint8Array.from(atob(image.pngBase64),x=>x.charCodeAt(0));
      const info=inspectReferenceImageBytes(bytes);
      if(!info||info.mimeType!=="image/png"||info.width!==sheet.width||info.height!==sheet.height||image.sha256!==sheet.sha256||await sha(bytes)!==sheet.sha256)throw Error("Native crop bytes differ.");
      const raster=await compactReferencePng(bytes),rasterSha256=await sha(raster);
      const ref:ReferenceImage={id:crypto.randomUUID(),name:displayName??sheet.title_occurrences?.[0]?.raw_title??sheet.sheet_id,dataUrl:pngDataUrl(raster),mimeType:"image/png",pixelWidth:info.width,pixelHeight:info.height,origin:{x:0,y:0,z:0},width:1,height:1,plane:"top",opacity:.65,visible:true};
      const placed=placeDwgFloorRaster(ref,mapping,{sourceSha256:set.source_sha256,sheetId:sheet.sheet_id,pngSha256:sheet.sha256,rasterSha256,nativeReceiptSha256:sheet.native_receipt_sha256,level:level.trim(),elevationM:z,sourceUnits:String(set.source_units),nominalUnit:unit,sourceRegionXY:sheet.region_xy,sourceAnchors:sourcePair,worldAnchorsM:worldPair});
      if(!placed)throw Error("Two-point placement lies outside the supported reference range.");
      port.bind(placed);onBound?.();setMessage(t("Bound as a locked floor underlay. No model geometry changed.","已绑定锁定的楼层底图；模型几何未修改。"));
    }catch(e){setMessage(e instanceof Error?e.message:String(e));}finally{setBusy(false);}
  }
  if(!mapping)return <small>{t("No native pixel-to-source mapping is available.","此裁图无可用原生像素到源坐标映射。")}</small>;
  return <details><summary>{t("Bind this plan to a floor","将此平面绑定楼层")}</summary>
    <small>{t("Confirm the candidate as a plan. Pick corresponding source and project points; this is a nominal owner-specified mapping, not verified physical registration.","请确认此候选为平面图，指定对应源图/工程两点；这是用户指定的名义映射，并非已核实物理配准。")}</small>
    <label>{t("Floor label","楼层标签")}<input aria-label={t("Floor label","楼层标签")} value={level} onChange={e=>setLevel(e.target.value)} placeholder={sheet.level_candidates?.map(v=>v.raw_level_label).join(" / ")||t("e.g. L1","如 1F")}/></label>
    {!!sheet.level_candidates?.length&&<div>{sheet.level_candidates.map((r,i)=><button type="button" key={i} onClick={()=>setLevel(r.raw_level_label)}>{r.raw_level_label}</button>)}</div>}
    <label>{t("Floor elevation (m)","楼层标高（米）")}<input aria-label={t("Floor elevation (m)","楼层标高（米）")} type="number" step="any" value={elevation} onChange={e=>setElevation(e.target.value)}/></label>
    <label>{t("Declared / nominal source unit","源图声明 / 名义单位")}<select aria-label={t("Declared / nominal source unit","源图声明 / 名义单位")} disabled={!!declared} value={unit??""} onChange={e=>setUnit((e.target.value||undefined) as DrawingUnit|undefined)}><option value="">{t("Choose unit","选择单位")}</option>{Object.keys(rawUnitMetres).map(u=><option key={u}>{u}</option>)}</select></label>
    <small>{t("Pick source A then B on the native crop, or enter exact raw XY below.","在真实原生裁图依次点取源点A、B，或在下方输入准确原始XY。")}</small>
    <div style={{position:"relative"}}><img aria-label={t("Pick floor source anchors","拾取楼层源图锚点")} style={{width:"100%",display:"block",cursor:"crosshair"}} src={"data:image/png;base64,"+image.pngBase64} onClick={e=>{
      const r=e.currentTarget.getBoundingClientRect(),p:XY=[(e.clientX-r.left)/r.width*sheet.width,(e.clientY-r.top)/r.height*sheet.height],raw=sourcePixel(mapping,p);setSource(old=>old.map((v,i)=>i===mark*2?String(raw[0]):i===mark*2+1?String(raw[1]):v));setMark(1-mark);
    }}/>{[0,1].map(i=>source[i*2].trim()&&source[i*2+1].trim()?<span key={i} style={{position:"absolute",left:(mapping.pixel_offset_xy[0]+(Number(source[i*2])-mapping.source_origin_xy[0])*mapping.pixels_per_source_unit)/sheet.width*100+"%",top:(mapping.pixel_offset_xy[1]-(Number(source[i*2+1])-mapping.source_origin_xy[1])*mapping.pixels_per_source_unit)/sheet.height*100+"%",color:"#ffcf43",pointerEvents:"none",fontWeight:"bold"}}>{i?"B":"A"}</span>:null)}</div>
    <fieldset><legend>{t("Source raw coordinates","源图原始坐标")}</legend>{fields(source,setSource,"Source")}</fieldset>
    <fieldset><legend>{t("Shared project anchors, world XY (m)","共享工程锚点，世界 XY（米）")}</legend>{fields(world,setWorld,"World")}{port.latestTargets&&<button type="button" onClick={()=>setWorld(pairFields(port.latestTargets))}>{t("Reuse prior shared anchors","复用上一楼层共享锚点")}</button>}</fieldset>
    {fit&&<small>{t("Actual mapping scale (m / raw source unit)","实际映射比例（米 / 源图原始单位）")}: {fit.scale.toPrecision(6)} · {t("Rotation","旋转")}: {(fit.rotation*180/Math.PI).toFixed(3)}°{unit&&Math.abs(fit.scale/rawUnitMetres[unit]-1)>.01&&<strong> · {t("Anchor-derived scale differs from the nominal unit; explicitly confirm the anchor mapping.","锚点推导比例与名义单位不同；请确认采用锚点映射。")}</strong>}</small>}
    <button disabled={!eligible||busy} type="button" onClick={()=>void bind()}>{port.rows.some(r=>r.dwgFloorBinding?.level===level.trim()&&r.dwgFloorBinding?.sourceSha256===set.source_sha256&&r.dwgFloorBinding?.sheetId===sheet.sheet_id)?t("Replace floor underlay","替换该楼层底图"):t("Confirm floor underlay","确认楼层底图")}</button>
    {message&&<small role="status">{message}</small>}
  </details>;
}
export function NativeFloorUnderlayList({port,language,onShow}:{port:FloorUnderlayPort;language:AppLanguage;onShow?:()=>void}){
  const t=(en:string,cn:string)=>language==="zh-CN"?cn:en;
  const [message,setMessage]=useState("");
  if(!port.rows.length&&!port.canRedo)return null;
  const run=(action:()=>void)=>{try{action();setMessage("");}catch(e){setMessage(e instanceof Error?e.message:String(e));}};
  return <details open><summary>{t("Floor underlays","楼层底图")} ({port.rows.length})</summary>
    {port.rows.map(row=><article key={row.id}>
      <label><input type="checkbox" checked={row.visible} onChange={e=>run(()=>port.setVisible(row.id,e.target.checked))}/>{row.dwgFloorBinding!.level} · {row.name} · Z={row.origin.z}m</label>
      <label>{t("Opacity","不透明度")}<input type="range" min={0} max={1} step={.05} value={row.opacity} onChange={e=>run(()=>port.setOpacity(row.id,Number(e.target.value)))}/></label>
      <button type="button" onClick={()=>run(()=>{port.show(row.id);onShow?.();})}>{t("Focus floor underlay","定位楼层底图")}</button>
      <button type="button" onClick={()=>run(()=>port.unlock(row.id))}>{t("Unlock / position","解除锁定 / 定位")}</button>
      <button type="button" onClick={()=>run(()=>port.remove(row.id))}>{t("Remove","移除")}</button>
      <small>{row.dwgFloorBinding!.mappingState==="manual_modified"?t("Manually changed; confirmation pending","人工修改，待确认"):t("Owner-confirmed nominal mapping; locked","用户确认名义映射；锁定")}</small>
    </article>)}
    <button type="button" onClick={()=>run(port.hide)}>{t("Hide all","隐藏全部")}</button>
    <button type="button" disabled={!port.canUndo} onClick={()=>run(port.undo)}>{t("Undo underlay change","撤销底图变更")}</button>
    <button type="button" disabled={!port.canRedo} onClick={()=>run(port.redo)}>{t("Redo underlay change","重做底图变更")}</button>
    <small>{t("Separate reference history, not native geometry Undo.","独立参考历史，不是原生几何撤销。")}</small>{message&&<small role="alert">{message}</small>}
  </details>;
}
