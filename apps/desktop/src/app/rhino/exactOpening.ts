import type { OpenRectThroughRequest } from "../../api/canonicalKernel";
import type { ExactScope } from "./exactRequest";
import { exactTargets } from "./exactTargets";

export const openingUsage = "Ctrl+Shift+click the top cap of a canonical solid → ExactOpenRect 1,1 2,2 Preview (ordered local XY in metres; up to two separate rectangular openings).";

function corner(text: string): [number,number] | undefined {
  const parts=text.split(",");
  if (parts.length!==2 || !parts.every(s=>/^[+-]?(?:\d+(?:\.\d*)?|\.\d+)$/.test(s) && Number.isFinite(Number(s)))) return;
  return [Number(parts[0]),Number(parts[1])];
}

export function prepareOpening(text:string, read:()=>ExactScope) {
  const syntax=/^ExactOpenRect\s+(\S+)\s+(\S+)\s+Preview$/i.exec(text);
  if (!syntax) return;
  const localMin=corner(syntax[1]), localMax=corner(syntax[2]);
  if (!localMin || !localMax || localMin[0]>=localMax[0] || localMin[1]>=localMax[1]) return;

  const start=read();
  const {session, revision, registry, meshes, face, pick, layers, selection, curveSelection} = start;
  if (!registry || !pick || face?.kind!=="face" || face.controlComponent) return;
  const targets=exactTargets(registry,meshes,face.meshId);
  const {owner,source}=targets;
  if (!targets.eligible || !source || owner?.archive.version!=="canonical") return;
  const {body}=owner.archive, {shellId}=owner, faceId=body.shell.topFace;
  const layer=source.layer;
  const current=()=>{
    const s=read();
    const matches=s.layers.filter(l=>l.name===layer);
    return s.session===session && s.revision===revision && s.registry===registry && s.meshes===meshes &&
      !s.busy && !s.mixed && !s.extras && !s.curves.length &&
      s.selection===selection && !selection.length && s.curveSelection===curveSelection && !curveSelection.length &&
      s.layers===layers && matches.length===1 && !matches[0].layerHidden && !matches[0].layerLocked &&
      !s.hidden.includes(shellId) && !s.locked.includes(shellId) && !s.deleted.includes(shellId) &&
      s.face===face && s.pick===pick && pick.current() && face.meshId===shellId &&
      face.triangleIndices.length>0 && face.triangleIndices.every(i=>Number.isInteger(i) && owner.triangleFaceIds[i]===faceId);
  };
  if (!current()) return;
  const input:OpenRectThroughRequest={protocolVersion:1,unit:"m",op:"openRectThrough",
    body,shellId,faceId,localMin,localMax};
  return {input,targets,current,layer,volume:owner.volume};
}
