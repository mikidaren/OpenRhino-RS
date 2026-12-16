import { BufferGeometry, Line, LineBasicMaterial, Plane } from "three";
import { expect, it, vi } from "vitest";
import { CurveDisplayPrefix, type CurveDisplayInput } from "./curveDisplayPrefix";
import { MultiViewModel } from "./multiViewModel";
import { AMBER, CYAN, SELECTION_YELLOW, disposeObject } from "./constants";
import { selectionUpdater } from "./materials";

const line = (curveIndex: number, x = curveIndex): CurveDisplayInput => ({
  curve:{id:"curve-"+curveIndex,kind:"Line",layer:"L1",closed:false,points:[{x,y:0,z:0},{x,y:1,z:0}]},
  curveIndex,isLockedCurve:false,standalone:true,
});
function generation() {
  const model = new MultiViewModel();
  const reuse = new CurveDisplayPrefix();
  return {
    model,
    replace(inputs: CurveDisplayInput[], enabled = true) {
      const plan = reuse.begin(model,inputs,enabled);
      for (const child of model.detachRootsFrom(plan.prefix)) disposeObject(child);
      return plan.build();
    },
  };
}

it("detaches a dense suffix in bulk, preserving parents and removal events", () => {
  const model = new MultiViewModel();
  const retained = new Line();
  model.add(retained);
  const count = 5000;
  const children = Array.from({length:count}, () => new Line(new BufferGeometry(),new LineBasicMaterial()));
  const disposed = vi.fn();
  for (const child of children) {
    child.geometry.addEventListener("dispose",disposed);
    model.add(child);
  }
  const removed = vi.fn();
  model.addEventListener("childremoved", removed);
  const first = vi.fn();
  children[0].addEventListener("removed",first);
  const perChildRemove = vi.spyOn(model,"remove");
  const detached = model.detachRootsFrom(1);
  expect(detached).toEqual(children);
  expect(perChildRemove).not.toHaveBeenCalled();
  expect(first).toHaveBeenCalledOnce();
  expect(removed).toHaveBeenCalledTimes(count);
  expect(model.children).toEqual([retained]);
  expect(retained.parent).toBe(model);
  expect(detached.every(c => c.parent === null)).toBe(true);
  for (const child of detached) disposeObject(child);
  expect(disposed).toHaveBeenCalledTimes(count);
});

it("preserves display objects, GPU buffers, clipping and pick identities upon append", () => {
  const session = generation();
  const first = session.replace([line(0),line(1)]);
  const objects = first.map(r => r.object as Line);
  const destroyed = vi.fn();
  objects[0].geometry.addEventListener("dispose",destroyed);
  const clip = new Plane();
  (objects[0].material as LineBasicMaterial).clippingPlanes = [clip];
  const selected = selectionUpdater(first);
  selected([first[0].id]);
  expect((objects[0].material as LineBasicMaterial).color.getHex()).toBe(SELECTION_YELLOW);
  const rebuilt = session.replace([line(0),line(1),line(2)]);
  expect(rebuilt.slice(0,2)).toEqual(first);
  expect(rebuilt[0].object).toBe(objects[0]);
  expect((rebuilt[0].object as Line).geometry).toBe(objects[0].geometry);
  expect(destroyed).not.toHaveBeenCalled();
  expect((objects[0].material as LineBasicMaterial).clippingPlanes?.[0]).toBe(clip);
  expect((objects[0].material as LineBasicMaterial).color.getHex()).toBe(CYAN);
  selectionUpdater(rebuilt)([first[1].id]);
  expect((objects[1].material as LineBasicMaterial).color.getHex()).toBe(SELECTION_YELLOW);
  expect(rebuilt.map(r => r.object.userData.curveIndex)).toEqual([0,1,2]);
  expect(session.model.children).toEqual(rebuilt.map(r => r.object));
});

it("does not trust an in-place source edit or retain a later transparent object's earlier creation order", () => {
  const session = generation();
  const inputs = [line(0),line(1,1e8),line(2)];
  const records = session.replace(inputs);
  const gone = vi.fn();
  (records[1].object as Line).geometry.addEventListener("dispose",gone);
  inputs[1].curve.points[1].x += 0.001;
  const next = session.replace(inputs);
  expect(next[0]).toBe(records[0]);
  expect(next[1]).not.toBe(records[1]);
  expect(next[2]).not.toBe(records[2]);
  expect(next[0].object.id).toBeLessThan(next[1].object.id);
  expect(next[1].object.id).toBeLessThan(next[2].object.id);
  expect((next[1].object as Line).geometry.boundingBox?.max.x).toBeGreaterThan(0);
  expect(gone).toHaveBeenCalledOnce();
});

it("does not carry stale state across hide, index reorder, lock or live transformed previews", () => {
  const session = generation();
  const inputs = [line(0),line(1),line(2)];
  const first = session.replace(inputs);
  const shorter = session.replace(inputs.slice(0,2));
  expect(shorter[0]).toBe(first[0]);
  expect(shorter[1]).toBe(first[1]);
  expect(first[2].object.parent).toBeNull();
  const shifted = session.replace([{...line(1),curveIndex:0},line(2)]);
  expect(shifted[0]).not.toBe(first[1]);
  expect((shifted[0].object as Line).material).toMatchObject({opacity:.95});
  expect(((shifted[0].object as Line).material as LineBasicMaterial).color.getHex()).toBe(CYAN);
  const locked = session.replace([{...line(1),curveIndex:0,isLockedCurve:true},line(2)]);
  expect((locked[0].object as Line).material).toMatchObject({opacity:.55});
  locked[0].object.position.x += 1;
  const after = session.replace([{...line(1),curveIndex:0,isLockedCurve:true},line(2)]);
  expect(after[0]).not.toBe(locked[0]);
  expect(after[0].object.position.x).toBe(0);
  const reversed = session.replace([line(1)]);
  expect(reversed[0].object.userData.curveIndex).toBe(1);
  expect(((reversed[0].object as Line).material as LineBasicMaterial).color.getHex()).toBe(AMBER);
  expect(session.replace([line(1)],false)[0]).not.toBe(reversed[0]);
});
