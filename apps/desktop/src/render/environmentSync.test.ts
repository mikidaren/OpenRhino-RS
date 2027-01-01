import {expect,it} from "vitest";
import {resolveRenderEnvironment,savedViewUsesCapturedSun} from "./environmentSync";
import {solarAngles} from "./solar";
import {serializeTomo3DProjectStrict,deserializeTomo3DProject} from "../core/projectIO";
const manual={altitude:37,azimuth:-128,shadowsEnabled:true};
const live={sunElevationDeg:-3.25,sunAzimuthDeg:240,shadowsEnabled:false};
const physical={latitude:39.9,longitude:116.4,utc:8,north:0,date:"2027-06-21",minutes:720};
const option={altitude:60,azimuth:12,shadowsEnabled:true};
it("linked render uses exactly the viewport's solar direction, including night and shadow toggle, over an independent saved option",()=>{
  expect(resolveRenderEnvironment(true,live,manual,physical,option)).toEqual({altitude:-3.25,azimuth:-120,shadowsEnabled:false});
  expect(resolveRenderEnvironment(true,{...live,sunAzimuthDeg:60},manual)).toEqual({altitude:-3.25,azimuth:60,shadowsEnabled:false});
});
it("unlinked render preserves independent manual, physical and selected option settings",()=>{
  expect(resolveRenderEnvironment(false,live,manual)).toEqual(manual);
  expect(resolveRenderEnvironment(false,live,manual,physical)).toEqual({...manual,...solarAngles(physical)});
  expect(resolveRenderEnvironment(false,live,manual,physical,option)).toEqual(option);
});
it("persists an actual below-horizon render view and its shadow switch",()=>{
  const v={id:"v",name:"Sunrise",createdAt:0,position:[1,2,3] as [number,number,number],target:[0,0,0] as [number,number,number],render:{mm:35,vertical:false,ev:-.5,altitude:-3.25,azimuth:-120,aperture:0,focus:10,sky:"",visible:true,shadowsEnabled:false,sunSource:"viewport" as const}};
  const result=deserializeTomo3DProject(serializeTomo3DProjectStrict({name:"Sun",namedViews:[v]}));
  expect(result.ok&&result.project.namedViews?.[0].render).toEqual(v.render);
});

it("legacy design sky defaults to enabled shadows and finite captured sun source is not stale physical site",()=>{
  expect(resolveRenderEnvironment(false,live,{...manual,shadowsEnabled:false},undefined,{altitude:20,azimuth:40})).toEqual({altitude:20,azimuth:40,shadowsEnabled:true});
  expect(savedViewUsesCapturedSun({sunSource:"viewport"})).toBe(true);
  expect(savedViewUsesCapturedSun({sunSource:"manual"})).toBe(true);
  expect(savedViewUsesCapturedSun({sunSource:"option"})).toBe(true);
  expect(savedViewUsesCapturedSun({sunSource:"physical"})).toBe(false);
  expect(savedViewUsesCapturedSun({})).toBe(false);
});
