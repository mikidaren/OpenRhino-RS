import { prepareSelectedLooseMove } from "./selectedLooseMove";
import type { MeshTargetScope } from "./rhino/meshTargets";
import { createAiEditTransaction } from "./aiEditTransaction";
import { formatCoordinateTriple } from "../core/measurement";
import { prepareBlockEdit, prepareSeparateTranslation, restoreBlockLinks, type BlockEditContext } from "./blockTransaction";

type Delta = [number, number, number];
type Context = BlockEditContext & {
  meshIds: string[];
  curveIds: readonly string[];
  historyLinks: ReadonlyMap<string,string>;
  loose?: Pick<MeshTargetScope,"layers"|"groups"|"previews">;
};
type Patch = Pick<Context["scene"],"sceneMeshes"> & Partial<Pick<Context["scene"],"blockInstances">>;

function translationIntent(prompt: string) {
  const text = prompt.trim();
  // One explicit direction, signed distance and unit. No bare numbers,
  // multiple commands, named targets, or positional descriptions.
  const zh = /^(?:请\s*)?(?:将|把)?\s*(?:当前)?(?:选中|所选)(?:的)?(对象|块|图块|实例)\s*沿\s*([xyz])\s*轴\s*(?:平移|移动)\s*([+-]?\d+(?:\.\d+)?)\s*(毫米|厘米|米|mm|cm|m)[。！]?$/i.exec(text);
  const en = /^(?:please\s+)?move\s+(?:the\s+)?selected\s+(object|block|instance)\s+(?:by\s+)?([+-]?\d+(?:\.\d+)?)\s*(mm|cm|m)\s+along\s+([xyz])(?:\s+axis)?[.!]?$/i.exec(text);
  if (!zh && !en) return null;
  const axis = (zh?.[2] ?? en![4]!).toUpperCase();
  const unit = (zh?.[4] ?? en![3]!).toLowerCase();
  const amount = Number(zh?.[3] ?? en![2]) / (/^(mm|毫米)$/.test(unit) ? 1000 : /^(cm|厘米)$/.test(unit) ? 100 : 1);
  if (!Number.isFinite(amount) || !amount) return null;
  const delta:Delta=[axis==="X"?amount:0, axis==="Y"?amount:0, axis==="Z"?amount:0];
  return {delta, blockOnly:zh ? zh[1]!=="对象" : en![1]!.toLowerCase()!=="object"};
}

export function parseSelectedTranslation(prompt:string):Delta|null {
  return translationIntent(prompt)?.delta ?? null;
}

function looseScope(ctx:Context|null):MeshTargetScope|null {
  if(!ctx?.loose) return null;
  const {meshIds,curveIds,scene,historyLinks,unavailable}=ctx;
  const id=meshIds[0];
  if(!id || meshIds.length!==1 || curveIds.length || scene.sceneCurves.some(c=>c.id===id) ||
    scene.blockInstances.some(block=>block.memberIds?.includes(id))) return null;
  return {...ctx.loose,session:ctx.session,revision:ctx.revision,sceneMeshes:scene.sceneMeshes,
    selectedMeshIds:meshIds,instances:scene.blockInstances,blocked:unavailable,history:historyLinks,mixed:false};
}

/** Selection metadata only. No geometry reads, drafts or provider calls.
 * Single-slot inserts may contain a merged definition; separate slots may not. */
function selectedOwner(ctx:Context) {
  const {meshIds,curveIds,scene,historyLinks,unavailable}=ctx;
  const first=meshIds[0];
  if(!first || curveIds.length || !scene.blockInstances.length) return null;
  const owner=scene.blockInstances.find(b=>b.objectIds.includes(first));
  if(!owner || owner.objectIds.length!==meshIds.length) return null;
  const selected=new Set(meshIds);
  if(selected.size!==meshIds.length || !owner.objectIds.every(id=>selected.has(id) &&
    !unavailable.has(id) && !historyLinks.has(id))) return null;
  for(const id of historyLinks.values()) if(selected.has(id)) return null;
  const def=scene.blocks.find(b=>b.name===owner.blockName);
  const separate=selected.size>1;
  if(!def || def.curves.length || !def.meshes.length ||
     (separate && (def.meshes.length!==selected.size || def.meshes.some(m=>m.bakeSource)))) return null;
  const links=restoreBlockLinks(scene);
  if(!links.ok || !meshIds.every(id=>links.index.get(id)===owner.id)) return null;
  const meshes=scene.sceneMeshes.filter(m=>selected.has(m.id));
  if(meshes.length!==selected.size || (separate && meshes.some(m=>m.bakeSource))) return null;
  return {owner,separate,name:separate ? owner.blockName : meshes[0]!.name || owner.blockName};
}

export function selectedMoveLabel(ctx:Context|null) {
  return ctx ? selectedOwner(ctx)?.name ?? null : null;
}

/** App-local only. read() must return null in edit, component or command
 * sessions. Never serialise the receipt or call a provider with it. A new
 * prompt, plan or panel close must discard the old receipt. */
export function prepareSelectedMove(prompt:string, read:()=>Context|null, publish:(patch:Patch)=>boolean, options?:{exactOnly:boolean}) {
  // Neither ordinary mesh nor Block moves have an exact AI receipt.
  if(options?.exactOnly) return null;
  const intent=translationIntent(prompt);
  const start=read();
  if(!intent || !start) return null;
  const {delta,blockOnly}=intent;
  const target=selectedOwner(start);
  if(!target){
    const scope=blockOnly ? null : looseScope(start);
    return scope ? prepareSelectedLooseMove(scope,delta,()=>looseScope(read()),publish) : null;
  }
  const {owner,separate,name}=target;
  const ownerId=owner.id;
  const id=start.meshIds[0]!;
  const draft = separate ? prepareSeparateTranslation(start,ownerId,start.meshIds,delta) : prepareBlockEdit(start,ownerId,{
    mode:"translate",translate:delta,scale:[1,1,1],rotateDeg:[0,0,0],pivot:[0,0,0],
  });
  if (!draft.ok) return null;
  const from = owner.insertion;
  const to = from.map((value, i) => value + delta[i]!);
  const preview=["X","Y","Z"][delta.findIndex(v=>v!==0)] + " " + delta.find(v=>v!==0) + " m · " +
    formatCoordinateTriple(from) + " → " + formatCoordinateTriple(to);
  const readBoundTarget = () => {
    const live=read();
    // The App replaces its selection arrays on selection gestures. A fresh
    // pick of even the same IDs must not confirm an older visible preview.
    return live && live.meshIds===start.meshIds && selectedOwner(live)?.owner===owner ? live : null;
  };
  const tx=createAiEditTransaction({
    readBinding(){
      const live=readBoundTarget();
      return live && {session:live.session,revision:live.revision,targetIds:live.meshIds};
    },
    // Freeze the reviewed placement intent, not a copy of unrelated meshes.
    // The existing block receipt stages and verifies both arrays as one.
    readDraft:()=>({ownerId,id}),
    commit(target:{ownerId:string;id:string}){
      const live=readBoundTarget();
      if(!live || target.ownerId!==ownerId || target.id!==id) return false;
      const result=draft.confirm(live);
      if(!result.ok) return false;
      // Separate placement already preserves each member’s authored normals.
      if(separate) return publish(result.patch);
      // D1 updates placement and geometry together. Translation alone must
      // not recalculate authored normals.
      const source=live.scene.sceneMeshes.find(m=>m.id===id)!;
      return publish({...result.patch,sceneMeshes:result.patch.sceneMeshes.map(m=>
        m.id===id ? {...m,normals:source.normals} : m)});
    },
  });
  const plan=tx.begin()?.prepare(patch=>({preview,patch}));
  if(!plan?.ok){draft.cancel();return null;}
  return {
    kind:"block" as const,
    name,
    preview:plan.preview,
    cancel(){tx.invalidate();draft.cancel();},
    confirm(){
      try {return tx.confirm(plan.ticket).ok;}
      finally {draft.cancel();}
    },
  };
}
