import type {createExactAppSessionV2,ExactV2PickSelection} from "./exactAppSessionV2";
import type {bindKernelViewportV2} from "./kernelViewportV2";
import type {KernelReadLeaseV2} from "./kernelReadProjectionV2";
import type {ExactCurvePickV2} from "../viewport/kernelReadDisplay";

type Session=Pick<ReturnType<typeof createExactAppSessionV2>,"active"|"current">;
type Ports=Readonly<{
  operation:Session;
  owner:NonNullable<ReturnType<Session["active"]>>;
  lease:KernelReadLeaseV2;
  view?:Pick<ReturnType<typeof bindKernelViewportV2>,"view"|"bodyEditSelection"|"ownsCurve">;
  authorized?:()=>boolean;
}>;

/** A read may have no native writes yet still be unsafe to present or
 * download after the document, actual renderer proof or user's selection
 * changes. Pin the owner and whole lease, not only its numeric revision. */
function readCurrent({operation,owner,lease,view,authorized}:Ports){
  const now=operation.current();
  return owner===operation.active()&&owner.controller.canSave()&&
    now?.documentId===lease.documentId&&now.revision===lease.revision&&
    view?.view.documentId===lease.documentId&&view.view.revision===lease.revision&&
    view.view.documentGraph?.status!=="unavailable"&&authorized?.()!==false;
}

export function exactCurveReadGuardV2(ports:Ports,pick:ExactCurvePickV2|undefined,
    readSelection?:()=>ExactCurvePickV2|undefined){
  return ()=>!!pick&&readSelection?.()===pick&&pick.kind==="curve"&&
    pick.documentId===ports.lease.documentId&&pick.revision===ports.lease.revision&&
    !!ports.view?.view.curveCaches?.some(cache=>cache.entityId===pick.entityId)&&
    ports.view.ownsCurve(pick)&&readCurrent(ports);
}

export function exactBodyDownloadGuardV2(ports:Ports,selection:ExactV2PickSelection|undefined,
    readSelection?:()=>ExactV2PickSelection|undefined){
  return ()=>{
    if(!selection||selection.intent!=="body"||selection.previous||!readSelection||
      readSelection()!==selection||!readCurrent(ports))return false;
    const pick=selection.pick;
    if(pick.documentId!==ports.lease.documentId||pick.revision!==ports.lease.revision)return false;
    const targets=ports.view?.bodyEditSelection(pick);
    return targets?.documentId===ports.lease.documentId&&targets.revision===ports.lease.revision&&
      targets.targets.length===1&&targets.targets[0].kind==="body"&&targets.targets[0].bodyId===pick.bodyId;
  };
}
