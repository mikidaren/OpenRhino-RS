import { expect, it } from "vitest";
import { PerspectiveCamera, Vector3 } from "three";
import { presets } from "./atmosphere";
import { captureRenderControlPack, controlFrame } from "./controlPack";
import type { Studio } from "./studio";

it("freezes camera, presentation and grade before asynchronous pass capture", async () => {
  const shot = presets[0];
  const atmosphere = { ...shot.atmosphere };
  const params = new Float32Array(29);
  params[23] = 12;
  const camera = new PerspectiveCamera();
  camera.position.set(1, 2, 3);
  const studio = {
    current: camera, center: new Vector3(), radius: 5, clay: true,
    shot: () => shot, snapshot: () => ({ width: 1920, height: 1080, params }),
    scene: { segments: () => new Float32Array(), labels: new Uint32Array() },
    guideMask: () => undefined,
  };
  const frame = controlFrame(studio as unknown as Studio, 1920, {
    format: "16:9", sky: shot.sky, metresPerUnit: 0.001, atmosphere, spp: 16, denoise: true, transparent: true,
  });
  camera.position.set(4, 5, 6);
  studio.clay = false;
  atmosphere.kelvin = 4000;
  expect(frame.camera).toMatchObject({
    eye: [1, 2, 3], activeImage: "Clay.png", preset: shot.name[1], atmosphere: shot.atmosphere,
    width: 1920, height: 1080, frame: "16:9", metresPerUnit: 0.001, apertureMm: 0, sourceApertureMm: 12,
  });
  const controller = new AbortController();
  controller.abort();
  await expect(captureRenderControlPack(frame, controller.signal)).rejects.toBe(controller.signal.reason);
  expect(params[23]).toBe(12);
});
