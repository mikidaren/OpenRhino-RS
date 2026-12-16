import type { LayerState } from "../app/types";
import { stageCurveBlockMoves } from "../app/curveBlockMove";
import type { Tomo3DBlockDef, Tomo3DBlockInstance } from "../core/projectIO";
import type { CadParsedDocument, CadSceneImportResult } from "./tomoCad";

type Point = [number, number, number];
const zero: Point = [0, 0, 0];

/** Keep ordinary converted world curves exactly as-is. Only attach block
 * ownership if every proposed member matches the existing editable path.
 * Bounded line-only trial; returning null keeps the original import. */
export function stageDxfLineBlocks(
  doc: CadParsedDocument, batch: CadSceneImportResult,
  layers: readonly LayerState[], occupied: Iterable<string>,
) {
  if (!doc.entityBreakdown.INSERT || !batch.curves.length || batch.curves.length > 512 ||
      doc.entities.length > 512 || doc.unreadModelRecords || batch.meshes.length ||
      batch.annotations.length || batch.warnings.length) return null;
  const k = batch.stats.scaleApplied;
  if (!Number.isFinite(k) || k <= 0) return null;
  const masked = new Set(layers.filter(l => l.layerHidden || l.layerLocked).map(l => l.name.toLowerCase()));
  const included = new Set(batch.layers.map(l => l.name));
  const taken = new Set([...occupied, ...batch.curves.flatMap(c => c.id ? [c.id] : [])].map(s => s.toLowerCase()));
  const reserve = (base: string) => {
    let name = base;
    for (let i = 2; taken.has(name.toLowerCase()); i++) name = base + "-" + i;
    taken.add(name.toLowerCase());
    return name;
  };
  const defs = new Map<string, { def: Tomo3DBlockDef; instances: Tomo3DBlockInstance[] }>();
  let at = 0;
  for (const e of doc.entities) {
    if (e.kind === "LINE") {
      if (included.has(e.layer)) at++;
      continue;
    }
    if (e.kind !== "INSERT" || !e.blockName || e.nonWorldXY || e.insertArray) return null;
    const block = doc.blocks[e.blockName];
    const [s,sy,sz] = e.scale ?? [1, 1, 1];
    if (!block?.lineRecordCount || block.lineRecordCount !== block.entities.length ||
        !Number.isFinite(s) || s <= 0 || s !== sy || s !== sz) return null;
    const members = [];
    for (const source of block.entities) {
      const layer = source.layer === "0" ? e.layer : source.layer;
      if (!included.has(layer) || masked.has(layer.toLowerCase()) ||
          source.kind !== "LINE" || !source.start || !source.end) return null;
      const curve = batch.curves[at++];
      if (!curve?.id || curve.layer !== layer) return null;
      const local = [source.start, source.end].map(([x,y,z]) => ({x:x*k,y:y*k,z:z*k}));
      const { id: _id, name: _name, ...rest } = curve;
      members.push({ id:curve.id, local: { ...rest, points:local } });
    }
    let group = defs.get(block.name);
    if (!group) {
      group = { def: { name:reserve("DXF " + block.name), basePoint:block.basePoint.map(v => v*k) as Point,
        curves:members.map(m => m.local), meshes:[] }, instances:[] };
      defs.set(block.name, group);
    }
    const id = reserve("cad-block");
    const ids = members.map(m => m.id);
    group.instances.push({
      id, instanceId:id, blockName:group.def.name, objectIds:ids, memberIds:[...ids],
      insertion:(e.insertion ?? zero).map((v,i) => (v - batch.originOffset[i])*k) as Point,
      scale:s, angleDeg:e.insertRotation ?? 0,
    });
  }
  if (at !== batch.curves.length) return null;
  const repeats = [...defs.values()].filter(g => g.instances.length > 1);
  if (!repeats.length) return null;
  const blocks = repeats.map(g => g.def), blockInstances = repeats.flatMap(g => g.instances);
  const ids = blockInstances.flatMap(b => b.objectIds);
  // Use the exact same positional validator as the user's Move command.
  const ready = stageCurveBlockMoves({ blocks, blockInstances, curves:batch.curves, meshes:[] }, ids, zero, new Set());
  return ready.ok && ready.moved.size === ids.length ? { blocks, blockInstances } : null;
}
