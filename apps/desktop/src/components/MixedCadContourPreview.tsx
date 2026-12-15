import {useState} from "react";
import {mixedContourViewBox,type MixedContourVisual} from "../cad/mixedContourPresentation";
import type {MixedContourPreviewSnapshot} from "../cad/mixedContourPreviewLease";
import type {MixedContourBlockReason} from "../cad/mixedCadContourEvidence";
import "./mixedCadContourPreview.css";

type Props=Readonly<{
  snapshot:MixedContourPreviewSnapshot|null;
  onChoose:(id:string|null)=>void;
  zh?:boolean;
}>;
const num=(x:number)=>Number(x.toPrecision(8)).toString();
const reasons:Record<MixedContourBlockReason,readonly [string,string]>={
  "open-or-branched":["Open, branched or duplicate boundary","边界未闭合、有分支或重复"],
  "scope-boundary":["Matching ends are on different layers or elevations","端点所在图层或标高不同"],
  "contact-or-uncertain":["Touching, crossing or not numerically separable","边界相触、相交或无法确定分离"],
  "unrepresentable-geometry":["Geometry is outside this numeric precision range","几何超出本次核验的数值范围"],
  "nested-island":["Nested island outside this preview","试点暂不支持内孔中的岛屿"],
  "scope-budget":["Too many edges or rings in this scope","本层轮廓超过边数或环数上限"],
};

function SelectedContour({visual,zh}:{visual:MixedContourVisual;zh:boolean}){
  const [zoom,setZoom]=useState(1);
  const t=(en:string,cn:string)=>zh?cn:en;
  const box=mixedContourViewBox(visual.bounds,zoom);
  return <div className="cad-contour-reading__selected">
    <div className="cad-contour-reading__metric">
      <span>{t("Plane Z","图纸标高")} {num(visual.elevationMetres)} m</span>
      <span>{t("Net geometric area","几何净面积")} {num(visual.netAreaSquareMetres)} m²</span>
      <span>{visual.holeCount} {t(visual.holeCount===1?"inner loop":"inner loops","个内环")}</span>
    </div>
    <div className="cad-contour-reading__tools" role="group" aria-label={t("Preview zoom","预览缩放")}>
      <button type="button" disabled={zoom<=1} aria-label={t("Zoom out preview","缩小预览")}
        onClick={()=>setZoom(Math.max(1,zoom/2))}>−</button>
      <output aria-label={t("Current preview zoom","当前预览倍率")}>{zoom}×</output>
      <button type="button" disabled={zoom>=16} aria-label={t("Zoom in preview","放大预览")}
        onClick={()=>setZoom(Math.min(16,zoom*2))}>+</button>
      <button type="button" disabled={zoom===1} onClick={()=>setZoom(1)}>{t("Fit","适配")}</button>
    </div>
    <div className="cad-contour-reading__graphic">
      <svg role="img" aria-label={t("Read-only Top contour preview","只读俯视轮廓预览")} focusable="false"
        viewBox={box} preserveAspectRatio="xMidYMid meet">
        <path d={visual.outlinePath} vectorEffect="non-scaling-stroke" fillRule="evenodd"/>
      </svg>
    </div>
    <details><summary>{t("Original DXF records","DXF 原记录")}</summary>
      <span>{visual.records.map(id=>`#${id}`).join(", ")}</span>
    </details>
  </div>;
}

/** Independent read-only leaf. Host must present lease.read(), never a
 * cached/archived contour or an ordinary document selection. */
export function MixedCadContourPreview({snapshot,onChoose,zh=false}:Props){
  if(!snapshot) return null;
  const {presentation,selected,generation}=snapshot;
  const t=(en:string,cn:string)=>zh?cn:en;
  const {calibration,options,blocked,noteCount,unavailableReason}=presentation;
  const unavailable=unavailableReason==="drawing-budget"?t("Drawing exceeds the preview budget.","图纸超出预览范围上限。"):
    unavailableReason==="calibration"?t("A live verified calibration is required.","需要当前有效的核验校准。"):
    t("The original inventory could not be verified.","无法核对原始图元清单。");
  return <section className="cad-contour-reading" aria-label={t("Calibrated contours, read-only","已校准轮廓，只读")}>
    <h3>{t("Calibrated contours","已校准轮廓")}</h3>
    <p>{t("Read-only Top preview. No model or height is inferred.","只读俯视预览。不推断模型或高度。")}</p>
    <p>{t("User-verified length","用户核验长度")}:
      {" "}{num(calibration.rawLength)} {t("raw units","原始单位")} = {num(calibration.knownMetres)} m</p>
    {noteCount>0&&<p>{noteCount} {t("drawing notes not used as evidence or instructions.","条图纸文字不作几何证据或指令。")}</p>}
    {unavailableReason ? <p role="status">{unavailable}</p> : options.length>0 ?
      <label className="cad-contour-reading__picker">{t("Contour to read","选择要查看的轮廓")}
        <select aria-label={t("Contour to read","选择要查看的轮廓")} value={selected?.id??""}
          onChange={e=>onChoose(e.currentTarget.value||null)}>
          <option value="">{t("Choose a candidate","请选择候选")}</option>
          {options.map((candidate,i)=><option key={candidate.id} value={candidate.id}>
            {i+1}. {candidate.layer} · Z {num(candidate.elevationMetres)} m · {num(candidate.netAreaSquareMetres)} m²
          </option>)}
        </select>
      </label> : <p role="status">{t("No certified contour in this review.","本次未核对出合格轮廓。")}</p>}
    {selected&&<SelectedContour key={`${generation}:${selected.id}`} visual={selected} zh={zh}/>}
    {blocked.length>0&&<details><summary>{t("Scopes not shown","未显示的范围")} ({blocked.length})</summary>
      <ul>{blocked.map((row,i)=><li key={i}>{row.layer} · {reasons[row.reason][zh?1:0]}</li>)}</ul>
    </details>}
  </section>;
}
