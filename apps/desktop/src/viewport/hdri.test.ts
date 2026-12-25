import {expect,it} from "vitest";
import {Scene,Color,DataTexture} from "three";
import {attachSky} from "./hdri";

it("can hide the sky without losing reflections and restores the modeling environment",()=>{
  const scene=new Scene(),studio=new DataTexture(),map=new DataTexture(),bg=new Color(0xebecee);
  scene.background=bg;scene.environment=studio;
  const restore=attachSky(scene,map,true);
  expect(scene.background).toBe(map);
  expect(scene.environment).toBe(map);
  restore();
  const exit=attachSky(scene,map,false);
  expect(scene.background).toBe(bg);
  expect(scene.environment).toBe(map);
  exit();
  expect(scene.environment).toBe(studio);
});
