import type {createExactInteractionSelectionV2} from "./exactInteractionSelectionV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";

export type ExactGroupGraphV2=Extract<KernelReadProjectionV2["documentGraph"],{status:"ready"}>;
type Group=ExactGroupGraphV2["groups"][number];
type Root=ExactGroupGraphV2["objects"][number]|ExactGroupGraphV2["instances"][number];
type GroupEdit =
  | {op:"group";id:string;name:string;members:string[]}
  | {op:"ungroup";id:string};
type Prepared={kind:"ready";edit:{kind:"group";edit:GroupEdit}} | {kind:"refused";reason:string};
type Snapshot=ReturnType<ReturnType<typeof createExactInteractionSelectionV2>["get"]>;

function indexGroups(g:ExactGroupGraphV2) {
  const groups=new Map(g.groups.map(group=>[group.id,group]));
  const rowsById=new Map<string,Root>([...g.objects,...g.instances].map(r=>[r.id,r]));
  const roots=g.objects.filter(r=>r.owner.kind==="model");
  const entityById=new Map([...roots.map(r=>[r.id,r.entityId] as const),
    ...g.instances.filter(r=>r.owner.kind==="model").map(r=>[r.id,r.id] as const)]);
  const idByEntity=new Map([...entityById].map(([id,entity])=>[entity,id]));
  const parents=new Map<string,Group[]>();
  for(const group of g.groups)for(const id of group.members){
    const memberships=parents.get(id);
    if(memberships)memberships.push(group);
    else parents.set(id,[group]);
  }
  function leaves(group:Group) {
    const result=new Set<string>(),visited=new Set<string>();
    const visit=(id:string)=>{
      if(visited.has(id))return;
      visited.add(id);
      const child=groups.get(id);
      if(child)child.members.forEach(visit);
      else result.add(id);
    };
    visit(group.id);
    return result;
  }
  function ancestors(ids:Iterable<string>) {
    const result=new Set<Group>();
    const visit=(id:string)=>parents.get(id)?.forEach(group=>{
      if(result.has(group))return;
      result.add(group);visit(group.id);
    });
    for(const id of ids)visit(id);
    return result;
  }
  const outermost=(gs:Iterable<Group>)=>{
    const included=new Set(gs);
    return [...included].filter(g=>![...ancestors([g.id])].some(p=>included.has(p)));
  };
  const complete=(ids:Set<string>)=>[...ancestors(ids)].filter(g=>{
    const members=leaves(g);
    return members.size>0&&[...members].every(id=>ids.has(id));
  });
  return {groups,rowsById,entityById,idByEntity,leaves,ancestors,outermost,complete};
}
const indices=new WeakMap<ExactGroupGraphV2,ReturnType<typeof indexGroups>>();
function groupIndex(g:ExactGroupGraphV2){
  let value=indices.get(g);
  if(!value){value=indexGroups(g);indices.set(g,value);}
  return value;
}
const fold=(s:string)=>s.trim().toLowerCase();
const refused=(reason:string):Prepared=>({kind:"refused",reason});
const uuid=/^[a-f0-9]{8}(?:-[a-f0-9]{4}){3}-[a-f0-9]{12}$/;

export function prepareExactGroupEditV2(name:"Group"|"Ungroup",graph:ExactGroupGraphV2,selectionObjectIds:readonly string[],
    options:Record<string,string>={},mint:()=>string=()=>crypto.randomUUID()):Prepared {
  const index=groupIndex(graph), ids=new Set(selectionObjectIds);
  if(!ids.size||ids.size!==selectionObjectIds.length||
    [...ids].some(id=>!index.entityById.has(id)))return refused("Select visible whole native objects before editing group membership.");
  const requested=Object.entries(options).find(([key])=>["name","group"].includes(fold(key)))?.[1].trim();
  const completed=index.complete(ids);
  if(name==="Ungroup"){
    const candidates=requested?completed.filter(g=>fold(g.name)===fold(requested)):index.outermost(completed).filter(g=>index.leaves(g).size===ids.size);
    if(candidates.length!==1)return refused("Select one complete exact group to ungroup.");
    return {kind:"ready",edit:{kind:"group",edit:{op:"ungroup",id:candidates[0].id}}};
  }
  const layers=new Map(graph.layers.map(row=>[row.id,row]));
  const editable=(id:string)=>{
    const row=index.rowsById.get(id)!;
    if(row.mode!=="normal")return false;
    for(let cursor:string|null=row.layer;cursor!==null;){
      const layer=layers.get(cursor);
      if(!layer?.visible||layer.locked)return false;
      cursor=layer.parent;
    }
    return true;
  };
  if([...ids].some(id=>!editable(id)))return refused("Hidden or locked objects cannot be grouped.");
  const roots=index.outermost(completed), consumed=new Set(roots.flatMap(g=>[...index.leaves(g)]));
  const members=[...roots.map(g=>g.id),...selectionObjectIds.filter(id=>!consumed.has(id))];
  if(members.length<2)return refused("Select two or more distinct objects or groups.");
  const names=new Set(graph.groups.map(g=>fold(g.name)));
  let next=1;
  while(names.has(fold("Group "+String(next).padStart(2,"0"))))next++;
  const groupName=requested||"Group "+String(next).padStart(2,"0");
  if(groupName.length>128||/[\x00-\x1f\x7f]/.test(groupName)||names.has(fold(groupName)))
    return refused("Use a unique group name of at most 128 characters.");
  const id=mint();
  if(!uuid.test(id)||id==="00000000-0000-0000-0000-000000000000"||
    [graph.groups,graph.objects,graph.instances,graph.layers,graph.materials,graph.definitions].some(rows=>rows.some(row=>row.id===id)))
    return refused("Could not reserve a new native group ID.");
  return {kind:"ready",edit:{kind:"group",edit:{op:"group",id,name:groupName,members}}};
}

export function exactWholeSelectionEntityIdsV2(snapshot:Snapshot,view:KernelReadProjectionV2|undefined):string[] {
  if(!view||snapshot.view!==view||snapshot.subObjects?.length||snapshot.body?.intent==="subObject")return [];
  const ids=[...(snapshot.group?.points?.map(p=>p.entityId)??[]),...(snapshot.group?.bodies?.map(p=>p.bodyId)??[]),...(snapshot.group?.curves?.map(p=>p.entityId)??[]),
    ...(snapshot.body?[snapshot.body.pick.bodyId]:[]),...(snapshot.curve?[snapshot.curve.entityId]:[]),
    ...(snapshot.drawingOccurrences??[])];
  return [...new Set(ids)];
}

/** Resolve root occurrences and nested group membership from the committed document
 * only. This maps IDs, not edit proofs; the renderer authenticates expanded hits. */
/** Each result remains an all-or-nothing expansion of one hit's exact group scope.
 * Equal parent-group sets share one expansion; overlapping groups with different
 * parent sets remain independent. This avoids re-expanding a large group's
 * thousands of leaves for every marquee hit without accepting partial groups. */
export function exactGroupPickSetsV2(view:KernelReadProjectionV2,hits:readonly string[],editingId?:string):readonly (readonly string[])[] {
  if(view.documentGraph?.status!=="ready"||!view.documentGraph.groups.length)return [...new Set(hits)].map(hit=>[hit]);
  const index=groupIndex(view.documentGraph),scope=editingId?index.groups.get(editingId):undefined;
  const result:string[][]=[],seen=new Set<string>();
  const emit=(key:string,ids:Iterable<string>)=>{
    if(seen.has(key))return;
    seen.add(key);result.push([...ids]);
  };
  const entities=(groups:readonly Group[])=>{
    const ids=new Set<string>();
    for(const group of groups)for(const member of index.leaves(group)){
      const entity=index.entityById.get(member);if(entity)ids.add(entity);
    }
    return ids;
  };
  if(scope){
    const allowed=index.leaves(scope),childByMember=new Map<string,Group>();
    // The previous scoped pick chooses the first direct child group containing
    // a leaf in authored scope order; preserve that behavior for overlaps.
    for(const id of scope.members){
      const child=index.groups.get(id);if(!child)continue;
      for(const member of index.leaves(child))if(!childByMember.has(member))childByMember.set(member,child);
    }
    for(const hit of hits){
      const objectId=index.idByEntity.get(hit);if(!objectId||!allowed.has(objectId))continue;
      const child=childByMember.get(objectId);
      const key=child?"group:"+child.id:"root:"+hit;
      if(!seen.has(key))emit(key,child?entities([child]):[hit]);
    }
    return result;
  }
  for(const hit of hits){
    const objectId=index.idByEntity.get(hit);
    const parents=objectId?index.outermost(index.ancestors([objectId])):[];
    if(!parents.length){emit("root:"+hit,[hit]);continue;}
    // Include the first-encountered complete group set once. JSON array encoding
    // prevents ambiguous concatenations; only group IDs, not all member IDs,
    // are used for the dedup key.
    const key="groups:"+JSON.stringify(parents.map(group=>group.id).sort());
    if(!seen.has(key))emit(key,entities(parents));
  }
  return result;
}

export function exactGroupEntityIdsV2(view:KernelReadProjectionV2,hits:readonly string[],editingId?:string):string[] {
  return [...new Set(exactGroupPickSetsV2(view,hits,editingId).flat())];
}

function exactSelectedGroup(view:KernelReadProjectionV2,entityIds:readonly string[],editingId?:string) {
  if(!entityIds.length||view.documentGraph?.status!=="ready")return;
  const index=groupIndex(view.documentGraph);
  const ids=new Set(entityIds.flatMap(entity=>index.idByEntity.get(entity)??[]));
  if(ids.size!==entityIds.length)return;
  if(editingId){
    const scope=index.groups.get(editingId);
    if(!scope)return;
    const candidates=scope.members
      .map(id=>index.groups.get(id))
      .filter((g):g is Group=>!!g&&index.leaves(g).size===ids.size&&[...index.leaves(g)].every(m=>ids.has(m)));
    if(candidates.length===1)return {group:candidates[0],memberCount:ids.size};
    return;
  }
  const candidates=index.outermost(index.complete(ids)).filter(g=>index.leaves(g).size===ids.size);
  if(candidates.length===1)return {group:candidates[0],memberCount:ids.size};
}
export function exactGroupInspectorSummaryV2(view:KernelReadProjectionV2|undefined,entityIds:readonly string[],editingId?:string) {
  const selected=view?exactSelectedGroup(view,entityIds,editingId):undefined;
  if(selected)return {name:selected.group.name,memberCount:selected.memberCount};
}

export type ExactGroupEditStateV2 = Readonly<{
  groupId: string;
  name: string;
  breadcrumb: string;
  activeEntityIds: ReadonlySet<string>;
  activeInstanceIds: ReadonlySet<string>;
}>;

export function createExactGroupInteractionV2(){
  let context:{documentId:string;stack:string[]}|undefined;
  const listeners=new Set<()=>void>();
  const notify=()=>{for(const l of listeners)l();};
  const validStack=(view:KernelReadProjectionV2|undefined)=>{
    if(!context||view?.documentId!==context.documentId||view.documentGraph?.status!=="ready"){
      if(context){context=undefined;notify();}
      return [];
    }
    const groups=view.documentGraph.groups;
    const filtered=context.stack.filter(id=>groups.some(g=>g.id===id));
    if(!filtered.length){
      context=undefined;notify();
      return [];
    }
    if(filtered.length!==context.stack.length){context={documentId:context.documentId,stack:filtered};notify();}
    return filtered;
  };
  const current=(view:KernelReadProjectionV2|undefined)=>{
    const stack=validStack(view);
    return stack.length?stack[stack.length-1]:undefined;
  };
  const state=(view:KernelReadProjectionV2|undefined):ExactGroupEditStateV2|undefined=>{
    const stack=validStack(view);
    if(!stack.length||view?.documentGraph?.status!=="ready")return;
    const index=groupIndex(view.documentGraph);
    const groupId=stack[stack.length-1]!;
    const group=index.groups.get(groupId);
    if(!group)return;
    const leaves=index.leaves(group);
    const modelInstances=new Set(view.documentGraph.instances.filter(i=>i.owner.kind==="model").map(i=>i.id));
    const activeEntityIds=new Set<string>();
    const activeInstanceIds=new Set<string>();
    for(const leaf of leaves){
      if(modelInstances.has(leaf))activeInstanceIds.add(leaf);
      else{
        const ent=index.entityById.get(leaf);
        if(ent)activeEntityIds.add(ent);
      }
    }
    const breadcrumb=stack.map(id=>index.groups.get(id)?.name??id).join(" › ");
    return {groupId,name:group.name,breadcrumb,activeEntityIds,activeInstanceIds};
  };
  return {
    subscribe(listener:()=>void){listeners.add(listener);return ()=>{listeners.delete(listener);};},
    current,
    state,
    doubleClick(view:KernelReadProjectionV2,ids:readonly string[]):{kind:"enter";name:string}|{kind:"exit"}|undefined{
      const activeId=current(view);
      if(activeId){
        if(!ids.length){
          if(context&&context.stack.length>1){
            context={documentId:context.documentId,stack:context.stack.slice(0,-1)};
          }else{
            context=undefined;
          }
          notify();
          return {kind:"exit"};
        }
        const nested=exactSelectedGroup(view,ids,activeId);
        if(nested&&context){
          context={documentId:context.documentId,stack:[...context.stack,nested.group.id]};
          notify();
          return {kind:"enter",name:nested.group.name};
        }
        return;
      }
      const selected=exactSelectedGroup(view,ids);
      if(!selected)return;
      context={documentId:view.documentId,stack:[selected.group.id]};
      notify();
      return {kind:"enter",name:selected.group.name};
    },
    exit(){
      if(!context)return false;
      if(context.stack.length>1)context={documentId:context.documentId,stack:context.stack.slice(0,-1)};
      else context=undefined;
      notify();
      return true;
    },
    exitAll(){if(!context)return false;context=undefined;notify();return true;},
  };
}
