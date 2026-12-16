import type { RhinoOptionsState,RhinoUnitSystem } from "../types/blueprint";
import type { DocumentStore } from "./documentStore";

export const DEFAULT_MODEL_UNITS:RhinoUnitSystem="m";
export function isModelUnit(unit:unknown):unit is RhinoUnitSystem {
  return unit==="mm" || unit==="cm" || unit==="m" || unit==="ft" || unit==="in";
}

export function optionsWithModelUnits(options:RhinoOptionsState,modelUnits:RhinoUnitSystem):RhinoOptionsState {
  return options.units===modelUnits ? options : {...options,units:modelUnits};
}

/** Keep existing synchronous options readers in one place. Never copy the
 * current document unit back into device-level option storage. */
export function createModelOptionsRef(
  store:Pick<DocumentStore<unknown>,"getSnapshot">,
  prefs:Readonly<{current:RhinoOptionsState}>,
) {
  let previous:RhinoOptionsState|undefined, previousUnits:RhinoUnitSystem|undefined, result:RhinoOptionsState;
  return Object.freeze({get current() {
    const current=prefs.current, units=store.getSnapshot().modelUnits;
    if (current!==previous || units!==previousUnits) {
      result=optionsWithModelUnits(current,units);
      previous=current;
      previousUnits=units;
    }
    return result!;
  }});
}

/** The existing Options form can display the authoritative unit and route
 * an explicit change back to the document. Old rendered handlers expire. */
export function prepareModelOptionsUiChange(
  store:Pick<DocumentStore<unknown>,"session"|"revision"|"getSnapshot">,
  writeUnit:(unit:RhinoUnitSystem)=>boolean,
  writePreferences:(change:(previous:RhinoOptionsState)=>RhinoOptionsState)=>void,
) {
  const {session,revision}=store;
  return (next:RhinoOptionsState):boolean=>{
    if (store.session!==session || store.revision!==revision || !isModelUnit(next.units)) return false;
    if (next.units!==store.getSnapshot().modelUnits && !writeUnit(next.units)) return false;
    writePreferences(previous=>({...next,units:previous.units}));
    return true;
  };
}
