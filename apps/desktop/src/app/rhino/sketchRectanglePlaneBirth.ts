import {WORLD_TOP_CPLANE,type CPlaneState} from "../../viewport/cplane";

type PlaneWitness=Readonly<{frame:CPlaneState;epoch:object}>;
export type SketchRectangleBirth=Readonly<{session:object;plane:PlaneWitness}>;
const trackerOf=new WeakMap<SketchRectangleBirth,()=>PlaneWitness>();
const axes=["origin","xAxis","yAxis"] as const;
const same=(a:CPlaneState,b:CPlaneState)=>a.name===b.name&&
  axes.every(k=>a[k].length===3&&a[k].every((x,i)=>x===b[k][i]));
function seal(frame:CPlaneState):PlaneWitness {
  const copy=structuredClone(frame);
  for(const k of axes)Object.freeze(copy[k]);
  return Object.freeze({frame:Object.freeze(copy),epoch:Object.freeze({})});
}

/** A ref can replace the App CPlane ref at the host boundary. Updating the
 * same values (e.g. geometry Undo) keeps the epoch; away-and-back does not. */
export function createSketchRectangleCPlaneRef(initial:CPlaneState) {
  let value=initial, stamp=seal(initial);
  const read=()=>stamp;
  return {
    get current(){return value;},
    set current(next:CPlaneState) {
      if(!same(stamp.frame,next))stamp=seal(next);
      value=next;
    },
    read,
    begin(session:object,drawingPlane:CPlaneState|undefined):SketchRectangleBirth|undefined {
      if(!drawingPlane||!same(drawingPlane,WORLD_TOP_CPLANE)||!same(stamp.frame,WORLD_TOP_CPLANE)) return;
      const birth=Object.freeze({session,plane:stamp});
      trackerOf.set(birth,read);
      return birth;
    },
  };
}

export function currentSketchRectangleBirth(birth:SketchRectangleBirth|undefined,session:object,plane?:PlaneWitness) {
  return !!birth && birth.session===session && trackerOf.get(birth)?.()===birth.plane &&
    (!plane||plane===birth.plane);
}
