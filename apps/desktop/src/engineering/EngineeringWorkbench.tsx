import {useCallback,useEffect,useRef,useState} from "react";
import type {EngineeringLauncherProps,EngineeringTabProps} from "./engineeringTypes";
import type {EngineeringScope,Manifest} from "./stageBridge";
import {ProgramProfessionTabs} from "./ProgramProfessionTabs";
import {LineageTab} from "./LineageTab";
import {ReviewReleaseTab} from "./ReviewReleaseTab";

type Tab="program"|"professions"|"lineage"|"review";
const TAB_ORDER:readonly Tab[]=["program","professions","lineage","review"];
const label=(tab:Tab,zh:boolean)=>({
  program:zh?"任务书":"Program",
  professions:zh?"专业":"Professions",
  lineage:zh?"引用谱系":"Lineage",
  review:zh?"协同审查与签发":"Review & release",
})[tab];
type ManifestPin={manifest:Manifest;manifestSha256?:string};
type ScopeStamp={documentId:string;revision:number;ready:boolean;bridge?:EngineeringScope["bridge"];generation?:number};
const stamp=(scope:EngineeringScope|undefined):ScopeStamp|undefined=>scope&&({
  documentId:scope.documentId,revision:scope.revision,ready:scope.ready,bridge:scope.bridge,
  generation:scope.bridge?.getStage()?.manifest.generation,
});
const equalStamp=(a:ScopeStamp|undefined,b:ScopeStamp|undefined)=>a===b||(
  !!a&&!!b&&a.documentId===b.documentId&&a.revision===b.revision&&a.ready===b.ready&&a.bridge===b.bridge&&a.generation===b.generation);
const sameManifest=(a:Manifest,b:Manifest)=>JSON.stringify(a)===JSON.stringify(b);

/** The drawer owns only presentation state. Native current() is read from
 * App's live owner, not cached as writable authority across asynchronous work. */
export default function EngineeringWorkbench(props:EngineeringLauncherProps&{open:boolean;onClose:()=>void}){
  const [tab,setTab]=useState<Tab>("program");
  const [visited,setVisited]=useState<readonly Tab[]>(["program"]);
  const choose=(next:Tab)=>{setTab(next);setVisited(old=>old.includes(next)?old:[...old,next]);};
  const [pin,setPin]=useState<ManifestPin>();
  const latest=useRef(props);latest.current=props;
  const [scope,setScope]=useState(()=>stamp(props.current()));
  const firstTab=useRef<HTMLButtonElement>(null);
  const lastDocument=useRef<string|undefined>(undefined);
  const lastStageManifest=useRef<Manifest|undefined>(undefined);
  const current=useCallback(()=>latest.current.current(),[]);
  const openStage=useCallback<EngineeringLauncherProps["openStage"]>(async source=>{
    const ok=await latest.current.openStage(source);
    if(ok){const active=latest.current.current(),stage=active?.bridge?.getStage();
      if(stage&&active?.bridge===source.bridge)setPin({manifest:stage.manifest});
      setScope(previous=>{const next=stamp(active);return equalStamp(previous,next)?previous:next;});
    }
    return ok;
  },[]);
  const saveStage=useCallback<EngineeringLauncherProps["saveStage"]>(async(expected)=>{
    const result=await latest.current.saveStage(expected);
    const active=latest.current.current(),stage=active?.bridge?.getStage();
    if(stage)setPin(previous=>previous&&sameManifest(previous.manifest,stage.manifest)?previous:{manifest:stage.manifest});
    return result;
  },[]);
  const onManifest=useCallback((manifest:Manifest,manifestSha256?:string)=>{
    setPin(previous=>({
      manifest,
      ...(manifestSha256?{manifestSha256}:previous&&sameManifest(previous.manifest,manifest)&&previous.manifestSha256?{manifestSha256:previous.manifestSha256}:{}),
    }));
  },[]);
  // Native edit phase can change without a React document render. Sample only
  // the local owner while open, no RPC, no repaint when identity unchanged.
  useEffect(()=>{
    if(!props.open)return;
    document.getElementById("engineering-tab-"+tab)?.focus();
    const refresh=()=>{
      const active=current(),next=stamp(active);
      setScope(previous=>equalStamp(previous,next)?previous:next);
      const stage=active?.bridge?.getStage();
      if(next?.documentId!==lastDocument.current){
        lastDocument.current=next?.documentId;lastStageManifest.current=stage?.manifest;
        if(stage)setPin(previous=>previous&&sameManifest(previous.manifest,stage.manifest)?previous:{manifest:stage.manifest});
      }else if(stage&&lastStageManifest.current!==stage.manifest){
        lastStageManifest.current=stage.manifest;
        setPin(previous=>previous?.manifest.bundleId===stage.manifest.bundleId&&
          !sameManifest(previous.manifest,stage.manifest)?{manifest:stage.manifest}:previous);
      }
    };
    refresh();const timer=window.setInterval(refresh,250);
    return()=>window.clearInterval(timer);
  },[current,props.open]);
  const zh=props.language==="zh-CN";
  const shared:EngineeringTabProps={...props,current,openStage,saveStage,...pin,onManifest};
  const activeStage=current()?.bridge?.getStage();
  return <aside hidden={!props.open} className="engineering-drawer" id="engineering-workbench" role="complementary" aria-label={zh?"工程协同工作台":"Engineering workbench"}>
    <header className="engineering-drawer__header">
      <div><h2>{zh?"工程协同":"Engineering"}</h2>
        <small>{activeStage&&current()?.bridge?.mode==="releaseCheckout"?(zh?"历史发行副本 · 原版本不可变":"Historical release copy · original is immutable"):activeStage?.branchOnly?
          (zh?"私有分支 · 关闭前签发专业提交":"Private branch · issue a commit before closing"):
          scope?.documentId?(zh?"当前原生模型":"Current native model"):(zh?"未打开原生模型":"No native model open")}</small>
      </div><button type="button" onClick={props.onClose} aria-label={zh?"关闭工程协同":"Close engineering workbench"}>×</button>
    </header>
    <nav className="engineering-drawer__tabs" role="tablist" aria-label={zh?"工程模块":"Engineering modules"}>
      {TAB_ORDER.map((t,i)=><button ref={i===0?firstTab:undefined} type="button" role="tab" id={"engineering-tab-"+t}
        aria-controls="engineering-tab-content" aria-selected={t===tab} tabIndex={t===tab?0:-1} key={t}
        onKeyDown={e=>{
          const step=e.key==="ArrowRight"?1:e.key==="ArrowLeft"?-1:0;
          const next=step?TAB_ORDER[(i+step+TAB_ORDER.length)%TAB_ORDER.length]:
            e.key==="Home"?TAB_ORDER[0]:e.key==="End"?TAB_ORDER[TAB_ORDER.length-1]:undefined;
          if(next){e.preventDefault();e.stopPropagation();choose(next);document.getElementById("engineering-tab-"+next)?.focus();}
        }} onClick={()=>choose(t)}>{label(t,zh)}</button>)}
    </nav>
    <section className="engineering-drawer__content" id="engineering-tab-content" role="tabpanel" aria-labelledby={"engineering-tab-"+tab}>
      {(visited.includes("program")||visited.includes("professions"))&&<div hidden={tab!=="program"&&tab!=="professions"}><ProgramProfessionTabs {...shared} visible={props.open&&(tab==="program"||tab==="professions")} tab={tab==="professions"?"professions":"program"}/></div>}
      {visited.includes("lineage")&&<div hidden={tab!=="lineage"}><LineageTab {...shared}/></div>}
      {visited.includes("review")&&<div hidden={tab!=="review"}><ReviewReleaseTab {...shared}/></div>}
    </section>
  </aside>;
}
