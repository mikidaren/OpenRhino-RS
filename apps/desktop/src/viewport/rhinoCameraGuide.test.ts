import { expect, it, vi } from "vitest";
import { Scene, PerspectiveCamera, Vector3 } from "three";
import { createRhinoCameraGuide } from "./rhinoCameraGuide";

it("renders a live camera frustum only in the orthogonal quad views and disposes it",()=>{
  const scene=new Scene(), view=new PerspectiveCamera(60,1,0.1,1e6);
  view.position.set(0,0,10);
  view.lookAt(0,0,0);
  const target=new Vector3();
  const guide=createRhinoCameraGuide(scene);
  const render=vi.fn(()=>{
    expect(guide.object.visible).toBe(true);
    expect(scene.getObjectByName("rhino_camera_guide")).toBe(guide.object);
    expect(guide.object.matrix.elements[14]).toBe(10);
    const positions=guide.object.geometry.getAttribute("position");
    expect(positions.array.some(x=>Math.abs(x+10)<1e-3)).toBe(true);
    expect(positions.array.every(x=>Math.abs(x)<11)).toBe(true);
  });
  guide.prepare(true,view,target);
  guide.draw("perspective",()=>expect(guide.object.visible).toBe(false));
  guide.draw("top",render);
  expect(render).toHaveBeenCalledOnce();
  expect(guide.object.visible).toBe(false);
  view.position.z=12;
  guide.prepare(true,view,target);
  guide.draw("front",()=>expect(guide.object.matrix.elements[14]).toBe(12));
  guide.prepare(false,view,target);
  guide.draw("front",()=>expect(guide.object.visible).toBe(false));
  const disposed=vi.fn();
  guide.object.geometry.addEventListener("dispose",disposed);
  guide.dispose();
  expect(disposed).toHaveBeenCalledOnce();
  expect(scene.getObjectByName("rhino_camera_guide")).toBeUndefined();
});
