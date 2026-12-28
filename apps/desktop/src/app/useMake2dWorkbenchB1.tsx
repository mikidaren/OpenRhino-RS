import {lazy,Suspense,useEffect,useMemo,useRef,useSyncExternalStore} from "react";
import type {AppLanguage} from "../i18n";
import type {MeasurementUnit} from "../core/measurement";
import type {PaneState} from "../viewport/cameraController";
import type {ClippingPlaneConfig} from "../viewport/controlPoints";
import type {ClippingSectionState} from "../viewport/clippingSectionFrame";
import type {createExactInteractionSelectionV2} from "./exactInteractionSelectionV2";
import type {ExactExchangeScope} from "./exactExchangeV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
import type {CommandLog} from "./commands/dispatch/commandContracts";
import {captureDrawingCamera,captureDrawingSection,collectDrawingScope,drawingNames,parseDrawingCommand,type DrawingOptions} from "./make2dWorkbenchB1";
import type {NativeDrawing,DrawingInputs} from "./make2dDrawingRequestB1";

type ReadRef<T>={readonly current:T};
type Props={exactV2:ExactExchangeScope;exactPicks:ReturnType<typeof createExactInteractionSelectionV2>;
  documentStore:{getKernelReadProjectionV2():KernelReadProjectionV2|undefined};
  rhinoOptionsRef:ReadRef<{units:MeasurementUnit}>;renderCamera:ReadRef<((preset?:PaneState["preset"])=>PaneState|undefined)|null>;
  clippingPlaneRef:ReadRef<ClippingPlaneConfig>;clippingSectionsRef:ReadRef<readonly ClippingSectionState[]>;selectedClippingSectionIdRef:ReadRef<string|null>;
  selectedMeshIdsRef:ReadRef<readonly string[]>;selectedCurveIdsRef:ReadRef<readonly string[]>;projectNameRef:ReadRef<string>;lang:AppLanguage;log:CommandLog};
export type DrawingPanelState={documentId:string;revision:number;options:DrawingOptions;inputs?:DrawingInputs;drawing?:NativeDrawing;busy?:boolean;error?:string};
const DrawingSheet=lazy(()=>import("./Make2dDrawingSheetB1"));

export function createDrawingController(read:()=>Props){
  let frame:DrawingPanelState|undefined, generation=0;
  const listeners=new Set<()=>void>();
  const publish=(next:DrawingPanelState|undefined)=>{frame=next;listeners.forEach(fn=>fn());};
  const close=()=>{generation++;publish(undefined);};
  const live=(s:DrawingPanelState)=>{const lease=read().exactV2.current();return lease?.documentId===s.documentId&&lease.revision===s.revision;};
  const graph=()=>{const g=read().documentStore.getKernelReadProjectionV2()?.documentGraph;return g?.status==="ready"?g:undefined;};
  function capture(options:DrawingOptions):DrawingInputs {
    const p=read();
    const scope=options.explicitIds?{ids:options.explicitIds}:options.wholeDocument?undefined:collectDrawingScope(p.exactPicks.get(),p.documentStore.getKernelReadProjectionV2(),[...p.selectedMeshIdsRef.current,...p.selectedCurveIdsRef.current,...(options.extraIds??[])]);
    const camera=captureDrawingCamera(options.view,p.renderCamera.current);
    if(options.view==="current"&&!camera)throw Error(p.lang==="zh-CN"?"当前没有可读取的模型相机；打开模型视口或选顶视图。":"No current model camera. Open a model viewport or choose Top.");
    const section=options.section===null?undefined:options.section??captureDrawingSection(p.clippingPlaneRef.current,p.clippingSectionsRef.current,p.selectedClippingSectionIdRef.current);
    return {...(scope?{scope}:{}),...(camera?{camera}:{}),...(section?{section}:{})};
  }
  async function run(options:DrawingOptions,retained?:DrawingInputs,permitted?:()=>boolean) {
    const p=read(),lease=p.exactV2.current();if(!lease||permitted?.()===false)return;
    const mark=++generation,base={documentId:lease.documentId,revision:lease.revision,options};
    const current=()=>mark===generation&&live(base)&&permitted?.()!==false;
    let inputs:DrawingInputs|undefined;
    try{
      inputs=retained??capture(options);
      if(options.output==="drawing")publish({...base,inputs,busy:true});
      const {issueDrawing,readDrawing,readDrawingSummary}=await import("./make2dDrawingRequestB1");
      if(!current())return;
      const result=await issueDrawing(p.exactV2,options,inputs);
      if(!current())return;
      if(options.output==="drawing"){
        const drawing=readDrawing(result),{bodies,curves,skipped}=drawing.summary;
        publish({...base,inputs,drawing});
        const strokes=drawing.views.flatMap(v=>v.strokes),num=(k:string)=>strokes.filter(s=>s.layer===k).length;
        p.log("result",p.lang==="zh-CN"?
          `Make2D：${bodies} 个体、${curves} 条曲线，跳过 ${skipped} 项。可见线 ${num("visible")}，隐藏线 ${num("hidden")}，剖切线 ${num("section")}。`:
          `Make2D: ${bodies} bodies, ${curves} curves, ${skipped} skipped; ${num("visible")} visible, ${num("hidden")} hidden, ${num("section")} section.`);
      }else{
        const {deliverExactExchangeFile}=await import("./exactExchangeV2");
        if(!current())return;
        // Signature check of the returned SVG/DXF/PDF only; no re-projection on the client.
        const receipt=await deliverExactExchangeFile(result,{format:options.output},p.projectNameRef.current+"-Make2D",current,p.lang);
        if(receipt.ok){
          const zh=p.lang==="zh-CN",verified=receipt.delivery==="savedVerified",s=readDrawingSummary(result);
          const counts=!s?"":zh?`（${s.bodies} 个体，${s.curves} 条曲线，跳过 ${s.skipped} 项）`:
            ` (${s.bodies} ${s.bodies===1?"body":"bodies"}, ${s.curves} ${s.curves===1?"curve":"curves"}, ${s.skipped} skipped)`;
          p.log("result","Make2D: "+(zh?(verified?"已保存并核验：":"已请求下载："):(verified?"Saved and verified: ":"Download requested: "))+receipt.filename+counts);
        }
        else p.log(receipt.code==="saveCancelled"?"info":"error","Make2D: "+receipt.message);
      }
    }catch(e){
      if(!current())return;
      const message=e instanceof Error?e.message:String(e);
      if(options.output==="drawing")publish({...base,inputs,error:message});
      p.log("error","Make2D: "+message);
    }
  }
  function route(parsed:{spec:{name:string};rawArgs:string},authorized?:()=>boolean):Promise<void>|undefined {
    const p=read(),name=parsed.spec.name,lease=p.exactV2.current();
    if(!drawingNames.has(name)){
      // Once another command starts, the drawing must not steal its Enter/Escape.
      if(frame&&!frame.drawing)close();
      return;
    }
    if(!p.exactV2.active()||!lease)return;
    if(authorized?.()===false)return Promise.resolve();
    const opts=parseDrawingCommand(name,parsed.rawArgs,p.rhinoOptionsRef.current.units);
    if(!opts){p.log("info","Make2D: View=Current/4View/Top/Front/Right/Isometric/Perspective, Hidden=Yes/No, Scale=1:100, Unit=mm/cm/m/ft/in.");return Promise.resolve();}
    if(name==="Make2D"&&!parsed.rawArgs.trim()&&!collectDrawingScope(p.exactPicks.get(),p.documentStore.getKernelReadProjectionV2(),[...p.selectedMeshIdsRef.current,...p.selectedCurveIdsRef.current])){
      generation++;publish({...lease,options:opts});
      p.log("info",p.lang==="zh-CN"?"Make2D：选取物件后按 Enter；直接按 Enter 绘制全部可见物件。":"Make2D: select objects and press Enter, or press Enter for all visible objects.");return Promise.resolve();
    }
    return run(opts,undefined,authorized);
  }
  return {route,close,graph,run,live,get:()=>frame,subscribe:(cb:()=>void)=>{listeners.add(cb);return ()=>{listeners.delete(cb);};}};
}
export type DrawingController=ReturnType<typeof createDrawingController>;
export function useMake2dWorkbenchB1(props:Props){
  const ports=useRef(props);ports.current=props;
  const api=useMemo(()=>createDrawingController(()=>ports.current),[]);
  const frame=useSyncExternalStore(api.subscribe,api.get,api.get);
  const current=frame&&api.live(frame);
  useEffect(()=>{if(frame&&!current)api.close();},[api,frame,current]);
  return {route:api.route,panel:frame&&current?<Suspense fallback={null}><DrawingSheet api={api} frame={frame} zh={props.lang==="zh-CN"}/></Suspense>:null};
}
