import { expect, it, vi } from "vitest";
import { Object3D, Scene } from "three";
import { MultiViewModel } from "./multiViewModel";

it("shares model world transforms within a split frame, not camera overlays or subsequent edits", () => {
  const scene = new Scene(), model = new MultiViewModel();
  const panel = new Object3D(), widget = new Object3D();
  scene.add(model, widget);
  model.add(panel);
  scene.position.x = 7;
  model.scale.x = 3;
  const update = vi.spyOn(panel, "updateMatrix");
  for (const x of [1, 5]) {
    panel.position.x = x;
    model.renderViews([0,1,2,3], pane => {
      widget.position.x = pane;
      scene.updateMatrixWorld(true);
      expect(panel.matrixWorld.elements[12]).toBe(7 + x * 3);
      expect(widget.matrixWorld.elements[12]).toBe(7 + pane);
    });
  }
  expect(update).toHaveBeenCalledTimes(2);
  scene.updateMatrixWorld();
  scene.updateMatrixWorld();
  expect(update).toHaveBeenCalledTimes(4);
});

it("survives missing panes and does not leave picking with stale matrices after a failed render", () => {
  const model = new MultiViewModel(), panel = new Object3D();
  model.add(panel);
  panel.position.z = 3;
  expect(() => model.renderViews([0,1], pane => {
    if (!pane) return;
    model.updateMatrixWorld();
    expect(panel.matrixWorld.elements[14]).toBe(3);
    throw Error("render failed");
  })).toThrow("render failed");
  panel.position.z = 4;
  model.updateMatrixWorld(true);
  expect(panel.matrixWorld.elements[14]).toBe(4);
});

it("reuses static transforms only across consecutive camera frames of the same model", () => {
  const scene = new Scene(), model = new MultiViewModel(), widget = new Object3D();
  const panels = Array.from({ length: 256 }, () => new Object3D());
  scene.add(model, widget);
  model.add(...panels);
  const key = {};
  let updates = 0;
  for (const panel of panels) {
    const update = panel.updateMatrix.bind(panel);
    panel.updateMatrix = () => { updates++; update(); };
  }
  const frame = (generation?: object) => model.renderViews([0], () => scene.updateMatrixWorld(true), generation);
  for (let i = 0; i < 30; i++) {
    widget.position.x = i;
    frame(key);
    expect(widget.matrixWorld.elements[12]).toBe(i);
  }
  expect(updates).toBe(256);
  panels[0].position.x = 12;
  frame({});
  expect(panels[0].matrixWorld.elements[12]).toBe(12);
  panels[0].position.x = 13;
  frame();
  expect(panels[0].matrixWorld.elements[12]).toBe(13);
  frame(key);
  expect(updates).toBe(1024);
});
