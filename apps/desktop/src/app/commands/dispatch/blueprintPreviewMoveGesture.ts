import type { InteractiveSessionState, InteractiveViewportPointFrame, InteractiveViewportPointSource, Vec3 } from "../../../types/blueprint";
import type { MeasurementUnit } from "../../../core/measurement";
import type { BlueprintPreviewMoveSession } from "../../../core/blueprint/blueprintPreviewMoveSession";
import { applyInteractiveTextInput } from "../../../rhino/interactive";
import { hasMmSuffix, moveMmGesture } from "../../exactMoveMillimetresV2";

type Point=[number,number,number];
type Draft=Pick<BlueprintPreviewMoveSession,"update"|"confirm"|"cancel">;
type Ports={
  session():InteractiveSessionState|null;
  setSession(session:InteractiveSessionState|null):void;
  generation():number;
  frameCurrent(frame:InteractiveViewportPointFrame):boolean;
  cursor():Point;
  report(message:string):void;
};
const vector=(a:Point,b:Point):Vec3=>({x:b[0]-a[0],y:b[1]-a[1],z:b[2]-a[2]});

/** Use the normal Rhino two-point command without authoring a render-mesh id.
 * The staged native session is the sole owner of graph or document publication. */
export function createBlueprintPreviewMoveGesture(ports:Ports){
  type Active={draft:Draft;frame:InteractiveViewportPointFrame;generation:number;
    units:MeasurementUnit;session:InteractiveSessionState;
    base?:Point;cursor?:Point;finishing:boolean};
  let active:Active|undefined;
  function close(a:Active,cancel:boolean){
    if(active!==a)return;
    active=undefined;
    if(cancel)a.draft.cancel();
    if(ports.session()===a.session)ports.setSession(null);
  }
  function current(a:Active){
    if(active!==a)return false;
    if(ports.session()===a.session&&ports.generation()===a.generation&&ports.frameCurrent(a.frame))return true;
    close(a,true);return false;
  }
  function prompt(a:Active){return a.base?"Move: destination point":"Move: base point";}
  function point(a:Active,p:Point){
    if(!current(a)||a.finishing||!p.every(Number.isFinite))return;
    if(!a.base){a.base=[...p];install(a);return;}
    void finish(a,vector(a.base,p));
  }
  async function finish(a:Active,delta:Vec3){
    if(!current(a)||a.finishing)return;
    if(!delta.x&&!delta.y&&!delta.z){close(a,true);return;}
    a.finishing=true;
    // A click at the current hover displacement reuses the already painted
    // native output; a different click stages and paints its final packet.
    try{
      if(!await a.draft.update(delta)){if(current(a))ports.report("Move: pick another destination or Esc.");return;}
      if(!current(a))return;
      const committed=await a.draft.confirm();
      close(a,false);
      if(!committed)ports.report("Move: no confirmed change.");
    }catch(error){
      if(active===a){close(a,true);ports.report(error instanceof Error?"Move: "+error.message:"Move: edit failed.");}
    }finally{a.finishing=false;}
  }
  function input(a:Active,raw:string){
    if(!current(a)||a.finishing)return true;
    if(!raw.trim()){if(a.base&&a.cursor)point(a,a.cursor);else ports.report(prompt(a));return true;}
    if(hasMmSuffix(raw)){
      const parsed=moveMmGesture(raw,a.base,ports.cursor(),a.units,true);
      if(typeof parsed==="string")ports.report("Move: "+parsed);
      else if("base" in parsed)point(a,parsed.base);
      else{const [x,y,z]=parsed.delta.map(([n,d])=>Number(n)/Number(d));
        if([x,y,z].every(Number.isFinite))void finish(a,{x:x!,y:y!,z:z!});}
      return true;
    }
    // Stock Move's numeric/relative parser returns only a displacement. No
    // scene geometry is supplied or transformed by the legacy path.
    const text=a.base&&raw.includes(",")?raw.trim().replace(/^w(?=\s*[+-]?[\d.])/i,"")
      .replace(/^r(?=\s*[+-]?[\d.])/i,"@"):raw;
    // Relative input is already a displacement. Parse around zero so a
    // survey-scale base does not round away its typed precision.
    const session=a.base&&text.trimStart().startsWith("@")?{...a.session,pickedPoints:[[0,0,0] as Point]}:a.session;
    const result=applyInteractiveTextInput(session,text,ports.cursor(),"Default",[],a.units);
    if(result.transformAction?.kind==="move"&&result.transformAction.translate){
      const [x,y,z]=result.transformAction.translate;void finish(a,{x,y,z});
    }else if(result.session?.pickedPoints.length===1&&!a.base)point(a,result.session.pickedPoints[0]!);
    else{
      if(a.base&&result.session?.pickedPoints.length===0){
        a.base=undefined;a.cursor=undefined;
        void a.draft.update({x:0,y:0,z:0});
        install(a);
      }
      if(result.logMessage)ports.report(result.logMessage);
    }
    return true;
  }
  function install(a:Active){
    const state:InteractiveSessionState={commandName:"Move",stepIndex:a.base?1:0,
      prompt:prompt(a),options:{},pickedPoints:a.base?[a.base]:[],pickConstraint:{kind:"cplane"},
      canFinishWithEnter:!!a.base,selectedTargetIds:[],viewportPointFrame:a.frame,
      exactDocumentPoint(p,source?:InteractiveViewportPointSource){
        if(a.session===state&&source?.session===state&&source.generation===a.generation&&source.frame===a.frame)point(a,p);
      },exactDocumentFinish(){if(a.session===state&&a.base&&a.cursor)point(a,a.cursor);},
      exactDocumentText(raw){return a.session!==state||input(a,raw);},
      exactDocumentCancel(){if(a.session===state)close(a,true);}};
    a.session=state;ports.setSession(state);
  }
  return {
    start(draft:Draft,frame:InteractiveViewportPointFrame,units:MeasurementUnit){
      if(active)close(active,true);
      if(ports.session())return false;
      const a:Active={draft,frame,units,generation:ports.generation(),session:null!,finishing:false};
      active=a;install(a);ports.report(prompt(a));return true;
    },
    owns(){return !!active&&current(active);},
    hover(p:Point|null){const a=active;if(!a||!current(a)||a.finishing||!a.base)return false;
      if(p?.every(Number.isFinite)){a.cursor=[...p];void a.draft.update(vector(a.base,p));}
      else{a.cursor=undefined;void a.draft.update({x:0,y:0,z:0});}return true;},
    cancel(){if(!active)return false;close(active,true);return true;},
  };
}
