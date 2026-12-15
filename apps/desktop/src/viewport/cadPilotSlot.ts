import type { CadDisplayPilot } from "./cadDisplayPilot";
import type { SelectedCadCurveBatch } from "./selectedCadCurveBatch";

type Source=Parameters<SelectedCadCurveBatch["replace"]>[0];
export type CadPilotSlot={
  allowed:boolean;
  annotations?:readonly {kind:string;selected?:boolean}[];
  ordinaryAnnotations:boolean;
  curveSource?:Source;
  selection?:readonly string[];
  state:"idle"|"loading"|"ready"|"retired";
  pilot?:CadDisplayPilot;
};

export const newCadPilotSlot=():CadPilotSlot=>({allowed:false,ordinaryAnnotations:false,state:"idle"});

export function releaseCadPilotSlot(slot:CadPilotSlot) {
  slot.state="retired";
  slot.pilot?.dispose();
  slot.pilot=undefined;
  slot.curveSource=undefined;
  slot.selection=undefined;
  slot.annotations=undefined;
}

export function loadCadPilotSlot(slot:CadPilotSlot,
  load:()=>Promise<{createCadDisplayPilot:()=>CadDisplayPilot}>, invalidate:()=>void) {
  if(slot.state!=="idle")return;
  slot.state="loading";
  void load().then(module=>{
    if(slot.state!=="loading")return;
    const pilot=module.createCadDisplayPilot();
    slot.pilot=pilot;
    pilot.curves.replace(slot.curveSource);
    if(slot.selection)pilot.curves.applySelection(slot.selection);
    slot.state="ready";
    // One paint for a just-loaded opt-in module, not a polling redraw.
    invalidate();
  }).catch(()=>releaseCadPilotSlot(slot));
}
