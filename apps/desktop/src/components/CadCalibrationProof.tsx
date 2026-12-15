import {useEffect,useMemo,useRef,useState,type MouseEvent} from "react";
import {LINES_PER_PAGE,SIZE,parseKnownPreviewLength,readCalibrationSource,topCalibrationView,
  type RawCadCalibrationEndpoint,type PreviewSource,type LengthBasis,
  type CalibrationDraftSummary,type StagePreviewCalibration} from "../cad/calibrationRawPreview";
import {formatMeasurement} from "../core/measurement";

const basisOptions=[["drawing-dimension","Drawing dimension"],["site-measurement","Site measurement"],
  ["verified-specification","Verified specification"]] as const;
const panel={padding:12,margin:"14px 0",border:"1px solid #aaa",display:"grid",gap:7} as const;

function PickLabel({label,point}:{label:string;point:RawCadCalibrationEndpoint|null}){
  return <div>{label}: {point ? <>Record #{point.entityPath[0]} · {point.endpoint===0?"Start":"End"} · raw WCS ({point.position.join(", ")})</> : "Not picked"}</div>;
}

/** Proof UI only. No document writer, main App, converter or provider. */
export function CadCalibrationProof({stage}:{stage:StagePreviewCalibration}){
  const [file,setFile]=useState<PreviewSource|null>(null),[page,setPage]=useState(0);
  const token=useRef(0);
  const [a,setA]=useState<RawCadCalibrationEndpoint|null>(null),[b,setB]=useState<RawCadCalibrationEndpoint|null>(null);
  const [armed,setArmed]=useState<"A"|"B">("A");
  const [record,setRecord]=useState(""),[endpoint,setEndpoint]=useState<0|1>(0),[status,setStatus]=useState("");
  const [length,setLength]=useState(""),[reference,setReference]=useState("");
  const [basis,setBasis]=useState<LengthBasis>("drawing-dimension");
  const [confirmed,setConfirmed]=useState(false),[adopted,setAdopted]=useState<CalibrationDraftSummary|null>(null);
  const view=useMemo(()=>file ? topCalibrationView(file,page) : null,[file,page]);
  useEffect(()=>()=>{token.current++;},[]);
  function revoke(){setConfirmed(false);setAdopted(null);}
  async function open(next:File|null){
    const loading=++token.current;
    setFile(null);setPage(0);setA(null);setB(null);setArmed("A");setRecord("");setEndpoint(0);
    setLength("");setReference("");setBasis("drawing-dimension");revoke();
    setStatus(next ? "Reading locally…" : "");
    if(!next) return;
    try {
      const loaded=await readCalibrationSource(next);
      if(token.current!==loading) return;
      setFile(loaded);setStatus("Choose two unambiguous endpoints from different horizontal LINE records.");
    } catch {
      if(token.current===loading) setStatus("Cannot prove raw LINE endpoints with unknown units in this file. Nothing was adopted.");
    }
  }
  function pick(x:number,y:number){
    if(!view) return;
    const hit=view.pick(x,y);
    if(!hit.ok){
      setStatus(hit.reason==="ambiguity" ? "Ambiguous pick: endpoints are too close or overlap in Top view."
        : hit.reason==="off-page" ? "This endpoint is not displayed on the current page." : "No original endpoint at this pick.");
      return;
    }
    const other=armed==="A" ? b : a;
    if(other?.entityPath[0]===hit.endpoint.entityPath[0]){
      setStatus("Choose endpoints from two different LINE records.");return;
    }
    if(other && other.position[2]!==hit.endpoint.position[2]){
      setStatus("Both endpoints must share a source elevation for this Top proof.");return;
    }
    revoke();
    if(armed==="A"){setA(hit.endpoint);setArmed("B");}
    else setB(hit.endpoint);
    setStatus(`Picked ${armed}: record #${hit.endpoint.entityPath[0]}, ${hit.endpoint.endpoint===0?"Start":"End"}.`);
  }
  function pointer(event:MouseEvent<SVGSVGElement>){
    const r=event.currentTarget.getBoundingClientRect();
    pick((event.clientX-r.left)*SIZE.width/r.width,(event.clientY-r.top)*SIZE.height/r.height);
  }
  function keyboard(){
    if(!view || !/^\d+$/.test(record.trim())) return;
    const line=view.lines.find(item=>item.record===Number(record));
    if(!line){setStatus("That LINE record is not on this preview page.");return;}
    pick(...view.project(endpoint===0 ? line.start : line.end));
  }
  const known=parseKnownPreviewLength(length);
  const draft=file && a && b && known && confirmed ? stage({
    source:file.source,endpoints:[a,b],known:{...known,confirmedByUser:true,basis,reference},
    mode:{kind:"preserve-source-origin"},
  }) : null;
  const path=view?.lines.map(line=>`M${view.project(line.start).join(",")}L${view.project(line.end).join(",")}`).join("");
  const marks=view && [a,b].map((point,i)=>{
    if(!point || !view.lines.some(l=>l.record===point.entityPath[0])) return null;
    const [cx,cy]=view.project(point.position);
    return <circle key={i} cx={cx} cy={cy} r={6} fill={i===0?"#b0324a":"#286f94"} pointerEvents="none"/>;
  });
  return <main style={{fontFamily:"system-ui",maxWidth:920,margin:"auto",padding:18}}>
    <h1>Pending CAD import · calibration proof</h1>
    <p>This isolated Top preview never imports geometry, resizes an existing model, or authorizes TOMO AI.</p>
    <label>Choose unitless DXF <input type="file" accept=".dxf" onChange={e=>void open(e.target.files?.[0]??null)}/></label>
    <p role="status">{status}</p>
    {file && view && <>
      <p>{file.name} · Original WCS coordinates only. View fit is not a unit or calibration.</p>
      <svg viewBox={`0 0 ${SIZE.width} ${SIZE.height}`} style={{display:"block",width:"100%",
        aspectRatio:`${SIZE.width}/${SIZE.height}`,background:"#eef2f4"}} role="img"
        aria-label="Unscaled Top preview" onClick={pointer}>
        <path d={path} fill="none" stroke="#182a34" strokeWidth={1.4}/>{marks}
      </svg>
      <div><button disabled={page===0} onClick={()=>setPage(page-1)}>Previous preview page</button>
        {" "}{view.lines.length} displayed / {file.lines.length} eligible LINEs{" "}
        <button disabled={(page+1)*LINES_PER_PAGE>=file.lines.length} onClick={()=>setPage(page+1)}>Next preview page</button>
      </div>
      <div style={panel}>
        <div>Target point <button onClick={()=>setArmed("A")} aria-pressed={armed==="A"}>Pick A</button>
          {" "}<button onClick={()=>setArmed("B")} aria-pressed={armed==="B"}>Pick B</button></div>
        <div>Click a visible endpoint or use the keyboard. Records #{view.lines[0]!.record}–#{view.lines[view.lines.length-1]?.record} on this page.</div>
        <div><label>Raw record number <input inputMode="numeric" value={record} onChange={e=>setRecord(e.target.value)}/></label>
          {" "}<label>Endpoint <select value={endpoint} onChange={e=>setEndpoint(e.target.value==="1"?1:0)}>
            <option value="0">Start</option><option value="1">End</option>
          </select></label>{" "}<button onClick={keyboard}>Pick named endpoint</button></div>
        <PickLabel label="A" point={a}/><PickLabel label="B" point={b}/>
      </div>
      <div style={panel}>
        <label>Known real length (unit required) <input placeholder="6000 mm" value={length}
          onChange={e=>{setLength(e.target.value);revoke();}}/></label>
        <label>Evidence source <select value={basis} onChange={e=>{setBasis(e.target.value as LengthBasis);revoke();}}>
          {basisOptions.map(([value,label])=><option key={value} value={value}>{label}</option>)}
        </select></label>
        <label>Evidence reference <input maxLength={256} value={reference} onChange={e=>{setReference(e.target.value);revoke();}}/></label>
        <label><input type="checkbox" checked={confirmed} disabled={!a||!b||!known||!reference.trim()}
          onChange={e=>{setConfirmed(e.target.checked);setAdopted(null);}}/> I verified this real length between these two endpoints.</label>
        {draft?.ok ? <div role="group" aria-label="Calibration review">
          Raw span {draft.evidence.rawLength} · {formatMeasurement(draft.evidence.knownMetres,1)} known length ·
          {" "}{formatMeasurement(draft.metresPerRawUnit,1)}/raw unit · preserve source origin.
        </div> : draft ? <div>Calibration refused: {draft.reason}. No draft adopted.</div> : null}
        <button disabled={!draft?.ok||!!adopted} onClick={()=>{if(draft?.ok) setAdopted(draft.evidence);}}>Adopt in pending draft</button>
        {adopted && <div role="status">Draft adopted for this file only. No geometry imported or modified.</div>}
      </div>
    </>}
  </main>;
}
