import type { RhinoOptionsState, SubObjectSelection, TriMeshData } from "../../types/blueprint";
import type { InteractionProfile } from "../../viewport/interactionProfile";
import type { captureFacePick, PushPullEdit } from "./pushPullEdit";
import type {SketchRectanglePullClaim,SketchRectanglePullEnrollment} from "./sketchRectanglePullEnrollment";

export interface SketchPullScope {
  profile: InteractionProfile;
  session: object;
  revision: number;
  registry: object | null;
  isOrdinary?(source:TriMeshData):boolean;
  busy: boolean; // Other commands, previews, or incompatible object owners.
  mode: RhinoOptionsState["modelingAids"]["pushPullMode"];
  face: SubObjectSelection | null;
  pick: ReturnType<typeof captureFacePick>;
}

type Preview = Readonly<ReturnType<PushPullEdit["preview"]>>;
type Target = {
  pick: NonNullable<SketchPullScope["pick"]>;
  edit: PushPullEdit;
  shown?: Extract<Preview, { kind: "shell" }>;
};

// Arming never executes PushPull, even with a face already selected. Use
// signed model distances, not cursor pixels. The existing synchronous
// commitFaceEdit host remains the only authority to publish and record Undo.
export function armSketchPushPull(
  read: () => SketchPullScope,
  commitFaceEdit: (edit: PushPullEdit, distance: number, extrude: boolean) => void,
  enrollRectangle?:SketchRectanglePullEnrollment,
) {
  const start = read();
  const { session, revision, mode } = start;
  const eligible = (s: SketchPullScope) =>
    s.profile === "sketchup" && !s.busy && s.registry === start.registry &&
    (s.registry===null || !!s.isOrdinary) &&
    s.session === session && s.revision === revision && s.mode === mode;
  if (!eligible(start)) return;
  const ordinary=(s:SketchPullScope,source:TriMeshData)=>s.isOrdinary?.(source)??s.registry===null;

  let target: Target | undefined;
  let closed = false;
  function cancel() {
    closed = true;
    target?.edit.cancel();
    target = undefined;
  }
  function current() {
    if (closed) return;
    const s = read();
    if (!eligible(s) || (target && (s.pick !== target.pick || s.face !== target.edit.face || !target.edit.isCurrent()))) {
      cancel();
      return;
    }
    return s;
  }

  const veto=new WeakSet<TriMeshData>();
  // Optional handoff from the viewport. The legacy selector below never
  // claims a positively enrolled target, even if the caller skips this offer.
  function offerRectangleExact(hit:TriMeshData,viewCurrent:()=>boolean):SketchRectanglePullClaim {
    if(!enrollRectangle)return {kind:"ordinary"};
    const s=current();
    if(!s?.face||!s.pick||s.face.meshId!==hit.id||s.face.kind!=="face"||s.face.controlComponent||
       target||veto.has(hit)||!ordinary(s,hit))return {kind:"blocked"};
    const claim=enrollRectangle({source:hit,face:s.face},()=>{
      const now=read();
      return viewCurrent()&&eligible(now)&&now.face===s.face&&now.pick===s.pick&&
        !!now.pick?.current()&&ordinary(now,hit);
    });
    if(claim.kind!=="ordinary")veto.add(hit);
    if(claim.kind==="exact")closed=true; // The returned lease owns P now.
    return claim;
  }

  function select(hit: TriMeshData) {
    const s = current();
    if (!s?.face || !s.pick || !ordinary(s,hit) || veto.has(hit) || target || s.face.kind !== "face" || s.face.controlComponent) return false;
    if (enrollRectangle?.isEnrolled({source:hit,face:s.face}))return false;
    const edit = s.pick(s.face, mode === "extrude", hit, true);
    if (!edit?.supportsShellPreview) {
      edit?.cancel();
      return false;
    }
    target = { pick: s.pick, edit };
    return true;
  }

  function preview(distance: number | null): Preview | undefined {
    if (!current() || !target) return;
    target.shown = undefined;
    if (distance === null) return; // Missing projection or new sample pending.
    // Each paint has its own receipt even when geometry is cached by distance.
    const next = Object.freeze({ ...target.edit.preview(distance) });
    if (next.kind === "shell") target.shown = next;
    return next;
  }

  function confirm(shown?: Preview) {
    const s=current();
    if (!s || !target || !shown || target.shown !== shown || !ordinary(s,target.edit.source)) return false;
    const { edit } = target;
    closed = true;
    target = undefined;
    try { commitFaceEdit(edit, shown.distance, edit.extrude); }
    finally { edit.cancel(); }
    return true; // Confirmation consumed, not an assertion about publication.
  }

  return {
    select, offerRectangleExact, preview, confirm, cancel,
    get phase() { return !current() ? "closed" : !target ? "pick" : target.shown ? "ready" : "move"; },
  };
}
