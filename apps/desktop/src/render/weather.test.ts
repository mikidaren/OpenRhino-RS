import {afterEach,expect,it,vi} from "vitest";
import {advanceWind,weatherAtFrame,buildWeatherRadiance,cloudPresets,defaultWeather,validWeather,type WeatherSettings} from "./weather";
import {configureWeather,recordedWeatherTexture,retainWeather,weatherForSave,weatherStatusSnapshot} from "./weatherTexture";
import {changeWeather,currentEnvironment,projectEnvironment,restoreEnvironment,setHdri} from "../viewport/hdri";
import {captureMetadata} from "../app/kernelSessionProjectHostV2";
import {deserializeTomo3DProject,serializeTomo3DProjectStrict} from "../core/projectIO";
import {readScene} from "../scenes/model";
import {findCommandSpec} from "../rhino/commands";
import {RIBBON_GROUPS} from "../rhino/toolbarConfig";
import {submitNamedTool} from "../__tests__/submitNamedTool";
import {showWeatherPanel,weatherPanelSnapshot} from "./weatherPanelState";
const settings={...defaultWeather,enabled:true,...cloudPresets.broken};
const pixels=(s:WeatherSettings)=>buildWeatherRadiance(s,64,32).pixels;
const difference=(a:Float32Array,b:Float32Array)=>a.reduce((n,v,i)=>n+(Math.abs(v-b[i])>.01?1:0),0);
afterEach(()=>{restoreEnvironment({sky:"",visible:true});showWeatherPanel(null);vi.useRealTimers();vi.unstubAllGlobals();});
it("generates deterministic radiance and every actual appearance control changes it",()=>{
  const cloudy=pixels(settings);expect(cloudy).toEqual(pixels(settings));
  const clear=pixels({...settings,coverage:0});expect(clear).toEqual(pixels({...settings,density:0}));
  expect(difference(cloudy,clear)).toBeGreaterThan(300);
  for(const change of [{shape:"stratus" as const},{shape:"cirrus" as const},{coverage:25},{density:.1},{altitudeM:4000},{thicknessM:200},{scaleM:3500},{softness:.95},{brightness:1.6},{seed:11}])
    expect(difference(cloudy,pixels({...settings,...change}))).toBeGreaterThan(20);
  expect(cloudy.every(Number.isFinite)).toBe(true);
  const texture=recordedWeatherTexture({...settings,quality:"preview"});expect(texture.image.width).toBe(256);expect(texture.image.height).toBe(128);expect(texture.image.data).toBeInstanceOf(Uint16Array);texture.dispose();
  expect(buildWeatherRadiance({...settings,coverage:0,quality:"high"}).width).toBe(512);
});
it("advects real clouds along the stated travel bearing without rotating a frozen sky",()=>{
  const north=advanceWind({...settings,windSpeedMps:4,windBearingDeg:0,timeScale:10},2);
  expect(north.offsetEastM).toBe(0);expect(north.offsetNorthM).toBe(80);
  const east=advanceWind({...settings,windSpeedMps:4,windBearingDeg:90,timeScale:10},2);
  expect(east.offsetEastM).toBe(80);expect(east.offsetNorthM).toBeCloseTo(0);
  expect(pixels({...settings,shape:"cirrus",windBearingDeg:0})).toEqual(pixels({...settings,shape:"cirrus",windBearingDeg:240}));
  expect(difference(pixels(settings),pixels({...settings,...east}))).toBeGreaterThan(20);
  expect(difference(pixels({...settings,...east}),pixels({...settings,...north}))).toBeGreaterThan(20);
  const env={sky:"",visible:true,weather:{...settings,animate:true,windSpeedMps:4,windBearingDeg:90,timeScale:10}};
  expect(weatherAtFrame(env,48,24).weather?.offsetEastM).toBe(80);expect(weatherAtFrame(env,48,24)).toEqual(weatherAtFrame(env,48,24));
});
it("runs one active producer, advances phase and releases it when the last consumer closes",()=>{
  vi.useFakeTimers({toFake:["setTimeout","clearTimeout","performance"]});
  class FakeWorker {
    static all:FakeWorker[]=[];requests:{id:number;settings:WeatherSettings}[]=[];terminated=false;
    onmessage?:((e:{data:unknown})=>void);onerror?:()=>void;
    constructor(){FakeWorker.all.push(this);}
    postMessage(r:{id:number;settings:WeatherSettings}){this.requests.push(r);}
    complete(){const r=this.requests[this.requests.length-1];this.onmessage?.({data:{id:r.id,...buildWeatherRadiance(r.settings,16,8)}});}
    terminate(){this.terminated=true;}
  }
  vi.stubGlobal("Worker",FakeWorker);
  const moving={...settings,animate:true,windSpeedMps:10,windBearingDeg:90,timeScale:20};
  configureWeather(moving);vi.advanceTimersByTime(1000);expect(FakeWorker.all).toHaveLength(0);
  const first=retainWeather(),second=retainWeather();
  try{
    vi.advanceTimersByTime(1);expect(FakeWorker.all).toHaveLength(1);const producer=FakeWorker.all[0];expect(producer.requests).toHaveLength(1);producer.complete();
    vi.advanceTimersByTime(250);expect(producer.requests).toHaveLength(1);vi.advanceTimersByTime(1250);expect(producer.requests).toHaveLength(2);producer.complete();
    expect(weatherForSave(moving).offsetEastM).toBeGreaterThan(0);
    first();expect(producer.terminated).toBe(false);
    second();expect(producer.terminated).toBe(true);vi.advanceTimersByTime(1000);expect(producer.requests).toHaveLength(2);
  }finally{first();second();configureWeather(defaultWeather);}
});
it("keeps the chosen HDRI and persists weather in project and named-view metadata",()=>{
  const chosen={...settings,animate:true,windSpeedMps:7,offsetEastM:120,offsetNorthM:-30};
  restoreEnvironment({sky:"venice_sunset",visible:false,weather:chosen});expect(currentEnvironment()).toEqual({sky:"venice_sunset",visible:false,weather:chosen});
  setHdri({sky:"studio_small_08",visible:true});expect(projectEnvironment().weather).toEqual(chosen);
  const env=projectEnvironment(),saved=serializeTomo3DProjectStrict({name:"Cloud test",environment:env}),reopened=deserializeTomo3DProject(saved);
  expect(reopened.ok&&reopened.project.environment).toEqual(env);expect(captureMetadata({name:"Cloud test",environment:env}).environment).toEqual(env);
  expect(readScene({mask:["sky"],sky:currentEnvironment()})?.sky).toEqual(env);
  expect(validWeather({...chosen,windSpeedMps:Infinity})).toBeUndefined();
  changeWeather({enabled:false});expect(currentEnvironment().sky).toBe("studio_small_08");expect(currentEnvironment().weather?.enabled).toBe(false);
  restoreEnvironment({sky:"kloppenheim_06",visible:true});expect(currentEnvironment()).toEqual({sky:"kloppenheim_06",visible:true});
});
it("routes the actual adjacent Clouds and Wind toolbar commands into the shared panel",async()=>{
  const render=RIBBON_GROUPS.Render.flatMap(g=>g.commands),sun=render.indexOf("Sun");
  expect(render.slice(sun,sun+3)).toEqual(["Sun","Clouds","Wind"]);expect(findCommandSpec("Clouds")?.name).toBe("Clouds");
  expect(await submitNamedTool("Clouds")).toContain("last:Clouds");expect(weatherPanelSnapshot()).toBe("clouds");
  expect(await submitNamedTool("WindSettings")).toContain("last:Wind");expect(weatherPanelSnapshot()).toBe("wind");
  await submitNamedTool("Wind");expect(weatherPanelSnapshot()).toBeNull();
});

it("keeps a valid sky during background generation, pauses the producer, and skips invisible clear-sky motion",()=>{
  vi.useFakeTimers({toFake:["setTimeout","clearTimeout","performance"]});
  class FakeWorker {
    static all:FakeWorker[]=[];requests:{id:number;settings:WeatherSettings}[]=[];terminated=false;
    onmessage?:((e:{data:unknown})=>void);onerror?:((e:{message:string})=>void);
    constructor(){FakeWorker.all.push(this);}
    postMessage(r:{id:number;settings:WeatherSettings}){this.requests.push(r);}
    complete(){const r=this.requests[this.requests.length-1];this.onmessage?.({data:{id:r.id,...buildWeatherRadiance(r.settings,16,8)}});}
    terminate(){this.terminated=true;}
  }
  vi.stubGlobal("Worker",FakeWorker);
  const moving={...settings,animate:true,windSpeedMps:50,timeScale:10};
  configureWeather(moving);const release=retainWeather();
  try {
    vi.advanceTimersByTime(1);const first=FakeWorker.all[0];expect(weatherStatusSnapshot()).toMatchObject({available:false,pending:true});
    first.complete();expect(weatherStatusSnapshot()).toMatchObject({available:true,pending:false});
    vi.advanceTimersByTime(750);expect(first.requests).toHaveLength(2);expect(weatherStatusSnapshot()).toMatchObject({available:true,pending:false});
    configureWeather({...weatherForSave(moving),animate:false});
    expect(first.terminated).toBe(true);vi.advanceTimersByTime(3000);expect(first.requests).toHaveLength(2);expect(FakeWorker.all).toHaveLength(1);
    configureWeather({...weatherForSave(moving),coverage:0});vi.advanceTimersByTime(41);const clear=FakeWorker.all[1];clear.complete();
    expect(clear.terminated).toBe(true);vi.advanceTimersByTime(5000);expect(clear.requests).toHaveLength(1);
    configureWeather({...weatherForSave(moving),coverage:90,animate:false});vi.advanceTimersByTime(41);const failed=FakeWorker.all[2];failed.onerror?.({message:"test transient fault"});
    expect(weatherStatusSnapshot()).toEqual({available:true,pending:false,error:"test transient fault"});
  } finally {release();configureWeather(defaultWeather);}
});
