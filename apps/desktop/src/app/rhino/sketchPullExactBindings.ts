import type {SubObjectSelection,TriMeshData} from "../../types/blueprint";
import type {SketchPullHost} from "../../viewport/sketchPullInput";
import type {DocumentStore} from "../documentStore";
import type {DocSnapshot} from "../types";
import type {Host} from "./exactRequest";
import {armSketchExactBoxPull,sketchExactBoxTarget} from "./sketchExactBoxPull";
import type {createSketchRectangleCPlaneRef} from "./sketchRectanglePlaneBirth";
import {createSketchRectanglePullEnrollment} from "./sketchRectanglePullEnrollment";

type Inputs=Pick<Host,"read">&{
  commit(patch:Partial<DocSnapshot>):boolean;
  log(kind:"error"|"result"|"info",message:string):void;
  store:Pick<DocumentStore<unknown>,"getSnapshot"|"authoredRectangle"|"marker">;
  plane:ReturnType<typeof createSketchRectangleCPlaneRef>;
  authorEnabled:boolean;
  resizeEnabled:boolean;
  zh:boolean;
  busy():boolean;
  authorBusy():boolean;
  geometryExtras():boolean;
  editable(source:TriMeshData):boolean;
  select(face:SubObjectSelection):void;
  clear(face:SubObjectSelection):void;
  allocate():string;
  authored(id:string):void;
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
  const enroll=o.authorEnabled?createSketchRectanglePullEnrollment({
    read({source,face}) {
      const s=o.read(),scene=o.store.getSnapshot();
      return {scene,session:s.session,revision:s.revision,marker:o.store.marker,ticket:o.store.authoredRectangle(source),
        plane:o.plane.read(),pick:face,normal:face.normal,hasAuthoringExtras:s.extras||o.geometryExtras(),
        writable:!o.authorBusy()&&!s.busy&&!s.mixed&&!s.selection.length&&!s.curveSelection.length&&
          s.face===face&&!!s.pick?.current()&&o.editable(source)};
    },
    allocateShell:o.allocate,
    async solve(request) {
      const {runCanonical}=await import("../../api/canonicalKernel");
      return runCanonical(request);
    },
    commit(patch) {
      const [old]=o.store.getSnapshot().sceneMeshes, [next]=patch.sceneMeshes??[];
      if(!old||!next||old.id===next.id||!patch.exactRegistry?.get(next.id))return false;
      const props=o.read().archPropsMap;
      if(props&&Object.prototype.hasOwnProperty.call(props,next.id))return false;
      const archPropsMap={...props};
      if(old.id&&Object.prototype.hasOwnProperty.call(archPropsMap,old.id)) {
        archPropsMap[next.id]=archPropsMap[old.id]!;
        delete archPropsMap[old.id];
      }
      if(!o.commit({...patch,archPropsMap}))return false;
      o.authored(next.id);
      const volume=patch.exactRegistry.get(next.id)!.volume;
      o.log("result",o.zh?("精确矩形实体 · "+volume+" m³"):("Rust B-Rep · "+volume+" m³ · Rectangle Push/Pull"));
      return true;
    },
  }):undefined;
  return {resize,enroll};
}
