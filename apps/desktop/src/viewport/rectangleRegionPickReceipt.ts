import type {TriMeshData} from "../types/blueprint";
type Resident = {geometry:object};
type Hit<O extends Resident> = {object:O;faceIndex?:number|null};

/** Only the actual rendered resident, geometry binding and current exact
 * mesh payload together certify an owned triangle ordinal. */
export function createRectangleRegionPickReceipts<O extends Resident>() {
  const bindings=new WeakMap<O,{source:TriMeshData;geometry:object}>();
  return {
    bind(object:O,source:TriMeshData) {
      bindings.set(object,{source,geometry:object.geometry});
    },
    front(hits:readonly Hit<O>[], current:(id:string)=>TriMeshData|undefined, locked:(id:string)=>boolean) {
      const nearest=hits[0];
      if(!nearest)return;
      const binding=bindings.get(nearest.object), triangle=nearest.faceIndex;
      if(!binding || binding.geometry!==nearest.object.geometry || binding.source!==current(binding.source.id) ||
         locked(binding.source.id) || typeof triangle!=="number" || !Number.isInteger(triangle) || triangle<0 ||
         triangle*3+2>=(binding.source.indices.length || binding.source.positions.length)) return {kind:"denied"} as const;
      return {kind:"bound",source:binding.source,triangle} as const;
    },
  };
}
