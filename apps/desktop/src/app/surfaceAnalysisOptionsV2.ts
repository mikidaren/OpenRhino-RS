import type { InteractiveSessionState } from "../types/blueprint";

const choices=["Zebra","Gaussian","Mean","Minimum","Maximum","Off"] as const;
export type SurfaceAnalysisChoiceV2=typeof choices[number];

export const isSurfaceAnalysisCommandV2=(name:string)=>name==="Zebra"||name==="ZebraOff"||
  name==="CurvatureAnalysis"||name==="CurvatureAnalysisOff";

export function surfaceAnalysisChoiceV2(name:string,raw:string):SurfaceAnalysisChoiceV2|undefined {
  const option=raw.trim().replace(/^_?(?:type|mode)\s*=\s*/i,"").replace(/^_/,"").toLowerCase();
  if(name.endsWith("Off")||option==="off"||option==="zebraoff"||option==="curvatureanalysisoff")return "Off";
  if(!option)return name==="Zebra"?"Zebra":"Gaussian";
  if(option==="min")return "Minimum";
  if(option==="max")return "Maximum";
  return choices.find(v=>v.toLowerCase()===option);
}

/** Live display controls borrow the command bar, not a geometry pick or write transaction. */
export function beginSurfaceAnalysisOptionsV2(initial:SurfaceAnalysisChoiceV2,p:{
  session():InteractiveSessionState|null;setSession(next:InteractiveSessionState|null):void;
  apply(choice:SurfaceAnalysisChoiceV2):void;report(message:string):void;
}) {
  function show(choice:SurfaceAnalysisChoiceV2) {
    const alive=()=>p.session()===mode;
    const close=()=>{if(alive())p.setSession(null);};
    const mode:InteractiveSessionState={
      commandName:choice==="Zebra"?"Zebra":"CurvatureAnalysis",
      prompt:"Surface analysis: choose a display mode, Off, or Enter to close the controls.",
      options:Object.fromEntries(choices.map(key=>[key,key===choice?"Active":key==="Off"?"Clear":"Show"])),
      pickedPoints:[],selectedTargetIds:[],stepIndex:0,pickConstraint:{kind:"cplane"},canFinishWithEnter:true,
      exactDocumentFinish:close,exactDocumentCancel:close,
      exactDocumentText(raw){
        if(!alive())return false;
        if(!raw.trim()){close();return true;}
        const next=surfaceAnalysisChoiceV2(mode.commandName,raw);
        if(!next){p.report("Choose Zebra, Gaussian, Mean, Minimum, Maximum, or Off.");return true;}
        if(next==="Off")close();else show(next);
        p.apply(next);
        return true;
      },
    };
    p.setSession(mode);
  }
  show(initial);
}
