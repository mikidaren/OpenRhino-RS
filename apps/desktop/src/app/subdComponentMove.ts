import { subdCageToMesh, type SubDCage } from "../core/geometry/subd";
import type { InteractiveSessionState, SubObjectSelection, TriMeshData } from "../types/blueprint";
import { resolveControlVertices, stageComponentTransform } from "./subdComponentTransform";

type Inputs = {
  cages: ReadonlyMap<string, SubDCage>;
  picks: readonly SubObjectSelection[];
  scene: TriMeshData[];
  eligible: ReadonlySet<string>;
};
type Prepared = {
  ok: true;
  ids: string[];
  move: NonNullable<InteractiveSessionState["componentMove"]>;
} | { ok:false; message:string };

/** Bind a two-point Move to the original authored picks, never to a transient render mesh. */
export function prepareComponentMove(
  initial: Inputs,
  current: () => Inputs,
  publish: (meshes: TriMeshData[], cages: Map<string, SubDCage>, count: number) => void,
  reject: (reason: string) => void,
): Prepared {
  const { cages, picks, eligible } = initial;
  const selected = resolveControlVertices(cages, picks, eligible);
  if (!selected.ok) return selected;
  const ids = [...selected.groups.keys()];
  const originals = new Map(ids.map(id => [id,cages.get(id)!]));
  return {
    ok: true, ids,
    move: {
      preview(translate) {
        const edit = stageComponentTransform(originals,picks,eligible,{translate});
        return edit.ok ? [...edit.touched].map(id => subdCageToMesh(edit.nextCages.get(id)!,id)) : [];
      },
      finish(translate) {
        const now = current();
        if (now.picks !== picks || ids.some(id => now.cages.get(id) !== originals.get(id))) {
          return reject("Selection or SubD changed. Select the components again.");
        }
        const edit = stageComponentTransform(now.cages,picks,now.eligible,{translate});
        if (!edit.ok) return reject(edit.message);
        if (!edit.changed) return reject("No change.");
        const scene = now.scene.map(m => edit.touched.has(m.id)
          ? {...m,...subdCageToMesh(edit.nextCages.get(m.id)!,m.id)} : m);
        publish(scene,edit.nextCages,edit.changed);
      },
    },
  };
}
