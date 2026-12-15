import {useEffect,useMemo,useRef,useState,type MouseEvent} from "react";
import {LINES_PER_PAGE,SIZE,parseKnownPreviewLength,readCalibrationSource,topCalibrationView,
  type RawCadCalibrationEndpoint,type PreviewSource,type LengthBasis,
  type CalibrationDraftSummary,type StagePreviewCalibration,type PreviewCalibrationRequest} from "../cad/calibrationRawPreview";
import {formatMeasurement} from "../core/measurement";

const basisOptions=[["drawing-dimension","Drawing dimension"],["site-measurement","Site measurement"],
  ["verified-specification","Verified specification"]] as const;
const panel={padding:12,margin:"14px 0",border:"1px solid #aaa",display:"grid",gap:7} as const;

function PickLabel({label,point,zh}:{label:string;point:RawCadCalibrationEndpoint|null;zh:boolean}){
  return <div>{label}: {point ? <>{zh?"源记录":"Record"} #{point.entityPath[0]} · {point.endpoint===0?(zh?"起点":"Start"):(zh?"终点":"End")} · {zh?"原始":"raw"} WCS ({point.position.join(", ")})</> : zh?"未选取":"Not picked"}</div>;
}

type Adopted={request:PreviewCalibrationRequest;scale:number};
type PendingPreview={load:()=>Promise<PreviewSource>;onAdopt:(value:Adopted|null)=>void};

/** Shared standalone and pending-import preview. Never writes a document. */
export function CadCalibrationProof({stage,pending,zh=false}:{stage:StagePreviewCalibration;pending?:PendingPreview;zh?:boolean}){
  const t=(cn:string,en:string)=>zh?cn:en;
  const [file,setFile]=useState<PreviewSource|null>(null),[page,setPage]=useState(0);
  const token=useRef(0), svgRef=useRef<SVGSVGElement>(null);
  const changeAdoption=useRef(pending?.onAdopt);
  changeAdoption.current=pending?.onAdopt;
  const [a,setA]=useState<RawCadCalibrationEndpoint|null>(null),[b,setB]=useState<RawCadCalibrationEndpoint|null>(null);
  const [armed,setArmed]=useState<"A"|"B">("A");
  const [record,setRecord]=useState(""),[endpoint,setEndpoint]=useState<0|1>(0),[status,setStatus]=useState("");
  const [length,setLength]=useState(""),[reference,setReference]=useState("");
  const [basis,setBasis]=useState<LengthBasis>("drawing-dimension");
  const [confirmed,setConfirmed]=useState(false),[adopted,setAdopted]=useState<CalibrationDraftSummary|null>(null);
  const view=useMemo(()=>file ? topCalibrationView(file,page) : null,[file,page]);
  useEffect(()=>{
    if(pending) void open(pending.load);
    return ()=>{token.current++;};
  },[pending?.load]); // Reset only when the incoming file's loader changes.
  function revoke(){setConfirmed(false);setAdopted(null);changeAdoption.current?.(null);}
  async function open(load:(()=>Promise<PreviewSource>)|null){
    const loading=++token.current;
    setFile(null);setPage(0);setA(null);setB(null);setArmed("A");setRecord("");setEndpoint(0);
    setLength("");setReference("");setBasis("drawing-dimension");revoke();
    setStatus(load ? t("正在本机读取…","Reading locally…") : "");
    if(!load) return;
    try {
      const loaded=await load();
      if(token.current!==loading) return;
      setFile(loaded);
      setStatus(pending ? t("选取两个无歧义的水平直线原始端点。","Choose two unambiguous original horizontal LINE endpoints.")
        : "Choose two unambiguous endpoints from different horizontal LINE records.");
    } catch {
      if(token.current===loading) setStatus(t("此文件未能验证原始直线端点，未采用比例。","Cannot prove raw LINE endpoints with unknown units in this file. Nothing was adopted."));
    }
  }
  function pick(x:number,y:number){
    if(!view) return;
    const matrix=svgRef.current?.getScreenCTM();
    if(!matrix) return;
    const cssScale=Math.hypot(matrix.a,matrix.b);
    if(!(cssScale>0) || !Number.isFinite(cssScale)) return;
    const hit=view.pick(x,y,Math.min(25,9/cssScale));
    if(!hit.ok){
      setStatus(hit.reason==="ambiguity" ? t("端点在俯视图中过近或重叠，无法确定。","Ambiguous pick: endpoints are too close or overlap in Top view.")
        : hit.reason==="off-page" ? t("此端点未显示在当前页。","This endpoint is not displayed on the current page.")
          : t("此处没有原始端点。","No original endpoint at this pick."));
      return;
    }
    const other=armed==="A" ? b : a;
    if(other?.entityPath[0]===hit.endpoint.entityPath[0] && (!pending || other.endpoint===hit.endpoint.endpoint)){
      setStatus(pending ? t("A 和 B 必须是不同的端点。","Choose two different endpoints.")
        : "Choose endpoints from two different LINE records.");return;
    }
    if(other && other.position[2]!==hit.endpoint.position[2]){
      setStatus(t("俯视校准的两个端点必须处于同一原图标高。","Both endpoints must share a source elevation for this Top proof."));return;
    }
    revoke();
    if(armed==="A"){setA(hit.endpoint);setArmed("B");}
    else setB(hit.endpoint);
    setStatus(`${t("已选取","Picked")} ${armed}: ${t("源记录","record")} #${hit.endpoint.entityPath[0]}, ${hit.endpoint.endpoint===0?t("起点","Start"):t("终点","End")}.`);
  }
  function pointer(event:MouseEvent<SVGSVGElement>){
    const matrix=event.currentTarget.getScreenCTM();
    if(!matrix) return;
    const pos=new DOMPoint(event.clientX,event.clientY).matrixTransform(matrix.inverse());
    pick(pos.x,pos.y);
  }
  function keyboard(){
    if(!view || !/^\d+$/.test(record.trim())) return;
    const line=view.lines.find(item=>item.record===Number(record));
    if(!line){setStatus(t("当前预览页没有该直线记录。","That LINE record is not on this preview page."));return;}
    pick(...view.project(endpoint===0 ? line.start : line.end));
  }
  const known=parseKnownPreviewLength(length);
  const request:PreviewCalibrationRequest|null=file && a && b && known && confirmed ? {
    source:file.source,endpoints:[a,b],known:{...known,confirmedByUser:true,basis,reference},
    mode:{kind:"preserve-source-origin"},
  } : null;
  const draft=request ? stage(request) : null;
  const path=view?.lines.map(line=>`M${view.project(line.start).join(",")}L${view.project(line.end).join(",")}`).join("");
  const marks=view && [a,b].map((point,i)=>{
    if(!point || !view.lines.some(l=>l.record===point.entityPath[0])) return null;
    const [cx,cy]=view.project(point.position);
    return <circle key={i} cx={cx} cy={cy} r={6} fill={i===0?"#b0324a":"#286f94"} pointerEvents="none"/>;
  });
  return <section style={{fontFamily:"system-ui",maxWidth:920,margin:"auto",padding:18}} aria-label={pending ? t("两点比例校准","Two-point scale calibration") : undefined}>
    {!pending && <>
      <h1>Pending CAD import · calibration proof</h1>
      <p>This isolated Top preview never imports geometry, resizes an existing model, or authorizes TOMO AI.</p>
      <label>Choose unitless DXF <input type="file" accept=".dxf" onChange={e=>{
        const f=e.target.files?.[0]; void open(f?()=>readCalibrationSource(f):null);
      }}/></label>
    </>}
    {pending && <p>{t("比例仅用于待导入的几何；采用后仍需点击导入。原点保留，现有模型不变，也不授权 TOMO AI。",
      "This scale only applies to incoming geometry. Adopt it, then click Import. It preserves the source origin, leaves your model unchanged, and does not authorize TOMO AI.")}</p>}
    <p role="status">{status}</p>
    {file && view && <>
      <p>{file.name} · {t("仅显示原始 WCS 坐标。缩放视图不等于校准。","Original WCS coordinates only. View fit is not a unit or calibration.")}</p>
      <svg ref={svgRef} viewBox={`0 0 ${SIZE.width} ${SIZE.height}`} style={{display:"block",width:"100%",
        aspectRatio:`${SIZE.width}/${SIZE.height}`,background:"#eef2f4"}} role="img"
        aria-label={t("未缩放的俯视预览","Unscaled Top preview")} onClick={pointer}>
        <path d={path} fill="none" stroke="#182a34" strokeWidth={1.4}/>{marks}
      </svg>
      <div><button disabled={page===0} onClick={()=>setPage(page-1)}>{t("上一页","Previous preview page")}</button>
        {" "}{view.lines.length} / {file.lines.length} {t("可选直线","eligible LINEs displayed")}{" "}
        <button disabled={(page+1)*LINES_PER_PAGE>=file.lines.length} onClick={()=>setPage(page+1)}>{t("下一页","Next preview page")}</button>
      </div>
      <div style={panel}>
        <div>{t("目标端点","Target point")} <button onClick={()=>setArmed("A")} aria-pressed={armed==="A"}>{t("选取 A","Pick A")}</button>
          {" "}<button onClick={()=>setArmed("B")} aria-pressed={armed==="B"}>{t("选取 B","Pick B")}</button></div>
        <div>{t("点击可见端点，或使用键盘指定记录。","Click a visible endpoint or use the keyboard.")} #{view.lines[0]!.record}–#{view.lines[view.lines.length-1]?.record}</div>
        <div><label>{t("原始记录编号","Raw record number")} <input inputMode="numeric" value={record} onChange={e=>setRecord(e.target.value)}/></label>
          {" "}<label>{t("端点","Endpoint")} <select value={endpoint} onChange={e=>setEndpoint(e.target.value==="1"?1:0)}>
            <option value="0">{t("起点","Start")}</option><option value="1">{t("终点","End")}</option>
          </select></label>{" "}<button onClick={keyboard}>{t("选取指定端点","Pick named endpoint")}</button></div>
        <PickLabel label="A" point={a} zh={zh}/><PickLabel label="B" point={b} zh={zh}/>
      </div>
      <div style={panel}>
        <label>{t("已知实际长度（须附单位）","Known real length (unit required)")} <input placeholder="6000 mm" value={length}
          onChange={e=>{setLength(e.target.value);revoke();}}/></label>
        <label>{t("长度依据","Evidence source")} <select value={basis} onChange={e=>{setBasis(e.target.value as LengthBasis);revoke();}}>
          {basisOptions.map(([value,label],i)=><option key={value} value={value}>{zh?["图纸尺寸","现场实测","核实的规格"][i]:label}</option>)}
        </select></label>
        <label>{t("依据备注","Evidence reference")} <input maxLength={256} value={reference} onChange={e=>{setReference(e.target.value);revoke();}}/></label>
        <label><input type="checkbox" checked={confirmed} disabled={!a||!b||!known||!reference.trim()}
          onChange={e=>{revoke();setConfirmed(e.target.checked);}}/> {t("我已核实这两个端点之间的实际长度。","I verified this real length between these two endpoints.")}</label>
        {draft?.ok ? <div role="group" aria-label={t("校准核对","Calibration review")}>
          {t("原始跨度","Raw span")} {draft.evidence.rawLength} · {formatMeasurement(draft.evidence.knownMetres,1)} {t("已知长度","known length")} ·
          {" "}{formatMeasurement(draft.metresPerRawUnit,1)}{t("/原始单位，保留原点。","/raw unit · preserve source origin.")}
        </div> : draft ? <div>{t("未能校准，请核对端点与长度。","Calibration refused. Check the endpoints and known length.")}</div> : null}
        <button disabled={!draft?.ok||!!adopted} onClick={()=>{
          if(draft?.ok && request){setAdopted(draft.evidence);changeAdoption.current?.({request,scale:draft.metresPerRawUnit});}
        }}>{pending ? t("采用比例（仅草稿）","Adopt scale in draft") : "Adopt in pending draft"}</button>
        {adopted && <div role="status">{t("比例已用于此文件的导入草稿，尚未导入或修改任何几何。",
          "Draft adopted for this file only. No geometry imported or modified.")}</div>}
      </div>
    </>}
  </section>;
}
