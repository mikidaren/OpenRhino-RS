import {expect,it,vi} from "vitest";
import type {MeasurementUnit} from "../../../core/measurement";
import {resolveCommandInput} from "../../../rhino/commands";
import {WORLD_FRONT_CPLANE} from "../../../viewport/cplane";
import {parseVecOpt} from "../../sceneHelpers";
import {routeConstructionPlanes,type ConstructionPlanesInput,type ConstructionPlanesPorts} from "./constructionPlaneCommands";

vi.mock("../../appHelpers",()=>({saveNamedCPlanes:vi.fn()}));
vi.mock("../../../viewport/gumball",()=>({planarMeshNormal:vi.fn()}));
vi.mock("../../../api/bridge",()=>({computeMeshStats:vi.fn()}));

function run(text:string,units:MeasurementUnit="mm") {
  const parsed=resolveCommandInput(text)!;
  const cplaneRef={current:WORLD_FRONT_CPLANE};
  const log=vi.fn(), setCPlaneLive=vi.fn<ConstructionPlanesInput["setCPlaneLive"]>();
  const ports={cplaneRef,log,rhinoOptionsRef:{current:{units}}} as unknown as ConstructionPlanesPorts;
  routeConstructionPlanes(ports,{parsed,name:parsed.spec.name,options:parsed.options,
    vec:(keys,fallback)=>parseVecOpt(parsed.options,keys,fallback),setCPlaneLive});
  return {plane:setCPlaneLive.mock.calls[0]?.[0],setCPlaneLive,log};
}

it.each([
  ["CPlaneOrigin Point=600mm,-3,0","mm",[.6,-.003,0]],
  ["CPlaneOrigin 600,-3,0","mm",[.6,-.003,0]],
  ["CPlaneOrigin Point=600mm,-3,0","m",[.6,-3,0]],
  ["CPlaneOrigin Origin=600mm,-3cm,0","m",[.6,-.03,0]],
  ["CPlaneOrigin 600mm","m",[.6,0,0]],
  ["CPlaneOrigin Point=600mm,-3","mm",[.6,-.003,0]],
  ["CPlaneOrigin -.25,600mm","m",[-.25,.6,0]],
  ['CPlaneOrigin Point="0, -.3cm"',"mm",[0,-.003,0]],
  ["CPlaneOrigin Point=0,0,0","mm",[0,0,0]],
  ["CPlaneOrigin","mm",[0,0,0]],
] as const)("preserves the frame and uses the authored lengths for %s", (text,units,origin)=>{
  expect(run(text,units).plane).toEqual({...WORLD_FRONT_CPLANE,origin});
});

it("uses explicit mixed-suffix and document-unit points for CPlane3Pt",()=>{
  const expected={name:"3-Point",origin:[.6,-.003,0],xAxis:[1,0,0],yAxis:[0,1,0]};
  expect(run("CPlane3Pt Base=600mm,-3,0 PointX=1.6m,-3,0 PointY=60cm,997,0").plane).toEqual(expected);
  expect(run("CPlane3Pt Base=600mm,-3 PointX=1.6m,-3 PointY=60cm,997").plane).toEqual(expected);
});

it("retains the existing metre defaults when guides are not supplied",()=>{
  expect(run("CPlane3Pt").plane)
    .toEqual({name:"3-Point",origin:[0,0,0],xAxis:[1,0,0],yAxis:[0,1,0]});
  const moved=run("CPlane3Pt Origin=250,250,0").plane!;
  expect(moved.origin).toEqual([.25,.25,0]);
  expect(moved.xAxis[0]).toBeCloseTo(3/Math.sqrt(10),14);
  expect(moved.xAxis[1]).toBeCloseTo(-1/Math.sqrt(10),14);
});

it.each(["CPlaneOrigin Point=600mm,invalid,0","CPlane3Pt XPoint=1m,2cm,invalid"])("keeps the old plane for malformed explicit coordinates: %s",text=>{
  const {plane,log}=run(text);
  expect(plane).toBeUndefined();
  expect(log).toHaveBeenCalledWith("error",expect.stringContaining("coordinates"));
});
