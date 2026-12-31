import { afterEach, expect, it, vi } from "vitest";
import * as T from "three";
import { Studio } from "./studio";
import { neutral } from "./atmosphere";
import { finishBytes, tileStride } from "../materials/placement";
import { textures } from "../materials/textures";
import type { Source } from "./scene";

// Actual Studio/Surfaces geometry and camera pipeline, with the GPU boundary
// recorded instead of asking the node test runner to supply a WebGL surface.
vi.mock("three/examples/jsm/controls/OrbitControls.js", () => ({
  OrbitControls: class {
    target = new T.Vector3();
    enabled = true;
    addEventListener() {}
    update() {}
    dispose() {}
  },
}));
vi.mock("../materials/liveDetail", async () => {
  const { finishBytes } = await import("../materials/placement"); const maps = Promise.resolve(new Uint8Array(finishBytes));
  return { liveDetailMaps: () => maps, liveDetailGains: () => new Uint8Array(4) };
});
afterEach(() => vi.unstubAllGlobals());
function fixture() {
  vi.stubGlobal("requestAnimationFrame", vi.fn(() => 1));
  vi.stubGlobal("cancelAnimationFrame", vi.fn());
  vi.stubGlobal("devicePixelRatio", 1);
  const canvas = { width: 0, height: 0, clientWidth: 320, clientHeight: 240 } as HTMLCanvasElement;
  const gpu = { set_fixtures: vi.fn(), finish_maps: vi.fn(), finish_gains: vi.fn(), grade: vi.fn(),
    upload: vi.fn(), environment: vi.fn(), draw: vi.fn(), free: vi.fn() };
  const first = vi.fn(), camera = new T.PerspectiveCamera(45, 4 / 3);
  camera.position.set(4, -6, 3);
  const target = new T.Vector3(1, 0, 0);
  const studio = new Studio(canvas, gpu, () => ({ camera, target }) as never,
    error => { throw Error(error); }, new Uint8Array(), true, first);
  studio.sync = true;
  return { studio, gpu, first, camera, target };
}
function triangle(x = 0): Source {
  return { meshes: [{ id: "wall", name: "wall", layer: "Default", color: [230, 210, 180],
    positions: [[x, 0, 0], [x + 1, 0, 0], [x, 0, 1]], normals: [], indices: [0, 1, 2], edges: [] }], hidden: [] };
}
it("draws real untextured geometry before the finish atlas, follows camera and edits, and stops on dispose", () => {
  const { studio, gpu, first, camera, target } = fixture();
  try {
    studio.draw(1);
    expect(gpu.draw).not.toHaveBeenCalled();
    studio.update(triangle());
    studio.draw(10);
    expect(gpu.upload.mock.calls[0][0]).toHaveLength(36);
    expect(gpu.finish_maps).not.toHaveBeenCalled();
    expect(gpu.draw).toHaveBeenCalledTimes(1);
    expect(first).toHaveBeenCalledTimes(1);
    expect(studio.camera.position.toArray()).toEqual(camera.position.toArray());
    expect(studio.controls.target.toArray()).toEqual(target.toArray());
    studio.update(triangle(2));
    camera.position.x = 5;
    studio.draw(20);
    expect(gpu.upload.mock.calls[gpu.upload.mock.calls.length - 1][0][0]).toBe(2);
    expect(studio.camera.position.x).toBe(5);
    expect(first).toHaveBeenCalledTimes(1);
    studio.sync = false;
    camera.position.x = 7;
    studio.draw(30);
    expect(studio.camera.position.x).toBe(5);
  } finally { studio.dispose(); }
  expect(gpu.free).toHaveBeenCalledTimes(1);
  expect(cancelAnimationFrame).toHaveBeenCalledWith(1);
});
it("waits for actual texture layers on a textured scene instead of drawing an invalid first frame", async () => {
  const { studio, gpu, first } = fixture();
  const material = new T.MeshStandardMaterial();
  material.userData.tile = textures[0];
  const mesh = new T.Mesh(new T.BoxGeometry(), material);
  try {
    studio.update({ meshes: [], hidden: [], furniture: [mesh] });
    studio.draw(10);
    expect(gpu.upload).not.toHaveBeenCalled();
    expect(gpu.draw).not.toHaveBeenCalled();
    expect(first).not.toHaveBeenCalled();
    studio.setAtmosphere({ ...neutral, edgeBevelMm: 6 }, 1);
    expect(gpu.upload).not.toHaveBeenCalled();
    await studio.setAtlas(new Uint8Array(finishBytes));
    studio.draw(20);
    expect(gpu.finish_maps).toHaveBeenCalledTimes(1);
    expect(gpu.upload).toHaveBeenCalledTimes(1);
    expect((gpu.upload.mock.calls[0][2] as Float32Array).some((v, i) => i % tileStride === 8 && Math.abs(v - .006) < 1e-6)).toBe(true);
    expect(gpu.draw).toHaveBeenCalledTimes(1);
    expect(first).toHaveBeenCalledTimes(1);
  } finally { studio.dispose(); mesh.geometry.dispose(); material.dispose(); }
});
