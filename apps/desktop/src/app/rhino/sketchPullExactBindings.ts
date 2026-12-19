import type {SubObjectSelection} from "../../types/blueprint";
import type {SketchPullHost} from "../../viewport/sketchPullInput";
import type {DocSnapshot} from "../types";
import type {Host} from "./exactRequest";
import {armSketchExactBoxPull,sketchExactBoxTarget} from "./sketchExactBoxPull";

type Inputs=Pick<Host,"read">&{
  commit(patch:Partial<DocSnapshot>):boolean;
  log(kind:"error"|"result"|"info",message:string):void;
  resizeEnabled:boolean;
  zh:boolean;
  busy():boolean;
  select(face:SubObjectSelection):void;
  clear(face:SubObjectSelection):void;
};

/** Share the existing viewport P compositor, without defaulting either
 * backend or changing the independent ordinary/mixed route. */
export function createSketchPullExactBindings(o:Inputs) {
  const resize:Pick<SketchPullHost,"beginExact"|"exactTarget">={
    beginExact(viewReady) {
      if(!viewReady||o.busy())return false;
      if(!o.resizeEnabled) {
        o.log("info",o.zh?"本版本精确实体请使用 ExactResize。":"Use ExactResize for an exact solid in this build.");
        return false;
      }
      return true;
    },
    exactTarget(face,source,viewCurrent) {
      if(!sketchExactBoxTarget(o.read(),face,source))return;
      o.select(face);
      const lease=armSketchExactBoxPull({read:o.read,log:o.log,commit:o.commit},face,source,viewCurrent);
      if(!lease)o.clear(face);
      return lease;
    },
  };
  return {resize};
}
