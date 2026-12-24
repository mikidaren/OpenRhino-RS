import type {ExactLayerCreationV2} from "./exactLayerCreationV2";
import type {MeasurementUnit} from "../core/measurement";
import type {InteractivePreview,InteractiveSessionState} from "../types/blueprint";
import {sameCPlane,WORLD_TOP_CPLANE,type CPlaneState} from "../viewport/cplane";
import type {Pt} from "./types";
import type {ExactSurfaceFeatureV2} from "./exactSurfacePickToolV2";
import type {createExactAppSessionV2} from "./exactAppSessionV2";

export type ExactPointContextV2={id:string;plane:CPlaneState;units:MeasurementUnit};
export type ExactPointInputV2={kind:"point";point:Pt}|{kind:"text";text:string;cursor?:Pt}|{kind:"finish"};
export type ExactPointDraftV2={
  prompt:string; points:Pt[]; options?:Record<string,string>; canFinish?:boolean;
  pickConstraint?:InteractiveSessionState["pickConstraint"];
  plane?:CPlaneState;
  constrainPoint?(point:Pt,shift:boolean):Pt;
  step(input:ExactPointInputV2):ExactPointStepV2;
  preview?(point:Pt):InteractivePreview|null;
};
export type ExactPointStepV2=ExactPointDraftV2|{command:Readonly<Record<string,unknown>>}|{prepareRequest:ExactSurfaceFeatureV2}|{error:string};
export type ExactPointDefinitionV2={start(raw:string,context:ExactPointContextV2):ExactPointDraftV2|undefined};

type PointPortsV2={
  name:string; raw:string; context:ExactPointContextV2;
  operation:ReturnType<typeof createExactAppSessionV2>; eligible():boolean; current():boolean;creation?:ExactLayerCreationV2;
  session():InteractiveSessionState|null; setSession(value:InteractiveSessionState|null):void;
  log(kind:"info"|"error"|"result",message:string):void;
};

/** Called outside preview memoization, even when the cursor has not moved.
 * Other interactive tools have no authored input lease and are unaffected. */
export function exactPointDraftPreviewCurrentV2(session:InteractiveSessionState|null|undefined):boolean {
  return session?.exactCurveConstruction?.layerAuthorityCurrent?.()!==false;
}

/** Keeps read-only drafts independent of the history owner until the sole
 * native transaction. Retired callbacks cannot emit a command or clear a new command. */
export function startExactPointCommandV2(definition:ExactPointDefinitionV2,p:PointPortsV2) {
  const initial=definition.start(p.raw,p.context);
  if(!initial||!p.current()||p.session()){
    p.log("info",p.name+": unsupported options or unavailable point capture. No geometry changed.");
    return;
  }
  const origin=p.operation.current();
  const sourceStillCurrent=()=>{
    const live=p.operation.current();
    return p.current()&&(origin?live?.documentId===origin.documentId&&live.revision===origin.revision:
      !live||live.revision===0);
  };
  let submitting=false;
  function present(draft:ExactPointDraftV2) {
    const mode:InteractiveSessionState={
      commandName:p.name,stepIndex:draft.points.length,prompt:draft.prompt,
      pickedPoints:draft.points,options:draft.options??{},selectedTargetIds:[],
      centerArcPlane:draft.plane??(sameCPlane(p.context.plane,WORLD_TOP_CPLANE)?undefined:p.context.plane),canFinishWithEnter:draft.canFinish??false,pickConstraint:draft.pickConstraint??{kind:"cplane"},
      exactCurveConstruction:{
        point(point){if(point.every(Number.isFinite))void step({kind:"point",point});},
        text(text,cursor){void step(text.trim()?{kind:"text",text,cursor}:{kind:"finish"});},
        constrainPoint:draft.constrainPoint,
        ...(p.creation?.authored?{layerAuthorityCurrent:()=>usable()}:{}),
        finish(){void step({kind:"finish"});},
        preview(point){return usable()&&point.every(Number.isFinite)?draft.preview?.(point)??null:null;},
      },
    };
    const usable=()=>p.session()===mode&&sourceStillCurrent()&&!submitting;
    async function step(input:ExactPointInputV2) {
      if(!usable()){if(p.creation&&!p.creation.current()&&p.session()===mode){p.setSession(null);p.log("info",p.name+": the active layer or document changed. No geometry changed.");}return;}
      const next=draft.step(input);
      if("error" in next){p.log("info",next.error);return;}
      if(!("command" in next)&&!("prepareRequest" in next)){present(next);return;}
      // Layer/document/selection safety is checked before/after any deferred
      // open. Leave this capture owned until submission, so Escape revokes it.
      submitting=true;
      try {
        const owner=p.operation.active()??await p.operation.ensure(()=>p.session()===mode&&sourceStillCurrent()&&p.eligible());
        const lease=p.operation.current();
        if(p.session()!==mode||!sourceStillCurrent())return;
        if(!owner||owner!==p.operation.active()||!lease){
          p.log("error",p.name+": the current document cannot accept exact geometry.");
          return;
        }
        let command:Readonly<Record<string,unknown>>;
        if("prepareRequest" in next){
          const prepared=await owner.controller.prepareSurfaceFeature(lease,next.prepareRequest);
          const live=p.operation.current();
          if(p.session()!==mode||!p.current()||live?.documentId!==lease.documentId||live.revision!==lease.revision)return;
          if(prepared.kind!=="prepared"){p.log("error",p.name+": "+prepared.code+". No geometry changed.");return;}
          command=prepared.command;
        }else command=next.command;
        if(p.creation){
          const wrapped=p.creation.wrap(command,lease);
          if(wrapped.kind==="rejected"){p.log("info",p.name+": "+wrapped.reason);return;}
          command=wrapped.command;
        }
        const result=await (command.type==="planar_srf_profile"
          ?owner.controller.planarSrf(lease,command.profile)
          :command.type==="loft_sections_payload"
          ?owner.controller.loftSections(lease,command.loft)
          :owner.controller.execute(lease,command));
        if(p.session()!==mode)return;
        if(result.kind==="published"){
          p.setSession(null);
          p.log("result",p.name+": exact result published.");
        }else if(p.creation?.authored&&result.kind==="quarantined"){
          p.setSession(null);p.log("error",p.name+": could not verify the native commit. The document is quarantined; no automatic retry.");
        }else p.log("error",p.name+": "+(result.kind==="rejected"?(result.message??result.code):result.kind)+". No mesh fallback was used.");
      }catch{
        if(p.session()===mode){if(p.creation?.authored)p.setSession(null);p.log("error",p.name+": could not confirm the exact operation.");}
      }finally{submitting=false;}
    }
    p.setSession(mode);
    p.log("info",draft.prompt);
  }
  present(initial);
}
