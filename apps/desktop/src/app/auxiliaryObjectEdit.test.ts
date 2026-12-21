import { expect, it } from "vitest";
import { DocumentStore } from "./documentStore";
import { translateAnnotation, translateSceneLight } from "./auxiliaryObjectEdit";
import { createSceneLight } from "../viewport/lights";
import type { DraftingAnnotation } from "../viewport/drafting";

it("undoes a labeled Dot translation as one ordinary document transaction without splitting its label", () => {
  let annotations: DraftingAnnotation[] = [];
  const store = new DocumentStore<DraftingAnnotation[]>();
  const capture = () => annotations;
  const apply = (restored: DraftingAnnotation[]) => { annotations = restored; };
  const dot: DraftingAnnotation = { id:"riser", kind:"dot", text:"Riser", radius:.4, position:{x:2,y:-3,z:6} };
  expect(store.commit({annotations:[dot]}, capture, () => apply([dot]))).toBe(true);
  const moved = translateAnnotation(annotations[0], [2,3,4]);
  expect(store.commit({annotations:[moved]}, capture, () => apply([moved]))).toBe(true);
  expect(annotations).toEqual([{...dot, position:{x:4,y:0,z:10}}]);
  expect(store.undo(capture, apply)).toBe(true);
  expect(annotations).toEqual([dot]);
  expect(store.undo(capture, apply)).toBe(true);
  expect(annotations).toEqual([]);
  expect(store.undo(capture, apply)).toBe(false);
});

it("moves both endpoints of an actual spotlight equally, preserving its aim vector", () => {
  const spotlight = createSceneLight("Spotlight", {position:[5,2,6],target:[1,2,0]});
  const moved = translateSceneLight(spotlight,[-2,4,3]);
  expect(moved).toMatchObject({id:spotlight.id, position:[3,6,9], target:[-1,6,3]});
  expect(spotlight.position).toEqual([5,2,6]);
  expect(spotlight.target).toEqual([1,2,0]);
});
