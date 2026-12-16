import {isCertifiedRetainedDxf} from "../../cad/retainedDxfSeal";
import {runCanonical,type CanonicalPlane,type CanonicalReply,type CanonicalRequest} from "../../api/canonicalKernel";
import {createCanonicalTransaction,type CanonicalCreateContext,type CanonicalCreateHost,type CanonicalCreatePreview}
  from "./canonicalCreateTransaction";
import {canonicalExtrusionPlan,sameExtrusionSelection,solveCanonicalExtrusion,type CanonicalExtrusionInput} from "./canonicalExtrusion";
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
    const plan=canonicalExtrusionPlan(input,base.scene.sceneCurves,base.profileSelection?.selectedCurveIds ?? [],shellId);
    const sources=plan.sources.map(source=>{
      const {kind,layer,closed}=source;
      return {source,id:source.id!,kind,layer,closed,points:source.points.map(({x,y,z})=>({x,y,z}))};
    });
    const sourceLayer=sources[0]!.layer ?? base.layer;
    if (sources.some(s=>(s.layer ?? base.layer)!==sourceLayer))
      throw Error("Exact extrusion needs its profiles on the same visible, unlocked layer.");
    const ids=sources.map(s=>s.id);
    const current=(state:CanonicalCreateContext)=>{
      const selection=state.profileSelection;
      const sourceLayers=selection?.layers.filter(l=>l.name===sourceLayer);
      return !!selection && selection.otherSelection===false && !selection.selectedMeshIds.length &&
        sameExtrusionSelection(ids,selection.selectedCurveIds) &&
        sourceLayers?.length===1 && !sourceLayers[0]!.layerHidden && !sourceLayers[0]!.layerLocked &&
        sources.every(({source,id,kind,layer,closed,points})=>{
          const matches=state.scene.sceneCurves.filter(curve=>curve.id===id);
          return !selection.lockedCurveIds.includes(id) && !state.scene.hiddenCurveIds.includes(id) &&
            matches.length===1 && matches[0]===source && source.kind===kind &&
            source.layer===layer && source.closed===closed && !source.bakeSource &&
            source.points.length===points.length && source.points.every((p,i)=>{
              const q=points[i]!;
              return p.x===q.x && p.y===q.y && p.z===q.z;
            });
        });
    };
    if (!current(base)) throw Error(sources.length===1
      ? "Exact extrusion needs one visible, unlocked profile and no other selection."
      : "Exact extrusion needs two visible, unlocked profiles and no other selection.");
    return {current,solve:()=>solveCanonicalExtrusion(plan,base.layer)};
  });
  return Object.assign(prepareExactBox,{prepareCanonicalExtrusion});
}
