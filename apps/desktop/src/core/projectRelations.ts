import type { ArchObjectProps, TriMeshData } from "../types/blueprint";

/** This index is always derived. Never let last-write-wins move a member
 * to a different instance on open, after Undo, or during strict Save. */
export function blockMemberIndex(instances: readonly {id:string; objectIds:readonly string[]}[]) {
  const index = new Map<string,string>();
  const ids = new Set<string>();
  for (const instance of instances) {
    if (!instance.id?.trim() || ids.has(instance.id)) throw Error("blockInstances: duplicate or missing instance ID");
    ids.add(instance.id);
    for (const member of instance.objectIds) {
      if (!member?.trim() || index.has(member)) throw Error("blockInstances: duplicate or invalid member " + member);
      index.set(member,instance.id);
    }
  }
  return index;
}

/** Check compatibility aliases before the legacy reader removes duplicates.
 * Keep accepting legacy instanceId/memberIds-only entries. */
export function validateBlockMembers(raw:unknown) {
  if (raw === undefined) return;
  if (!Array.isArray(raw)) throw Error("blockInstances: expected an array");
  const rows = raw.map((row,i) => {
    const path = "blockInstances["+i+"]";
    const members = row?.objectIds ?? row?.memberIds;
    if (!Array.isArray(members) || members.some(id=>typeof id !== "string"))
      throw Error(path+".objectIds: expected member IDs");
    if (row.memberIds !== undefined && (!Array.isArray(row.memberIds) ||
        row.memberIds.length !== members.length || members.some((id,j)=>id !== row.memberIds[j])))
      throw Error(path+".memberIds: conflicting aliases");
    if (row.id !== undefined && row.instanceId !== undefined && row.id !== row.instanceId)
      throw Error(path+".instanceId: conflicting aliases");
    return {id:row.id ?? row.instanceId ?? "block-"+(i+1),objectIds:members};
  });
  blockMemberIndex(rows);
}

/** A document owns only formal mesh properties. Preview/cache entries and
 * deleted IDs must not transfer into a subsequent document or download. */
export function projectArchProps(raw:unknown,meshes:readonly TriMeshData[]): Record<string,ArchObjectProps> {
  if (raw === undefined) return {};
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) throw Error("archPropsMap: expected an object");
  const pairs: [string,ArchObjectProps][] = [];
  for (const {id} of meshes) {
    if (!Object.prototype.hasOwnProperty.call(raw,id)) continue;
    const props = (raw as Record<string,ArchObjectProps>)[id];
    if (!props || typeof props !== "object" || Array.isArray(props)) throw Error("archPropsMap."+id+": invalid record");
    const path = "archPropsMap."+id+".";
    const {category,level,mark,comments,materialId,baseOffset,topOffset} = props;
    for (const key of ["category","level","mark","comments","materialId"] as const) {
      if (typeof props[key] !== "string") throw Error(path+key+": expected string");
    }
    for (const key of ["baseOffset","topOffset"] as const) {
      if (!Number.isFinite(props[key])) throw Error(path+key+": invalid number");
    }
    const copy:ArchObjectProps = {category,level,mark,comments,materialId,baseOffset,topOffset};
    for (const key of ["phase","customColor","customMaterialName"] as const) {
      const value = props[key];
      if (value === undefined) continue;
      if (typeof value !== "string") throw Error(path+key+": expected string");
      if (key === "customMaterialName" && (!value.trim() || value.length > 100 || /[\u0000-\u001f\u007f]/.test(value)))
        throw Error(path+key+": invalid material name");
      Object.assign(copy,{[key]:value});
    }
    for (const key of ["customOpacity","customMetalness","customRoughness"] as const) {
      const value = props[key];
      if (value === undefined) continue;
      if (!Number.isFinite(value)) throw Error(path+key+": invalid number");
      copy[key] = value;
    }
    pairs.push([id,copy]);
  }
  return Object.fromEntries(pairs);
}
