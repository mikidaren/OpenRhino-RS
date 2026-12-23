import {useCallback,useEffect,useMemo,useRef,useState} from "react";
import {createExactSolidPreviewToolV2,type ExactSolidOperationV2,type ExactSolidPreviewPortsV2,type ExactSolidPreviewReceiptV2} from "./exactSolidPreviewToolV2";

type Gesture=NonNullable<ReturnType<ReturnType<typeof createExactSolidPreviewToolV2>["arm"]>>;
type Panel=Readonly<{name:ExactSolidOperationV2;gesture:Gesture;receipt?:ExactSolidPreviewReceiptV2;painted:boolean;committing:boolean}>;

/** Do not consume Enter destined for a command draft, another input, or a
 * button (its native Apply/Cancel action owns the key). An auto-repeat from a
 * key pressed before the renderer acknowledged the preview cannot commit it. */
export function acceptsExactSolidPreviewEnterV2(
  target:EventTarget|null, keys:Partial<Pick<KeyboardEvent,"repeat"|"ctrlKey"|"altKey"|"metaKey"|"shiftKey"|"isComposing">>={},
){
  if(keys.repeat||keys.ctrlKey||keys.altKey||keys.metaKey||keys.shiftKey||keys.isComposing)return false;
  const element=target as Partial<Pick<HTMLInputElement,"tagName"|"value"|"matches">>|null;
  if(element?.tagName==="INPUT")return element.matches?.("input.command-bar__input")===true&&
    typeof element.value==="string"&&!element.value.trim();
  return element?.tagName==="CANVAS"||element?.tagName==="BODY"||element?.tagName==="HTML";
}

/** Keeps an ephemeral visual receipt separate from the authoritative resident. */
export function useExactSolidPreviewV2(ports:ExactSolidPreviewPortsV2,report:(kind:"info"|"error"|"result",message:string)=>void){
  const live=useRef({ports,report});live.current={ports,report};
  const now=useRef<Panel>(), [panel,setPanel]=useState<Panel>();
  const tool=useMemo(()=>createExactSolidPreviewToolV2({
    current:()=>live.current.ports.current(),resolve:pick=>live.current.ports.resolve(pick),
    prepare:(name,raw,target)=>live.current.ports.prepare(name,raw,target),
  }),[]);
  const set=useCallback((next?:Panel)=>{now.current=next;setPanel(next);},[]);
  const cancel=useCallback(()=>{
    const old=now.current;
    if(!old||old.committing)return false;
    old.gesture.cancel();set();live.current.report("info",old.name+": preview cancelled.");return true;
  },[set]);
  useEffect(()=>()=>tool.cancel(),[tool]);
  const confirm=useCallback(async()=>{
    const old=now.current;
    if(!old||!old.receipt||!old.painted||old.committing)return false;
    set({...old,committing:true});
    const accepted=await old.gesture.confirm(old.receipt);
    if(now.current?.gesture===old.gesture)set();
    const refusal=old.gesture.refusal;
    live.current.report(accepted?"result":"error",accepted?"Exact "+old.name+": committed one Rust edit."
      :refusal?old.name+": "+refusal.code+(refusal.message?": "+refusal.message:"")+". No fallback."
      :old.name+": could not confirm the preview. No fallback.");
    return accepted;
  },[set]);
  const start=useCallback(async(name:ExactSolidOperationV2,pick:object,owner:string,raw:string)=>{
    if(now.current?.committing)return;
    cancel();
    const gesture=tool.arm(name,pick,owner);
    if(!gesture){
      live.current.report("info",name+": select an eligible current exact edge, face, or body first.");return;
    }
    set({name,gesture,painted:false,committing:false});
    const receipt=await gesture.preview(raw);
    if(now.current?.gesture!==gesture)return;
    if(!receipt){
      const refusal=gesture.refusal;
      gesture.cancel();set();live.current.report("error",refusal?name+": "+refusal.code+(refusal.message?": "+refusal.message:"")+". No geometry changed."
        :name+": preview unavailable. No geometry was confirmed.");return;
    }
    set({name,gesture,receipt,painted:false,committing:false});
  },[cancel,set,tool]);
  const receipt=panel?.receipt,gesture=panel?.gesture;
  const view=useMemo(()=>receipt&&gesture?{cache:receipt.cache,rendered(){
    const last=now.current;
    if(last?.receipt===receipt&&last.gesture===gesture&&gesture.markRendered(receipt))set({...last,painted:true});
  }}:undefined,[receipt,gesture,set]);
  useEffect(()=>{
    if(!panel||panel.committing)return;
    const key=(e:KeyboardEvent)=>{
      if(e.key!=="Escape"&&!(e.key==="Enter"&&acceptsExactSolidPreviewEnterV2(e.target,e)))return;
      e.preventDefault();e.stopImmediatePropagation();
      if(e.key==="Escape")cancel();else void confirm();
    };
    window.addEventListener("keydown",key,true);
    return ()=>window.removeEventListener("keydown",key,true);
  },[panel,cancel,confirm]);
  return {panel,view,start,confirm,cancel};
}
