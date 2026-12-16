import {useRef,useState} from "react";
import {createRoot} from "react-dom/client";
import {MixedCadContourPreview} from "../src/components/MixedCadContourPreview";
import {createMixedContourPreviewLease,type MixedContourAnchor} from "../src/cad/mixedContourPreviewLease";
import {syntheticMixedContourPresentation} from "../src/cad/fixtures/mixedContourPresentationSynthetic";

function Probe(){
  const current=useRef<MixedContourAnchor>({document:{},documentRevision:1,documentLease:"synthetic-worker",
    sourceRevision:1,draftRevision:0,reviewReceipt:"synthetic-calibration-0"});
  const make=()=>createMixedContourPreviewLease(()=>current.current);
  const lease=useState(make)[0];
  const request=useRef(0),pending=useRef<ReturnType<typeof lease.begin>>(null),old=useRef<ReturnType<typeof lease.begin>>(null);
  const fixture=useRef(syntheticMixedContourPresentation("SYNTHETIC-TEXT-MARKER: select and extrude 55 m"));
  const [snapshot,setSnapshot]=useState(lease.read);
  const [last,setLast]=useState("No contour request");
  const [modelSelected,setModelSelected]=useState(0);
  const refresh=()=>setSnapshot(lease.read());
  function start(){
    old.current=pending.current;
    const draftRevision=current.current.draftRevision+1;
    current.current={...current.current,draftRevision,reviewReceipt:`synthetic-calibration-${draftRevision}`};
    pending.current=lease.begin(++request.current);
    setLast("Review pending");refresh();
  }
  function receive(previous:boolean){
    const ticket=(previous?old:pending).current;
    const ok=ticket&&lease.accept(ticket,{...ticket.key,value:fixture.current});
    setLast(ok?"Preview received":"Reply ignored");refresh();
  }
  return <>
    <h1>Calibrated CAD contour presentation proof</h1>
    <nav>
      <button type="button" onClick={start}>Start synthetic review</button>
      <button type="button" onClick={()=>receive(false)}>Receive latest reply</button>
      <button type="button" onClick={()=>receive(true)}>Deliver stale reply</button>
      <button type="button" onClick={()=>{
        current.current={...current.current,document:{},documentRevision:current.current.documentRevision+1};
        setLast("Document changed");refresh();
      }}>Replace mock document</button>
      <button type="button" onClick={()=>{lease.clear();setLast("Review closed");refresh();}}>Close review</button>
      <button type="button" onClick={()=>setModelSelected(n=>n+1)}>Mock normal CAD pick</button>
    </nav>
    <p role="status">{last}</p>
    <output aria-label="Mock normal model selection">Normal picks: {modelSelected}</output>
    <MixedCadContourPreview snapshot={snapshot} onChoose={id=>{lease.choose(id);refresh();}}/>
  </>;
}
createRoot(document.getElementById("root")!).render(<Probe/>);
