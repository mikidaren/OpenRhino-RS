import {CREATING_EXACT_GEOMETRY,slowExactCreationNotice} from "./slowExactCreationNotice";
import {createOrientedBoxDraftV2} from "./orientedBoxDraftV2";
import type {M2Ghost,M2Command} from "./m2ToolPortsV2";
import {authoredSurfaceGeometryV2} from "./authoredSurfaceGeometryV2";
import type {ExactLayerCreationV2} from "./exactLayerCreationV2";
import type {MeasurementUnit} from "../core/measurement";
import type {CameraPreset,InteractivePreview,InteractiveSessionState,InteractiveViewportPointSource} from "../types/blueprint";
import {effectiveCPlaneForPane,isDefaultWorldTopCPlane,type CPlaneState} from "../viewport/cplane";
import type {Pt} from "./types";
import type {ExactSurfaceFeatureV2} from "./exactSurfacePickToolV2";
import type {createExactAppSessionV2} from "./exactAppSessionV2";

export type ExactPointContextV2={id:string;plane:CPlaneState;units:MeasurementUnit};
export type ExactPointInputV2={kind:"point";point:Pt}|{kind:"text";text:string;cursor?:Pt}|{kind:"finish"};
export type ExactPointDraftV2={
  prompt:string; points:Pt[]; options?:Record<string,string>; canFinish?:boolean;
  pickConstraint?:InteractiveSessionState["pickConstraint"];
  plane?:CPlaneState;
  /** Planar shapes retain their first point chart; spatial methods can keep picking across panes. */
  planePolicy?:"plane"|"free";
  /** Reproject the empty draft without losing its live options. */
  rebaseEmpty?(context:ExactPointContextV2):ExactPointDraftV2;
  hover?(point:Pt,repaint:()=>void):void;
  hoverInvalid?():void; acceptedPreview?():InteractivePreview|null;
  prepareAccepted?(repaint:()=>void,current:()=>boolean):void;
  constrainPoint?(point:Pt,shift:boolean):Pt;
  step(input:ExactPointInputV2):ExactPointStepV2;
  preview?(point:Pt):InteractivePreview|null;
  previewCommand?(point:Pt):M2Command|undefined;
};
export type ExactPointStepV2=ExactPointDraftV2|{command:Readonly<Record<string,unknown>>}|{prepareRequest:ExactSurfaceFeatureV2}|{error:string};
export type ExactPointDefinitionV2={start(raw:string,context:ExactPointContextV2):ExactPointDraftV2|undefined};

type PointPortsV2={
  name:string; raw:string; context:ExactPointContextV2;
  operation:ReturnType<typeof createExactAppSessionV2>; eligible():boolean; current():boolean;creation?:ExactLayerCreationV2;
  session():InteractiveSessionState|null; setSession(value:InteractiveSessionState|null):void;
  readPane?():CameraPreset; repaintPreview?():void;
  paintNativePreview?(ghost:M2Ghost|undefined):void;
  log(kind:"info"|"error"|"result",message:string):void;
};

/** Called outside preview memoization, even when the cursor has not moved.
 * Other interactive tools have no authored input lease and are unaffected. */
export function exactPointDraftPreviewCurrentV2(session:InteractiveSessionState|null|undefined):boolean {
  return session?.exactCurveConstruction?.layerAuthorityCurrent?.()!==false;
}

const EMPTY_ENTER_CANCEL=new Set([
  "Point","Points","Line","LineBothSides","LineVertical","LineAngled","LineBisector","LineFourPoint","LineThroughPt",
  "Polyline","Curve","InterpCrv","NurbsCurve","Parabola","Hyperbola","Catenary","Conic","HandleCurve","CurveThroughPt",
  "Circle","CircleDiameter","Circle3Pt","Arc","ArcCenter","Arc3Pt","Ellipse","Rectangle","Polygon","Helix","Spiral",
]);

/** Keeps read-only drafts independent of the history owner until the sole
 * native transaction. Retired callbacks cannot emit a command or clear a new command. */
export function startExactPointCommandV2(definition:ExactPointDefinitionV2,p:PointPortsV2) {
  const initialContext={...p.context,plane:effectiveCPlaneForPane(p.context.plane,p.readPane?.())};
  const initial=definition.start(p.raw,initialContext);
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
  let context=initialContext;
  const prePointOptions:ExactPointInputV2[]=[];
  // Before the first point, option inputs are state transitions within a pure
  // draft. Reapply only accepted transitions when the actual picked pane has
  // a different default work plane. Never replay a native command or a point.
  function rebaseFirst(draft:ExactPointDraftV2,preset?:CameraPreset) {
    const plane=effectiveCPlaneForPane(p.context.plane,preset);
    if(context.plane===plane)return {draft,context};
    const nextContext={...p.context,plane};
    if(draft.rebaseEmpty)return {draft:draft.rebaseEmpty(nextContext),context:nextContext};
    let rebased=definition.start(p.raw,nextContext);
    if(!rebased)return;
    for(const input of prePointOptions) {
      const next=rebased.step(input);
      if(!("step" in next)||next.points.length)return;
      rebased=next;
    }
    return {draft:rebased,context:nextContext};
  }
  function drawingPlane(draft:ExactPointDraftV2) {
    const explicit=!isDefaultWorldTopCPlane(p.context.plane);
    if(!draft.points.length)return explicit?p.context.plane:undefined;
    if(draft.planePolicy==="free")return explicit?p.context.plane:undefined;
    if(draft.planePolicy==="plane")return draft.plane??{...context.plane,origin:draft.points[0]!};
    return draft.plane??(explicit?p.context.plane:undefined);
  }
  function present(draft:ExactPointDraftV2,carriedHover?:Pt|null) {
    let lastHover=carriedHover;
    const emptyCancel=!draft.points.length&&!draft.canFinish&&EMPTY_ENTER_CANCEL.has(p.name);
    const mode:InteractiveSessionState={
      commandName:p.name,stepIndex:draft.points.length,prompt:draft.prompt,
      pickedPoints:draft.points,options:draft.options??{},selectedTargetIds:[],
      centerArcPlane:drawingPlane(draft),canFinishWithEnter:emptyCancel||(draft.canFinish??false),pickConstraint:draft.pickConstraint??{kind:"cplane"},
      exactDocumentCancel:()=>{draft.hoverInvalid?.();void native?.retire();},
      exactCurveConstruction:{
        point(point,source){if(point.every(Number.isFinite))void step({kind:"point",point},source);},
        text(text,cursor){void step(text.trim()?{kind:"text",text,cursor}:{kind:"finish"});},
        constrainPoint:draft.constrainPoint,
        hoverInvalid(){lastHover=null;draft.hoverInvalid?.();native?.hover(undefined);if(usable())p.repaintPreview?.();},
        hover(point){if(usable()){lastHover=point;draft.hover?.(point,()=>{if(usable())p.repaintPreview?.();});native?.hover(draft.previewCommand?.(point));}else native?.hover(undefined);},
        ...(p.creation?.authored?{layerAuthorityCurrent:()=>usable()}:{}),
        finish(){void step({kind:"finish"});},
        preview(point){if(!usable())return null;if(lastHover===null)return draft.acceptedPreview?.()??(draft.points.length?{curves:[],meshes:[],markers:draft.points,guideLines:[]}:null);return point.every(Number.isFinite)?draft.preview?.(point)??null:null;},
      },
    };
    const usable=()=>p.session()===mode&&sourceStillCurrent()&&!submitting;
    const makeNative=()=>draft.previewCommand&&p.paintNativePreview?createOrientedBoxDraftV2({
      current:usable,
      readOnly:true,
      paint(ghost){if(p.session()===mode)p.paintNativePreview?.(ghost);},
      async peek(base,signal){
        const owner=p.operation.active()??await p.operation.ensure(()=>usable()&&p.eligible()),lease=p.operation.current();
        if(!owner||owner!==p.operation.active()||!lease||!usable())return;
        const raw=authoredSurfaceGeometryV2(base);
        const wrapped=p.creation?.authored?p.creation.wrap(raw,lease):undefined;
        if(wrapped?.kind==="rejected")return;
        const result=await owner.controller.peekCreationDraft(lease,wrapped?.kind==="ready"?wrapped.command:raw,signal);
        if(!usable()||owner!==p.operation.active()||result.kind!=="projection")return;
        const v=result.projection;
        return {lease,bodies:v.caches,curves:v.curveCaches??[],points:v.pointCaches??[]};
      },
    }):undefined;
    let native=makeNative();
    async function step(input:ExactPointInputV2,source?:InteractiveViewportPointSource) {
      if(!usable()){if(p.creation&&!p.creation.current()&&p.session()===mode){void native?.retire();p.setSession(null);p.log("info",p.name+": the active layer or document changed. No geometry changed.");}return;}
      if(emptyCancel&&input.kind==="finish"){
        draft.hoverInvalid?.();void native?.retire();p.setSession(null);return;
      }
      const rebased=draft.points.length?{draft,context}:rebaseFirst(draft,source?.session===mode?source.pane??p.readPane?.():p.readPane?.());
      if(!rebased){p.log("info",draft.prompt);return;}
      const next=rebased.draft.step(input);
      if("error" in next){p.log("info",next.error);return;}
      if(!("command" in next)&&!("prepareRequest" in next)){
        context=rebased.context;
        if(!draft.rebaseEmpty&&!draft.points.length&&!next.points.length&&input.kind!=="point")prePointOptions.push(input);
        if(native){submitting=true;await native.retire();submitting=false;if(!usable())return;}
        // Text does not establish a new viewport ray. Keep an invalid ray
        // invalid across Undo; reuse a live ray only for an option change.
        const carry=input.kind==="text"&&next.hover&&(lastHover===null||next.points===draft.points);
        present(next,carry?lastHover:undefined);return;
      }
      // Layer/document/selection safety is checked before/after any deferred
      // open. Leave this capture owned until submission, so Escape revokes it.
      submitting=true;
      const clearNotice=slowExactCreationNotice(()=>p.session()===mode&&sourceStillCurrent(),()=>p.log("info",p.name+": "+CREATING_EXACT_GEOMETRY));
      try {
        if(native)await native.retire();
        if(p.session()!==mode||!sourceStillCurrent())return;
        const canOpen=()=>p.session()===mode&&sourceStillCurrent()&&p.eligible();
        // Only warmup is known not to have sent a document request. If it
        // fails, ensure opens once on a fresh worker; never retry open/edit.
        const existing=p.operation.active();
        if(!existing&&p.operation.warmup)await p.operation.warmup().catch(()=>{});
        const owner=existing??await p.operation.ensure(canOpen);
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
        }else command=authoredSurfaceGeometryV2(next.command);
        if(p.creation){
          const wrapped=p.creation.wrap(command,lease);
          if(wrapped.kind==="rejected"){p.log("info",p.name+": "+wrapped.reason);return;}
          command=wrapped.command;
        }
        const result=await owner.controller.execute(lease,command);
        if(p.session()!==mode)return;
        if(result.kind==="published"){
          p.setSession(null);
          p.log("result",p.name+": exact result published.");
        }else if(p.creation?.authored&&result.kind==="quarantined"){
          p.setSession(null);p.log("error",p.name+": could not verify the native commit. The document is quarantined; no automatic retry.");
        }else p.log("error",p.name+": "+(result.kind==="rejected"?(result.message??result.code):result.kind)+". No mesh fallback was used.");
      }catch{
        if(p.session()===mode){if(p.creation?.authored)p.setSession(null);p.log("error",p.name+": could not confirm the exact operation.");}
      }finally{clearNotice();submitting=false;if(p.session()===mode&&sourceStillCurrent())native=makeNative();}
    }
    p.setSession(mode);
    draft.prepareAccepted?.(()=>p.repaintPreview?.(),usable);
    if(carriedHover)mode.exactCurveConstruction?.hover?.(carriedHover);
    p.log("info",draft.prompt);
  }
  present(initial);
}
