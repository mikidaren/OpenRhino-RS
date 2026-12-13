import { formatCoordinateTriple } from "../core/measurement";
import { prepareBlockEdit, type BlockEditContext } from "./blockTransaction";

type Delta = [number, number, number];
type Context = BlockEditContext & {
  meshIds: readonly string[];
  curveIds: readonly string[];
  historyLinks: ReadonlyMap<string,string>;
};
type Patch = Pick<Context["scene"], "sceneMeshes" | "blockInstances">;

export function parseSelectedTranslation(prompt: string): Delta | null {
  const text = prompt.trim();
  // One explicit direction, signed distance and unit. No bare numbers,
  // multiple commands, named targets, or positional descriptions.
  const zh = /^(?:请\s*)?(?:将|把)?\s*(?:当前)?(?:选中|所选)(?:的)?(?:对象|块|图块|实例)\s*沿\s*([xyz])\s*轴\s*(?:平移|移动)\s*([+-]?\d+(?:\.\d+)?)\s*(毫米|厘米|米|mm|cm|m)[。！]?$/i.exec(text);
  const en = /^(?:please\s+)?move\s+(?:the\s+)?selected\s+(?:object|block|instance)\s+(?:by\s+)?([+-]?\d+(?:\.\d+)?)\s*(mm|cm|m)\s+along\s+([xyz])(?:\s+axis)?[.!]?$/i.exec(text);
  if (!zh && !en) return null;
  const axis = (zh?.[1] ?? en![3]!).toUpperCase();
  const unit = (zh?.[3] ?? en![2]!).toLowerCase();
  const amount = Number(zh?.[2] ?? en![1]) / (/^(mm|毫米)$/.test(unit) ? 1000 : /^(cm|厘米)$/.test(unit) ? 100 : 1);
  if (!Number.isFinite(amount) || !amount) return null;
  return [axis==="X"?amount:0, axis==="Y"?amount:0, axis==="Z"?amount:0];
}

/** App-local only. read() must return null in edit, component or command
 * sessions. Never serialise the receipt or call a provider with it. A new
 * prompt, plan or panel close must discard the old receipt. */
export function prepareSelectedMove(prompt:string, read:()=>Context|null, publish:(patch:Patch)=>void) {
  const delta = parseSelectedTranslation(prompt);
  const start = read();
  if (!delta || !start) return null;
  const id = start.meshIds[0];
  if (!id) return null;
  const owner = start.scene.blockInstances.find(b=>b.objectIds.includes(id));
  if (!owner || owner.objectIds.length!==1) return null;
  const ownerId = owner.id;
  const eligible = (ctx:Context) =>
    ctx.meshIds.length===1 && ctx.meshIds[0]===id && !ctx.curveIds.length &&
    !ctx.unavailable.has(id) && !ctx.historyLinks.has(id) &&
    ![...ctx.historyLinks.values()].includes(id) &&
    ctx.scene.blockInstances.some(b=>b.id===ownerId && b.objectIds.length===1 && b.objectIds[0]===id);
  if (!eligible(start)) return null;
  const draft = prepareBlockEdit(start,ownerId,{
    mode:"translate",translate:delta,scale:[1,1,1],rotateDeg:[0,0,0],pivot:[0,0,0],
  });
  if (!draft.ok) return null;
  const from = owner.insertion;
  const to = from.map((value, i) => value + delta[i]!);
  let used = false;
  return {
    name:start.scene.sceneMeshes.find(m=>m.id===id)?.name || owner.blockName,
    preview:["X","Y","Z"][delta.findIndex(v=>v!==0)] + " " + delta.find(v=>v!==0) + " m · " +
      formatCoordinateTriple(from) + " → " + formatCoordinateTriple(to),
    cancel(){used=true;draft.cancel();},
    run(){
      if (used) return false;
      used=true;
      const live=read();
      if (!live || !eligible(live)) {draft.cancel();return false;}
      const result=draft.confirm(live);
      if (!result.ok) return false;
      // D1 updates placement and geometry together. Translation alone must
      // not recalculate authored normals.
      const source = live.scene.sceneMeshes.find(m=>m.id===id)!;
      publish({...result.patch,sceneMeshes:result.patch.sceneMeshes.map(m=>
        m.id===id ? {...m,normals:source.normals} : m)});
      return true;
    },
  };
}
