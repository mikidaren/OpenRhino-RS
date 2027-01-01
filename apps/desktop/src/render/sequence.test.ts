import {DEFAULT_RHINO_OPTIONS} from "../rhino/arch";
import {DEFAULT_SUN_STUDY_STATE} from "../rhino/sunStudy";
import { expect, it } from "vitest";
import type { Tomo3DNamedView } from "../core/projectIO";
import { neutral } from "./atmosphere";
import { sceneAtmosphere, participants, pngName, sceneShot } from "./sequence";
const v: Tomo3DNamedView = { id: "a", name: "日景/入口", position: [-10, 0, 0], target: [0, 0, 0], createdAt: 1 };
it("exports camera participants in scene order and prefixes duplicate names", () => {
  const b = { ...v, id: "b" };
  expect(
    participants([
      b,
      { ...v, scene: { mask: ["camera"], excluded: true } },
      { ...v, scene: { mask: ["sky"] } },
      v,
    ]),
  ).toEqual([b, v]);
  expect(pngName(1, v.name)).toBe("002-日景_入口.png");
});
it("resolves each lens and sun independently without carrying over the last exposure", () => {
  const base = {
    eye: v.position,
    target: v.target,
    mm: 35,
    vertical: false,
    ev: 0,
    altitude: 30,
    azimuth: 0,
    focus: 5,
    aperture: 0,
  };
  const render = { ...base, ev: 2, altitude: 10, mm: 70, sky: "", visible: false };
  const next = sceneShot(base, { ...v, render, scene: { mask: ["sun", "camera"], fov: 90 } }, 2);
  expect(next).toMatchObject({ ev: 0, altitude: 10 });
  expect(next.mm).toBeCloseTo(8.75);
  expect(sceneShot(base, { ...v, render }, 1).ev).toBe(2);
  expect(base.altitude).toBe(30);
});

it("uses saved grading per camera, respecting the render mask and legacy views", () => {
  const live = { ...neutral, kelvin: 4150 };
  const atmosphere = { ...neutral, saturation: 0, density: 25 };
  expect(sceneAtmosphere({ ...v, scene: { mask: ["camera", "render"], atmosphere } }, live)).toEqual(atmosphere);
  expect(sceneAtmosphere({ ...v, scene: { mask: ["camera"], atmosphere } }, live)).toEqual(live);
  expect(sceneAtmosphere({ ...v, scene: { mask: ["render"] } }, live)).toEqual(neutral);
  expect(sceneAtmosphere(v, live)).toEqual(live);
});

it("applies saved sun shadow flag only under the sun mask, with legacy snapshots default on",()=>{
  const base={eye:v.position,target:v.target,mm:35,vertical:false,ev:0,altitude:30,azimuth:0,focus:5,aperture:0,shadowsEnabled:true};
  const render={...base,altitude:12,azimuth:-95,sky:"",visible:true,shadowsEnabled:false};
  expect(sceneShot(base,{...v,render,scene:{mask:["sun"]}},1)).toMatchObject({altitude:12,azimuth:-95,shadowsEnabled:false});
  expect(sceneShot(base,{...v,render,scene:{mask:["camera"]}},1).shadowsEnabled).toBe(true);
  const {shadowsEnabled:_,...legacy}=render;
  expect(sceneShot({...base,shadowsEnabled:false},{...v,render:legacy,scene:{mask:["sun"]}},1).shadowsEnabled).toBe(true);
});

it("uses canonical saved viewport sun and shadow for a modeling-only named view",()=>{
  const base={eye:v.position,target:v.target,mm:35,vertical:false,ev:0,altitude:30,azimuth:0,focus:5,aperture:0,shadowsEnabled:true};
  const lighting={...DEFAULT_RHINO_OPTIONS.render,sunElevationDeg:25,sunAzimuthDeg:215,shadowsEnabled:false};
  expect(sceneShot(base,{...v,scene:{mask:["sun"],sun:{state:DEFAULT_SUN_STUDY_STATE,lighting}}},1)).toMatchObject({altitude:25,azimuth:-145,shadowsEnabled:false});
  expect(sceneShot(base,{...v,scene:{mask:["camera"],sun:{state:DEFAULT_SUN_STUDY_STATE,lighting}}},1)).toMatchObject({altitude:30,azimuth:0,shadowsEnabled:true});
});
