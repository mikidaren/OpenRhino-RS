import { projectArchProps } from "../../core/projectRelations";
import type { TriMeshData } from "../../types/blueprint";
import type { DocumentOwner } from "./canonicalArchive";
import type { ExactDeleteScope } from "./exactDelete";
import type { ExactDocumentRegistry } from "./exactDocument";
import { exactTargets } from "./exactTargets";
import { captureMeshTargets } from "./meshTargets";
import { MAX_EXACT_BODIES } from "./prismArchive";

type Ids={lowerShellId:string;upperShellId:string};
type Half={owner:DocumentOwner;mesh:TriMeshData};
type Scope=ExactDeleteScope;

// Capture before dispatch, never substitute the currently selected sibling on return.
export function prepareExactSplit(registry:ExactDocumentRegistry,scope:Scope,ids:Ids,z:number) {
  const {lowerShellId,upperShellId}=ids;
  const pick=captureMeshTargets(scope);
  if(!pick || pick.picked.length!==1 || registry.size>=MAX_EXACT_BODIES ||
      !exactTargets(registry,scope.sceneMeshes).eligible || lowerShellId===upperShellId ||
      [lowerShellId,upperShellId].some(id=>!id || registry.get(id) || scope.blocked.has(id) ||
        Object.prototype.hasOwnProperty.call(scope.archPropsMap,id))) return null;
  const source=pick.picked[0]!, owner=registry.get(source.id);
  if(owner?.archive.version!=="canonical" || !scope.layers.some(l=>l.name===source.layer)) return null;
  const body=owner.archive.body;
  let height=0;
  for(const vertex of body.vertices) height=Math.max(height,vertex.point[2]);
  if(!(z>0 && z<height && Number.isFinite(height))) return null;
  const selection=scope.selectedMeshIds;
  return {body,source,lowerShellId,upperShellId,z,fraction:z/height,volume:owner.volume,
    current:(live:ExactDocumentRegistry|null,s:Scope)=>live===registry &&
      selection===s.selectedMeshIds && pick.matches(s) && s.layers.some(l=>l.name===source.layer)};
}

type Plan=NonNullable<ReturnType<typeof prepareExactSplit>>;

// The kernel bridge has validated both child graphs, poses and split identity.
// Map only the two expected IDs to caches; history relations are not owners.
export function stageExactSplit(plan:Plan,registry:ExactDocumentRegistry,scope:Scope,
  parts:{lower?:Half;upper?:Half}) {
  const {source,lowerShellId,upperShellId,volume,fraction}=plan;
  if(!plan.current(registry,scope)) return null;
  const {lower,upper}=parts;
  function verified(part:Half,id:string,expected:number) {
    const {owner,mesh}=part;
    return owner.archive.version==="canonical" && owner.archive.body.shell.id===id &&
      owner.shellId===id && mesh.id===id && !mesh.bakeSource && mesh.layer===source.layer &&
      !scope.blocked.has(id) && !Object.prototype.hasOwnProperty.call(scope.archPropsMap,id) &&
      owner.triangleFaceIds.length>0 && mesh.indices.length===3*owner.triangleFaceIds.length &&
      owner.volume>0 && Math.abs(owner.volume-expected)<=volume*1e-9;
  }
  if(!lower || !upper || !verified(lower,lowerShellId,volume*fraction) ||
      !verified(upper,upperShellId,volume*(1-fraction))) return null;
  const exactRegistry=registry.withSplit(source.id,lower.owner,upper.owner);
  const sceneMeshes=scope.sceneMeshes.flatMap(m=>m===source ? [lower.mesh,upper.mesh] : [m]);
  let archPropsMap=scope.archPropsMap;
  if(Object.prototype.hasOwnProperty.call(archPropsMap,source.id)) {
    // Inherit only persistable architectural fields, never runtime links.
    const props=projectArchProps(archPropsMap,[source])[source.id]!;
    archPropsMap={...archPropsMap,[lowerShellId]:{...props},[upperShellId]:{...props}};
    delete archPropsMap[source.id];
  }
  return {exactRegistry,sceneMeshes,selectedMeshIds:[],selectedCurveIds:[],archPropsMap};
}
