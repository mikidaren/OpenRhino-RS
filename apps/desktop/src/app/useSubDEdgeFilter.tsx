import { useCallback,useEffect,useRef,useState } from "react";
import type { SubDCage } from "../core/geometry/subd";
import type { SubDEdgeType } from "../core/geometry/subdEdgeTypes";
import type { SubObjectSelection } from "../types/blueprint";
type EdgeFilterModule = typeof import("./subdEdgeFilter");
let cachedEdgeFilter: EdgeFilterModule | null = null;

type Session={
  cages:Map<string,SubDCage>; flags:SubDEdgeType[]|null;
  snapshot?:ReturnType<EdgeFilterModule["edgeFilterSnapshot"]>; marks:SubObjectSelection[];
};
type Live=(id:string)=>SubDCage|undefined;

export function useSubDEdgeFilter(live:Live,commit:(items:SubObjectSelection[])=>void,
  log:(kind:"info",message:string)=>void,zh:boolean) {
  const [session,setSession]=useState<Session|null>(null);
  const current=useRef<Session|null>(null);
  const beginSeq = useRef(0);
  const update=useCallback((s:Session|null)=>{current.current=s;setSession(s);},[]);
  const cancel=useCallback(()=>{beginSeq.current += 1; if(current.current) update(null);},[update]);
  const tell=useCallback((m:string)=>log("info","SelSubDEdges: "+m),[log]);
  const advance=useCallback((s=current.current)=>{
    if (!s) return false;
    try {
      if (!s.cages.size) { tell("Select visible unlocked SubDs, then Enter."); return true; }
      const snapshot=s.snapshot??cachedEdgeFilter!.edgeFilterSnapshot(s.cages);
      if (!snapshot.matches(live)) throw Error("SubD changed. Select again.");
      if (!s.snapshot) tell(snapshot.counts);
      if (!s.snapshot && !s.flags) {
        update({...s,snapshot,flags:[]}); return true;
      }
      const picks=snapshot.picks(s.flags??[]);
      if (!picks.length) { tell("No matching edges. Selection unchanged."); cancel(); return true; }
      cancel(); commit(picks); tell("Selected "+picks.length+" control edges.");
    } catch(e) { cancel(); tell(String(e)); }
    return true;
  },[live,cancel,commit,tell,update]);
  const begin=useCallback(async (ids:string[],raw:string)=>{
    cancel();
    const seq = ++beginSeq.current;
    try {
      const mod = cachedEdgeFilter ?? (cachedEdgeFilter = await import("./subdEdgeFilter"));
      if (beginSeq.current !== seq) return;
      const flags=mod.parseEdgeFlags(raw), cages=new Map<string,SubDCage>();
      for (const id of ids) {
        const c=live(id);
        if (!c) throw Error("Preselect only visible unlocked SubDs.");
        cages.set(id,c);
      }
      const s={cages,flags,marks:[]};
      if (ids.length) advance(s);
      else { update(s); tell("Pick SubD objects. Enter accepts, Esc cancels."); }
    } catch(e) { tell(String(e)); }
  },[advance,cancel,live,tell,update]);
  const pick=useCallback((ids:string[],mode:"replace"|"add"|"toggle"|"remove")=>{
    const s=current.current;
    if (!s || s.snapshot) return;
    const cages=new Map(s.cages);
    for (const id of ids) {
      const c=live(id);
      if (!c) { tell("Pick an editable SubD."); continue; }
      if (mode==="remove" || (mode==="toggle" && cages.has(id))) cages.delete(id);
      else cages.set(id,c);
    }
    update({...s,cages});
  },[live,tell,update]);
  useEffect(()=>{
    if (!session) return;
    const key=(e:KeyboardEvent)=>{
      if (!current.current || e.isComposing || e.keyCode===229 || e.repeat) return;
      if (e.key!=="Escape" && e.key!=="Enter") return;
      const target=e.target;
      if(e.key==="Enter" && (target instanceof HTMLButtonElement ||
        (target instanceof HTMLInputElement && target.type!=="checkbox" && target.value.trim()) ||
        target instanceof HTMLTextAreaElement || (target instanceof HTMLElement && target.isContentEditable))) return;
      e.preventDefault(); e.stopImmediatePropagation();
      if (e.key==="Escape") cancel(); else advance();
    };
    window.addEventListener("keydown",key,true);
    return ()=>window.removeEventListener("keydown",key,true);
  },[session,advance,cancel]);
  const toggle=(type:SubDEdgeType)=>{
    const s=current.current;
    if (!s?.snapshot || !s.flags) return;
    const flags=s.flags.includes(type)?s.flags.filter(t=>t!==type):[...s.flags,type];
    try {
      if (!s.snapshot.matches(live)) throw Error("SubD changed. Select again.");
      update({...s,flags,marks:s.snapshot.picks(flags)});
    } catch(e) { cancel(); tell(String(e)); }
  };
  const labels={Smooth:"光滑",Weighted:"软折痕",Crease:"硬折痕",Boundary:"裸边"};
  const panel=session && <section aria-label="SelSubDEdges" style={{position:"absolute",zIndex:25,top:40,right:16,
    display:"grid",gap:7,padding:12,borderRadius:8,background:"#202834",color:"white",fontSize:13}}>
    <strong>SelSubDEdges</strong>
    {session.snapshot ? session.snapshot.report.available.map(t=>
      <label key={t}><input type="checkbox" aria-label={t} checked={session.flags?.includes(t)??false}
        onChange={()=>toggle(t)}/> {zh?labels[t]:t} ({session.snapshot!.report.counts[t]})</label>)
      : <span>{zh?"选取细分物件":"Pick SubD objects"} ({session.cages.size})</span>}
    <div><button onClick={cancel}>{zh?"取消":"Cancel"}</button>{" "}
    <button disabled={session.snapshot?!session.marks.length:!session.cages.size} onClick={()=>advance()}>
      {session.snapshot?(zh?"选取":"Select")+" ("+session.marks.length+")":(zh?"下一步":"Next")}</button></div>
  </section>;
  return {session,begin,pick,cancel,advance,panel};
}
