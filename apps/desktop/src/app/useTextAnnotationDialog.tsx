import { useCallback, useEffect, useRef, useState, type FormEvent } from "react";
import { formatMeasurement, parseModelLength } from "../core/measurement";
import type { AppLanguage } from "../i18n";
import type { RhinoUnitSystem } from "../types/blueprint";
import type { DraftingAnnotation } from "../viewport/drafting";
import type { CPlaneState } from "../viewport/cplane";
import { DEFAULT_TEXT_STYLE, normalizeTextStyle, textPlacementOptions, type TextAnnotationContent } from "../viewport/textAnnotation";

type Note = Extract<DraftingAnnotation, { kind:"text" }>;
interface Ports {
  document: { readonly session: unknown; readonly revision: number };
  annotations: { current: DraftingAnnotation[] };
  busy: () => boolean;
  unit: RhinoUnitSystem;
  lang: AppLanguage;
  plane: () => CPlaneState;
  place: (options: Record<string,string>) => unknown;
  commit: (patch: {annotations: DraftingAnnotation[]}) => boolean;
  log: (kind:"info", message:string) => void;
}
interface Request { note?: Note; session: unknown; revision: number; }

export function useTextAnnotationDialog(ports: Ports) {
  const live = useRef(ports); live.current = ports;
  const [request, setRequest] = useState<Request | null>(null);
  const open = useCallback((id?: string) => {
    const p = live.current;
    const note = id ? p.annotations.current.find((a):a is Note => a.kind === "text" && a.id === id) : undefined;
    if (id && !note) return false;
    if (p.busy()) { p.log("info", p.lang === "zh-CN" ? "请先结束当前命令，再编辑文本。" : "Finish the current command before editing text."); return true; }
    setRequest({ note, session:p.document.session, revision:p.document.revision });
    return true;
  }, []);
  const openCreate = useCallback(() => { open(); }, [open]);
  const accept = (content: TextAnnotationContent) => {
    const p = live.current;
    if (!request || p.document.session !== request.session || p.document.revision !== request.revision || p.busy()) {
      p.log("info", p.lang === "zh-CN" ? "文档或命令已改变，文本未修改。" : "The document or command changed. Text was not modified.");
      setRequest(null); return;
    }
    if (request.note) {
      const id = request.note.id;
      if (!p.annotations.current.some(a => a.id === id && a.kind === "text")) return;
      if (!p.commit({annotations:p.annotations.current.map(a => a.id === id && a.kind === "text" ? {...a,...content} : a)})) return;
    } else p.place(textPlacementOptions({...content,plane:p.plane()}));
    setRequest(null);
  };
  return { openCreate, openEdit:open, dialog: request && <TextAnnotationDialog note={request.note} lang={ports.lang}
    unit={ports.unit} close={() => setRequest(null)} accept={accept} /> };
}

function TextAnnotationDialog({note,lang,unit,close,accept}:{note?:Note;lang:AppLanguage;unit:RhinoUnitSystem;close:()=>void;accept:(content:TextAnnotationContent)=>void}) {
  const zh=lang==="zh-CN", ref=useRef<HTMLDialogElement>(null);
  const [value,setValue]=useState(note?.value ?? "");
  const [height,setHeight]=useState(formatMeasurement(note?.height ?? 1,1,unit));
  const [style,setStyle]=useState(note?.textStyle ? normalizeTextStyle(note.textStyle) : {...DEFAULT_TEXT_STYLE,
    ...(note ? {horizontal:"center" as const,vertical:"middle" as const,bold:true,font:"sans-serif"} : {})});
  const modelHeight=parseModelLength(height,unit);
  const valid=!!value.trim() && modelHeight!==null && modelHeight>0;
  useEffect(()=>{const d=ref.current;if(d&&!d.open)d.showModal();return()=>{if(d?.open)d.close();};},[]);
  const submit=(e:FormEvent)=>{e.preventDefault();if(valid)accept({value,height:modelHeight!,textStyle:normalizeTextStyle(style),...(note?.plane?{plane:note.plane}:{})});};
  return <dialog ref={ref} aria-label={note?(zh?"编辑文本":"Edit Text"):(zh?"文本":"Text")} onCancel={e=>{e.preventDefault();close();}}
     onKeyDown={e=>e.stopPropagation()} style={{width:"min(520px,90vw)",background:"var(--bg-2)",color:"var(--text-0)",border:"1px solid var(--line-strong)",borderRadius:8,padding:16,margin:"auto"}}>
     <form onSubmit={submit} style={{display:"grid",gap:10}}>
       <strong>{note?(zh?"编辑文本":"Edit Text"):(zh?"文本":"Text")}</strong>
       <label>{zh?"文本内容":"Text content"}<textarea autoFocus aria-label={zh?"文本内容":"Text content"} rows={6} value={value}
         onChange={e=>setValue(e.target.value)} style={{display:"block",width:"100%",resize:"vertical",userSelect:"text",fontFamily:style.font,fontWeight:style.bold?"bold":"normal",fontStyle:style.italic?"italic":"normal",textAlign:style.horizontal}}/></label>
       <label>{zh?"字体":"Font"} <input aria-label={zh?"字体":"Font"} list="tomo-text-fonts" value={style.font} onChange={e=>setStyle({...style,font:e.target.value})}/>
         <datalist id="tomo-text-fonts">{["Arial","Microsoft YaHei","SimSun","Times New Roman","sans-serif"].map(f=><option key={f} value={f}/>)}</datalist></label>
       <label>{zh?"文字高度":"Text height"} ({unit}) <input aria-label={zh?"文字高度":"Text height"} value={height} onChange={e=>setHeight(e.target.value)}/></label>
       <div style={{display:"flex",gap:14}}>
         <label><input type="checkbox" checked={style.bold} onChange={e=>setStyle({...style,bold:e.target.checked})}/>{zh?"粗体":"Bold"}</label>
         <label><input type="checkbox" checked={style.italic} onChange={e=>setStyle({...style,italic:e.target.checked})}/>{zh?"斜体":"Italic"}</label>
       </div>
       <label>{zh?"水平对齐":"Horizontal alignment"} <select value={style.horizontal} onChange={e=>setStyle({...style,horizontal:e.target.value as typeof style.horizontal})}>
         <option value="left">{zh?"左对齐":"Left"}</option><option value="center">{zh?"居中":"Center"}</option><option value="right">{zh?"右对齐":"Right"}</option></select></label>
       <label>{zh?"垂直对齐":"Vertical alignment"} <select value={style.vertical} onChange={e=>setStyle({...style,vertical:e.target.value as typeof style.vertical})}>
         <option value="top">{zh?"顶部":"Top"}</option><option value="middle">{zh?"中部":"Middle"}</option><option value="bottom">{zh?"底部":"Bottom"}</option></select></label>
       <div style={{display:"flex",gap:8,justifyContent:"flex-end"}}><button className="bp-btn" type="button" onClick={close}>{zh?"取消":"Cancel"}</button>
         <button className="bp-btn" type="submit" disabled={!valid}>{note?(zh?"确定":"OK"):(zh?"选择放置点":"Pick placement point")}</button></div>
     </form>
  </dialog>;
}