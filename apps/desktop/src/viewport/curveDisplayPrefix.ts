import type { Group } from "three";
import { buildSceneCurve, type CurveRecord } from "./materials";

export type CurveDisplayInput = Omit<Parameters<typeof buildSceneCurve>[0],"model"|"isSelectedCurve">;

type Snapshot = {
  record: CurveRecord;
  index: number;
  id: string | undefined;
  layer: string | undefined;
  kind: CurveDisplayInput["curve"]["kind"];
  closed: boolean;
  locked: boolean;
  dimmed: boolean;
  standalone: boolean | undefined;
  baked: boolean;
  coordinates: Float64Array;
  position: [number,number,number];
};

function remember(input: CurveDisplayInput, record: CurveRecord): Snapshot {
  const {curve,curveIndex,isLockedCurve,standalone,dimmed} = input;
  const coordinates = new Float64Array(curve.points.length*3);
  for (let i=0; i<curve.points.length; i++) {
    const p = curve.points[i];
    coordinates[i*3]=p.x; coordinates[i*3+1]=p.y; coordinates[i*3+2]=p.z;
  }
  return {
    record,index:curveIndex,id:curve.id,layer:curve.layer,kind:curve.kind,closed:curve.closed,
    locked:isLockedCurve,dimmed:!!dimmed,standalone,baked:!!curve.bakeSource,coordinates,position:record.object.position.toArray(),
  };
}

function unchanged(row: Snapshot, input: CurveDisplayInput) {
  const {curve,curveIndex,isLockedCurve,standalone,dimmed} = input;
  if (row.index !== curveIndex || row.id !== curve.id || row.layer !== curve.layer ||
      row.kind !== curve.kind || row.closed !== curve.closed || row.locked !== isLockedCurve ||
      row.dimmed !== !!dimmed ||
      row.standalone !== standalone || row.baked !== !!curve.bakeSource ||
      row.coordinates.length !== curve.points.length*3) return false;
  // Values are captured before a later source mutation, in world double
  // precision, not compared to the rounded GPU vertex buffer.
  for (let i=0; i<curve.points.length; i++) {
    const p = curve.points[i];
    if (p.x !== row.coordinates[i*3] || p.y !== row.coordinates[i*3+1] || p.z !== row.coordinates[i*3+2]) return false;
  }
  const {object} = row.record;
  // A Gumball preview can have changed the old draw object, even if
  // the source is unchanged (e.g. copy or a failed commit).
  return object.matrixAutoUpdate && object.visible &&
    object.position.x === row.position[0] && object.position.y === row.position[1] && object.position.z === row.position[2] &&
    object.quaternion.x === 0 && object.quaternion.y === 0 && object.quaternion.z === 0 && object.quaternion.w === 1 &&
    object.scale.x === 1 && object.scale.y === 1 && object.scale.z === 1;
}

/** One viewport's previous pure-curve display. Reuse only the unchanged
 * prefix: equal-depth transparent lines use Three's creation order, so
 * carrying a later draw object past a replacement can change appearance. */
export class CurveDisplayPrefix {
  private previous: Snapshot[] = [];

  clear() { this.previous = []; }

  begin(model: Group, visible: readonly CurveDisplayInput[], eligible: boolean) {
    const previous = this.previous;
    this.clear();
    let prefix = 0;
    if (eligible) {
      for (; prefix<previous.length && prefix<visible.length; prefix++) {
        const row = previous[prefix];
        if (model.children[prefix] !== row.record.object || !unchanged(row,visible[prefix])) break;
      }
    }
    return {
      prefix,
      build: () => {
        const records: CurveRecord[] = [];
        for (let i=0; i<visible.length; i++) {
          const row = i<prefix ? previous[i] : undefined;
          const record = row?.record ?? buildSceneCurve({...visible[i],model,isSelectedCurve:false});
          if (!record) continue;
          // The generation's selection updater will now start again from
          // an empty set. Unselected retained rows need no material write.
          if (row && record.object.renderOrder !== 1) record.setSelected(false);
          if (eligible) this.previous.push(row ?? remember(visible[i],record));
          records.push(record);
        }
        return records;
      },
    };
  }
}
