import {useEffect,useMemo,useRef,useState,type KeyboardEvent,type MouseEvent} from "react";
import {parseKnownPreviewLength,type LengthBasis} from "../cad/calibrationRawPreview";
import type {MixedCadWorkerSession} from "../cad/mixedCadWorkerClient";
import type {MixedCadEligibility,MixedCadPick,MixedCadReviewReceipt,MixedCadView} from "../cad/mixedCadWorkerProtocol";
import {MixedCadContourReviewControl} from "./MixedCadContourReviewControl";
const contourPreviewEnabled=import.meta.env.VITE_TOMO_MIXED_CONTOUR_PREVIEW==="1";

type XY=readonly [number,number];
type View=MixedCadView;
export type MixedCadUiSummary=Extract<MixedCadEligibility,{eligible:true}>["summary"];
export type MixedCadUiReview=MixedCadReviewReceipt;
type Selected=Readonly<{witness:string;view:View;marker:XY}>;

const format=(n:number)=>Number(n.toPrecision(8));
const basisOptions=[
  ["drawing-dimension","图纸尺寸","Drawing dimension"],
  ["site-measurement","现场实测","Site measurement"],
  ["verified-specification","核实的规格","Verified specification"],
] as const;

export function MixedCadCalibrationPanel({session,summary,zh,onDraft}:{
  session:MixedCadWorkerSession;summary:MixedCadUiSummary;zh:boolean;onDraft:(review:MixedCadUiReview|null)=>void;
}){
  const t=(cn:string,en:string)=>zh?cn:en;
  const targetRef=useRef<SVGSVGElement>(null), visibleView=useRef<View|null>(null);
  const version=useRef(0), pendingPick=useRef(0), publish=useRef(onDraft);
  publish.current=onDraft;
  const [size,setSize]=useState<[number,number]>([0,0]),[page,setPage]=useState(0);
  const [geometry,setGeometry]=useState<{view:View;path:string;count:number}|null>(null);
  const [cursor,setCursor]=useState<XY|null>(null),[status,setStatus]=useState("");
  const [which,setWhich]=useState<"A"|"B">("A"),[a,setA]=useState<Selected|null>(null),[b,setB]=useState<Selected|null>(null);
  const [slotNumber,setSlotNumber]=useState("1"),[slotEnd,setSlotEnd]=useState<0|1>(0);
  const [length,setLength]=useState(""),[reference,setReference]=useState(""),[basis,setBasis]=useState<LengthBasis>("drawing-dimension");
  const [confirmed,setConfirmed]=useState(false),[review,setReview]=useState<MixedCadUiReview|null>(null);
  const [reviewing,setReviewing]=useState(false),[isAdopted,setIsAdopted]=useState(false);
  const view=useMemo<View>(()=>({page,width:size[0],height:size[1]}),[page,size]);
  const slots=[a,b] as const;
  const known=parseKnownPreviewLength(length);
  function revoke(){
    version.current++;
    session.invalidateDraft();
    setReview(null);setReviewing(false);setIsAdopted(false);
    publish.current(null);
  }
  function resetVerification(){revoke();setConfirmed(false);}
  useEffect(()=>()=>{
    version.current++;
    pendingPick.current++;
    visibleView.current=null;
    session.invalidateDraft();
  },[session]);

  useEffect(()=>{
    const el=targetRef.current;
    if(!el) return;
    const observer=new ResizeObserver(()=>{
      const bounds=el.getBoundingClientRect();
      const width=Math.round(bounds.width),height=Math.round(bounds.height);
      setSize(prev=>prev[0]===width && prev[1]===height ? prev : [width,height]);
    });
    observer.observe(el);
    return ()=>observer.disconnect();
  },[]);

  useEffect(()=>{
    if(!view.width || !view.height) return;
    let alive=true;
    visibleView.current=null;
    setCursor(null);
    session.preview(view).then(result=>{
      if(!alive) return;
      const path=result.segments.map(({a,b})=>`M${a[0]} ${a[1]}L${b[0]} ${b[1]}`).join("");
      visibleView.current=view;
      setGeometry({view,path,count:result.segments.length});
    }).catch(()=>{if(alive) setStatus(t("无法载入此预览。没有采用比例。","Unable to load this preview. No scale was adopted."));});
    return ()=>{alive=false;visibleView.current=null;pendingPick.current++;};
  },[session,view,zh]);

  async function choose(request:()=>Promise<MixedCadPick>){
    if(visibleView.current!==view || geometry?.view!==view) return;
    const call=++pendingPick.current;
    const target=which;
    resetVerification();
    try {
      const hit=await request();
      if(call!==pendingPick.current || visibleView.current!==view) return;
      if(!hit.ok){
        setStatus(/ambigu/i.test(hit.reason)
          ? t("端点过近或重叠，无法确定。","Endpoints overlap or are too close to identify.")
          : t("未选中可见的原始直线端点。","No visible original LINE endpoint at this pick."));
        return;
      }
      const chosen={witness:hit.witness,view,marker:hit.marker};
      if(target==="A"){setA(chosen);setWhich("B");}else setB(chosen);
      setStatus(zh?`已选 ${target}：原始直线 ${hit.slot+1} 的${hit.end===0?"起点":"终点"}。`
        :`Picked ${target}: original LINE ${hit.slot+1} ${hit.end===0?"start":"end"}.`);
    } catch {if(call===pendingPick.current)setStatus(t("源文件预览已失效。","The source preview is no longer current."));}
  }

  function pointer(event:MouseEvent<SVGSVGElement>){
    const box=event.currentTarget.getBoundingClientRect();
    if(box.width>0 && box.height>0){
      const x=(event.clientX-box.left)*view.width/box.width,y=(event.clientY-box.top)*view.height/box.height;
      void choose(()=>session.pick(view,x,y));
    }
  }
  function key(event:KeyboardEvent<SVGSVGElement>){
    const delta:Record<string,XY>={ArrowUp:[0,-1],ArrowDown:[0,1],ArrowLeft:[-1,0],ArrowRight:[1,0]};
    const center:XY=cursor??[view.width/2,view.height/2];
    if(event.key==="Enter" || event.key===" "){
      event.stopPropagation();event.preventDefault();void choose(()=>session.pick(view,center[0],center[1]));return;
    }
    const d=delta[event.key];
    if(!d) return;
    event.stopPropagation();event.preventDefault();
    const k=event.shiftKey?10:1;
    setCursor([Math.max(0,Math.min(view.width,center[0]+d[0]*k)),
      Math.max(0,Math.min(view.height,center[1]+d[1]*k))]);
  }
  function namedPick(){
    const row=Number(slotNumber);
    if(!/^\d+$/.test(slotNumber) || !Number.isSafeInteger(row) || row<=0 ||
      !geometry || geometry.view!==view || row>geometry.count){
      setStatus(t("该直线不在当前预览页。","That LINE is not on the current preview page."));
      return;
    }
    void choose(()=>session.pickNamed(view,row-1,slotEnd));
  }
  async function stage(){
    if(!a||!b||!known||!confirmed||!reference.trim()||reviewing) return;
    revoke();
    const claim=version.current;
    setReviewing(true);
    try{
      const answer=await session.review({witnesses:[a.witness,b.witness],
        known:{...known,confirmedByUser:true,reference,basis},layerKeys:summary.layers.map(l=>l.key)});
      if(claim!==version.current) return;
      setReview(answer);setStatus("");
    }catch{
      if(claim===version.current) setStatus(t("未能核验两点与实际距离。请选不同、同标高的原始直线端点并核对输入。",
        "Could not verify the two endpoints and length. Choose distinct original LINE endpoints at the same elevation and check the entered length."));
    }finally{
      if(claim===version.current) setReviewing(false);
    }
  }

  return <section style={{display:"grid",gap:10,margin:"12px 20px",fontSize:13}} aria-label={t("混合 DXF 比例校准","Mixed DXF scale calibration")}>
    <p>{t("只从直线取点。经核验的圆弧和文字一并等比导入，不作为校准依据。",
      "Only LINE endpoints can be picked. Verified ARC and TEXT records receive the same scale, but do not serve as length evidence.")}</p>
    <p role="status">{summary.counts.LINE} LINE · {summary.counts.ARC} ARC · {summary.counts.TEXT} TEXT</p>
    <svg ref={targetRef} viewBox={`0 0 ${view.width||1} ${view.height||1}`} tabIndex={0} onKeyDown={key}
      aria-label={t("混合 DXF 原始端点俯视预览","Mixed DXF Top endpoint preview")} role="img"
      style={{display:"block",width:"100%",height:280,background:"#eef2f4",touchAction:"none"}} onClick={pointer}>
      {geometry?.view===view && <path d={geometry.path} stroke="#182a34" fill="none" strokeWidth={1.4}/>}
      {slots.map((slot,i)=>slot?.view.page===view.page && slot.view.width===view.width && slot.view.height===view.height && <circle key={i} cx={slot.marker[0]} cy={slot.marker[1]} r={5}
        fill={i===0?"#b0324a":"#286f94"} pointerEvents="none"/>)}
      {cursor && <circle cx={cursor[0]} cy={cursor[1]} r={7} fill="none" stroke="#182a34" pointerEvents="none"/>}
    </svg>
    <div>{t("点击可见端点，或聚焦预览后用方向键移动、回车选取（Shift 加速）。",
      "Click a visible endpoint, or focus the preview, move with the arrow keys, and press Enter to pick (Shift moves faster).")}</div>
    {summary.pageCount>1 && <div>
      <button type="button" onClick={()=>setPage(page-1)} disabled={page===0}>{t("上一页","Previous page")}</button>
      {" "}{page+1} / {summary.pageCount}{" "}
      <button type="button" onClick={()=>setPage(page+1)} disabled={page+1===summary.pageCount}>{t("下一页","Next page")}</button>
    </div>}
    <div><button type="button" aria-pressed={which==="A"} onClick={()=>{pendingPick.current++;setWhich("A");}}>{t("选取 A","Pick A")}</button>
      {" "}<button type="button" aria-pressed={which==="B"} onClick={()=>{pendingPick.current++;setWhich("B");}}>{t("选取 B","Pick B")}</button>
      {" · "}A: {a?t("已选","picked"):t("未选","not picked")} · B: {b?t("已选","picked"):t("未选","not picked")}</div>
    <div>
      <label>{t("当前页上的直线编号","LINE number on current page")} <input inputMode="numeric" value={slotNumber}
        onChange={e=>setSlotNumber(e.target.value)}/></label>{" "}
      <label>{t("端点","Endpoint")} <select value={slotEnd} onChange={e=>setSlotEnd(e.target.value==="1"?1:0)}>
        <option value="0">{t("起点","Start")}</option><option value="1">{t("终点","End")}</option>
      </select></label>{" "}
      <button type="button" onClick={namedPick}>{t("选取指定端点","Pick named endpoint")}</button>
    </div>
    <div role="status">{status}</div>
    <label>{t("已知实际长度（须附单位）","Known real length (unit required)")} <input placeholder="6000 mm" value={length}
      onChange={e=>{resetVerification();setLength(e.target.value);}}/></label>
    <label>{t("长度依据","Evidence source")} <select value={basis} onChange={e=>{resetVerification();setBasis(e.target.value as LengthBasis);}}>
      {basisOptions.map(([value,cn,en])=><option key={value} value={value}>{t(cn,en)}</option>)}</select></label>
    <label>{t("依据备注","Evidence reference")} <input maxLength={256} value={reference}
      onChange={e=>{resetVerification();setReference(e.target.value);}}/></label>
    <label><input type="checkbox" checked={confirmed} disabled={!a||!b||!known||!reference.trim()}
      onChange={e=>{revoke();setConfirmed(e.target.checked);}}/> {t("我已核实这两个端点之间的实际长度。",
        "I verified this real length between these two endpoints.")}</label>
    <button type="button" onClick={()=>void stage()} disabled={!confirmed||reviewing||!!review}>
      {t("核验比例和导入清单","Review scale and import inventory")}
    </button>
    {review && <div role="group" aria-label={t("混合校准评审","Mixed calibration review")}>
      {t("原始跨度","Raw span")} {format(review.rawLength)} · {format(review.knownMetres)} m ·
      {" "}{format(review.metresPerRawUnit)} {t("m/原始单位 · 保留原点。","m/raw unit · preserve source origin.")}<br/>
      {review.counts.LINE} LINE · {review.counts.ARC} ARC · {review.counts.TEXT} TEXT
    </div>}
    {contourPreviewEnabled && review && <MixedCadContourReviewControl key={review.receipt} session={session}
      reviewReceipt={review.receipt} zh={zh}/>}
    <button type="button" disabled={!review||isAdopted} onClick={()=>{
      if(review){setIsAdopted(true);publish.current(review);}
    }}>{t("采用比例（仅草稿）","Adopt scale in draft")}</button>
    {isAdopted && <p role="status">{t("比例仅进入草稿。确认导入前，工程没有改变。","Scale adopted in the draft only. The document is unchanged until Import.")}</p>}
  </section>;
}
