import {exactAlignPreviewGuideV2,type AlignGuideSessionV2} from "../rhino/exactAlignPreviewGuideV2";
import {createExactAlignToolV2,type AlignCommandV2} from "./exactAlignToolV2";
import {resolveExactBatchSelectionV2} from "./exactBatchTargetsV2";
import {m2PreviewPlan} from "./m2PreviewV2";
import type {ExactMoveToolPortsV2} from "./exactMoveAppToolV2";
import type {ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import {createSplitResultPreviewV2,type SplitPreviewPortV2} from "./splitResultPreviewV2";
import type {InteractiveSessionState,InteractiveViewportPointSource} from "../types/blueprint";
import {parseModelLength} from "../core/measurement";
import {cplanePointToWorld,cplaneZAxis,type CPlanePt} from "../viewport/cplane";
const options=["Left","Right","Bottom","Top","HorizCenter","VertCenter"];
export type ExactAlignAppPortsV2=ExactMoveToolPortsV2 & {alignPreview?:Pick<SplitPreviewPortV2,"peek"|"paint">};
/** Selection, options and point acquisition share one workbench command session.
 * The reference line never enters the scene graph stored in the document. */
export function createExactAlignAppToolV2(ports:()=>ExactAlignAppPortsV2){
  let session:InteractiveSessionState|undefined,units:import("../core/measurement").MeasurementUnit|undefined;
  let previewLease:ExactAuthoringLeaseV2|undefined,finalizing:InteractiveSessionState|undefined;
  const preview=createSplitResultPreviewV2({
    observeFrame:true,
    peek:async(...args)=>ports().alignPreview?.peek(...args),
    paint:ghost=>ports().alignPreview?.paint(ghost),
  });
  const engine=createExactAlignToolV2({
    read(){const p=ports(),r=p.read(),frame=r?.frame??p.readFrame?.();return frame&&(!units||units===r?.units)?{frame,selection:r&&resolveExactBatchSelectionV2(r.selection,r.binding)}:undefined;},
    execute:(lease,cmd:AlignCommandV2)=>ports().execute(lease,cmd),
  });
  function clear(){
    const prev=session;session=undefined;units=undefined;finalizing=undefined;
    if(previewLease){previewLease=undefined;preview.clear();}
    if(prev&&ports().readSession()===prev)ports().setSession(null);
  }
  function present(step:ReturnType<typeof engine.start>){
    const p=ports(),f=p.readFrame?.()??p.read()?.frame;
    if(step.kind!=="prompt"||!f){
      if(step.kind==="refused")p.report("info","Align: "+step.reason);
      if(engine.stage()==="idle")clear();return;
    }
    const {stage,text}=step;
    const lease=stage==="reference"&&p.alignPreview?{documentId:f.documentId,revision:f.revision}:undefined;
    previewLease=lease;
    const active=()=>ports().readSession()===s&&session===s&&engine.stage()===stage;
    const candidate=(point:CPlanePt)=>active()?engine.candidate(point,f):undefined;
    const s:AlignGuideSessionV2={commandName:"Align",prompt:"Align: "+text,
      stepIndex:stage==="selection"?0:stage==="mode"?1:2,options:stage==="selection"?{__selecting:"Yes"}:
        stage==="mode"?Object.fromEntries(options.map(m=>[m,""])):{},
      pickedPoints:[],selectedTargetIds:[],sourceCurve:null,pickConstraint:{kind:"cplane"},canFinishWithEnter:stage==="selection",
      exactTransformPostSelect:stage==="selection"?active:undefined,
      exactDocumentFinish:()=>tool.text(""),exactDocumentText:tool.text,exactDocumentCancel:tool.cancel,
      ...(stage==="reference"?{viewportPointFrame:Object.freeze({plane:f.cplane,basePlane:f.baseCPlane??f.cplane,preset:"perspective" as const,anyPane:true as const}),
        exactDocumentPoint:tool.point,exactAlignGuide:(pos:CPlanePt)=>active()?engine.guide(pos,f):undefined}:{}),
      ...(lease?{exactCurveConstruction:{
        point:tool.point,text:tool.text,
        hover(point){
          if(finalizing===s)return;
          const cmd=candidate(point);
          if(cmd&&m2PreviewPlan(cmd))preview.show(lease,cmd,[],()=>!!candidate(point),true);
        },
        hoverInvalid(){if(active()&&finalizing!==s)preview.clear();},
        preview(point){
          const line=exactAlignPreviewGuideV2(s,point);
          return line?{curves:[],meshes:[],markers:[],guideLines:[line]}:null;
        },
      }}:{}),
    };
    session=s;p.setSession(s);p.report("info",s.prompt);
  }
  async function finish(point:CPlanePt){
    const p=ports(),f=p.readFrame?.()??p.read()?.frame,before=session;
    if(!before||!f||finalizing===before||p.readSession()!==before)return;
    const cmd=engine.candidate(point,f),lease=previewLease;
    // An intentional large selection can still use the geometric Align guide
    // and one confirmed native edit when the bounded M2 frame cannot display
    // every target. Skip only the preview operation, never the command.
    if(cmd&&lease&&m2PreviewPlan(cmd)){
      finalizing=before;
      const current=()=>session===before&&ports().readSession()===before&&!!engine.candidate(point,f);
      preview.confirm(lease,cmd,[],current);
      await preview.settled();
      if(!current()){
        if(finalizing===before)finalizing=undefined;
        if(session===before)tool.reconcile();return;
      }
      const frame=preview.frame();
      if(frame?.status==="pending")await frame.done;
      if(finalizing===before)finalizing=undefined;
      // An actual draw opportunity suffices off-screen; never require a
      // second reference click or a camera change to accept valid geometry.
      if(frame?.status==="retired"||!current()){if(session===before)tool.reconcile();return;}
    }
    const result=await engine.reference(point,f);
    if(session!==before||p.readSession()!==before)return;
    if(result.kind==="published")p.report("result","Exact Align complete.");
    else if(result.kind==="refused")p.report("info","Align: "+result.reason);
    else if(result.kind==="rejected")p.report("error","Align: "+(result.message??result.code)+". No geometry changed.");
    else p.report(result.kind==="unchanged"?"info":"error","Align: "+result.kind+".");
    if(engine.stage()==="idle")clear();
  }
  const tool={
    start(){if(!ports().readSession()&&!session){units=ports().read()?.units;present(engine.start());}},
    owns:()=>!!session,
    cancel(){const r=engine.cancel();if(r.kind!=="refused")clear();},
    reconcile(){if(!session)return;if(ports().readSession()!==session){engine.cancel();clear();return;}
      engine.reconcile();if(engine.stage()==="idle")clear();},
    point(pos:CPlanePt,source?:InteractiveViewportPointSource){
      const f=ports().readFrame?.()??ports().read()?.frame;
      if(session&&f&&engine.stage()==="reference"&&source?.session===session&&source.frame===session.viewportPointFrame&&source.generation===f.viewportGeneration)
        void finish(pos);
    },
    text(raw:string){
      if(!session||ports().readSession()!==session)return false;
      if(engine.stage()==="selection"&&!raw.trim())present(engine.confirmSelection());
      else if(engine.stage()==="mode")present(engine.chooseMode(raw));
      else if(engine.stage()==="reference"){
        const r=ports().read(),w=/^w(?=\s*[+\-.\d])/i.test(raw.trim()),parts=raw.trim().replace(/^w(?=\s*[+\-.\d])/i,"").split(",");
        if(r&&parts.length>=2&&parts.length<=3){
          const xyz=parts.map(v=>parseModelLength(v,r.units));
          if(xyz.every((v):v is number=>v!==null)){
            const p:CPlanePt=[xyz[0]!,xyz[1]!,xyz[2]??0];const cp=r.frame.cplane,base=cplanePointToWorld(cp,p[0],p[1]),n=cplaneZAxis(cp);
            void finish(w?p:base.map((v,i)=>v+n[i]!*p[2]) as CPlanePt);return true;
          }
        }
        ports().report("info","Align: pick a position or enter construction-plane x,y[,z] (w for world coordinates).");
      }else if(engine.stage()!=="pending")ports().report("info",session.prompt);
      return true;
    },
  };return tool;
}
