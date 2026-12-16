import {isCertifiedRetainedDxf} from "../../cad/retainedDxfSeal";
import {runCanonical,type CanonicalPlane,type CanonicalReply,type CanonicalRequest} from "../../api/canonicalKernel";
import {createCanonicalTransaction,type CanonicalCreateContext,type CanonicalCreateHost,type CanonicalCreatePreview}
  from "./canonicalCreateTransaction";
import {canonicalExtrusionPlan,solveCanonicalExtrusion,type CanonicalExtrusionInput} from "./canonicalExtrusion";
import {mixedCanonicalIndependent} from "./canonicalArchive";
import {canonicalPart} from "./prismPilot";

type CreateBoxRequest=Extract<CanonicalRequest,{op:"createBox"}>;

/** In metres. Placement origin is the center of the bottom face in its local frame. */
export type CanonicalBoxInput=Readonly<{dims:CreateBoxRequest["dims"];placement:CanonicalPlane}>;
export type CanonicalBoxPreview=CanonicalCreatePreview;
export type CanonicalBoxContext=CanonicalCreateContext;
export type CanonicalBoxHost=CanonicalCreateHost;

function allowed({scene,layer,writable,relations}:CanonicalBoxContext) {
  const fixedReference=scene.cadLineReferences;
  const referenceCompatible=!fixedReference.length ||
    (scene.exactRegistry?.scope!=="exclusive" && isCertifiedRetainedDxf(fixedReference));
  return Boolean(writable && layer && mixedCanonicalIndependent(relations) &&
    referenceCompatible && !scene.sketchRectangleOwners.length &&
    !scene.exactRegistry?.projectBodies().exactBodies);
}

/** Instantiate once per document host. The callable Box API stays stable;
 * both creation commands share its outstanding receipt and commit boundary. */
export function createCanonicalBoxService(host:CanonicalBoxHost,
    solve:(request:CreateBoxRequest)=>Promise<CanonicalReply>=runCanonical) {
  const prepare=createCanonicalTransaction(host,allowed);
  const prepareExactBox=(input:CanonicalBoxInput)=>prepare("Exact Box",(base,shellId)=>{
    const {dims,placement}=structuredClone(input);
    if (dims.length!==3 || !dims.every(n=>Number.isFinite(n) && n>0))
      throw Error("Exact Box requires three positive dimensions in metres.");
    return {async solve(){
      const reply=await solve({op:"createBox",protocolVersion:1,unit:"m",shellId,dims,placement});
      if (!reply.ok) throw Error("Rust B-Rep: "+reply.error);
      return canonicalPart(reply,base.layer);
    }};
  });

  const prepareCanonicalExtrusion=(input:CanonicalExtrusionInput)=>prepare("Exact extrusion",(base,shellId)=>{
    if(base.scene.cadLineReferences.length)
      throw Error("Exact extrusion needs a document without retained CAD line references.");
    const plan=canonicalExtrusionPlan(input,base.scene.sceneCurves,base.profileSelection?.selectedCurveIds ?? [],shellId);
    const source=plan.source;
    const {id,kind,layer,closed}=source;
    const original=source.points.map(({x,y,z})=>({x,y,z}));
    const current=(state:CanonicalCreateContext)=>{
      const selection=state.profileSelection;
      const sourceLayers=selection?.layers.filter(l=>l.name===(layer ?? base.layer));
      return !!id && source.id===id && !!selection && selection.otherSelection===false && !selection.selectedMeshIds.length &&
        selection.selectedCurveIds.length===1 && selection.selectedCurveIds[0]===id &&
        !selection.lockedCurveIds.includes(id) && !state.scene.hiddenCurveIds.includes(id) &&
        sourceLayers?.length===1 && !sourceLayers[0]!.layerHidden && !sourceLayers[0]!.layerLocked &&
        state.scene.sceneCurves.filter(curve=>curve.id===id).length===1 && state.scene.sceneCurves.includes(source) &&
        source.kind===kind && source.layer===layer && source.closed===closed && !source.bakeSource &&
        source.points.length===original.length && source.points.every((p,i)=>{
          const q=original[i]!;
          return p.x===q.x && p.y===q.y && p.z===q.z;
        });
    };
    if (!current(base)) throw Error("Exact extrusion needs one visible, unlocked profile and no other selection.");
    return {current,solve:()=>solveCanonicalExtrusion(plan,base.layer)};
  });
  return Object.assign(prepareExactBox,{prepareCanonicalExtrusion});
}
