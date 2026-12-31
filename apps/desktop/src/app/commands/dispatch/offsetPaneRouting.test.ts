import {expect,it,vi} from "vitest";
import {resolveCommandInput} from "../../../rhino/commands";
import {WORLD_FRONT_CPLANE,WORLD_RIGHT_CPLANE,WORLD_TOP_CPLANE} from "../../../viewport/cplane";
import {runParsedCommandV2,type RunParsedCommandV2Ports} from "./runParsedCommandV2";

const shifted={...WORLD_TOP_CPLANE,origin:[1,2,3] as [number,number,number]};
const xyz=([x,y,z]:readonly number[])=>({x,y,z});
it.each([
  ["front",WORLD_TOP_CPLANE,WORLD_FRONT_CPLANE],
  ["right",WORLD_TOP_CPLANE,WORLD_RIGHT_CPLANE],
  ["top",WORLD_TOP_CPLANE,WORLD_TOP_CPLANE],
  ["right",shifted,shifted],
] as const)("launches exact Offset in %s from the effective native chart",async(pane,plane,expected)=>{
  const start=vi.fn(),executeParsedBody=vi.fn();
  const ports={
    documentStore:{getKernelReadProjectionV2:()=>({caches:[],unavailable:[],curveCaches:[{}]}),session:{}},
    rhinoOptionsRef:{current:{units:"m"}},interactiveSessionRef:{current:null},
    cplaneRef:{current:plane},readPane:()=>pane,
    exactEligible:()=>false,exactV2:{locked:()=>true,active:()=>({})},primitiveGate:{reset:vi.fn()},
    featurePicker:{cancel:vi.fn()},exactCurveEdit:{start,cancel:vi.fn()},
    exactSurface:{cancel:vi.fn()},solidTool:{cancel:vi.fn()},executeParsedBody,
  } as unknown as RunParsedCommandV2Ports;
  await runParsedCommandV2(ports,resolveCommandInput("Offset Distance=600mm",undefined,{authority:"exactV2"})!);
  expect(executeParsedBody).not.toHaveBeenCalled();
  expect(start).toHaveBeenCalledOnce();
  expect(start).toHaveBeenCalledWith("Offset","Distance=600mm","m",expect.objectContaining({
    origin:xyz(expected.origin),x_axis:xyz(expected.xAxis),y_axis:xyz(expected.yAxis),
  }),expect.any(Function));
});
