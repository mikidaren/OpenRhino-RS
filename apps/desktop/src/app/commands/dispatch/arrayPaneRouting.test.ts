import {expect,it,vi} from "vitest";
import {applyExactArrayOutcomeV2} from "../../exactArrayToolV2";
import {bindKernelViewportV2} from "../../kernelViewportV2";
import type {KernelReadProjectionV2} from "../../kernelReadProjectionV2";
import {resolveCommandInput} from "../../../rhino/commands";
import {applyInteractiveTextInput,finishInteractiveSession} from "../../../rhino/interactive";
import type {CameraPreset,InteractiveSessionState} from "../../../types/blueprint";
import {WORLD_FRONT_CPLANE,WORLD_TOP_CPLANE,type CPlaneState} from "../../../viewport/cplane";
import {runParsedCommandV2,type RunParsedCommandV2Ports} from "./runParsedCommandV2";

const xyz=(x:number,y:number,z:number)=>({x,y,z});
const lease={documentId:"array-pane",revision:1};
const view:KernelReadProjectionV2={...lease,caches:[],unavailable:[],undoDepth:1,redoDepth:0,curveCaches:[{
  entityId:"line",representation:"line",placement:{origin:xyz(0,0,0),x_axis:xyz(1,0,0),y_axis:xyz(0,1,0),normal:xyz(0,0,1)},
  positions:[[0,0,0],[1,2,3]],
}]};

it.each([
  ["front default","front",WORLD_TOP_CPLANE,[xyz(.6,0,0),xyz(0,0,-.45)]],
  ["right default","right",WORLD_TOP_CPLANE,[xyz(0,.6,0),xyz(0,0,-.45)]],
  ["top default","top",WORLD_TOP_CPLANE,[xyz(.6,0,0),xyz(0,-.45,0)]],
  ["explicit Front in Right","right",WORLD_FRONT_CPLANE,[xyz(.6,0,0),xyz(0,0,-.45)]],
] as const)("uses the effective construction plane for %s Array",async(_,pane:CameraPreset,plane:CPlaneState,expected)=>{
  const viewV2=bindKernelViewportV2(view,()=>lease);
  const pick={...lease,kind:"curve" as const,entityId:"line"};
  viewV2.mintCurveAuthority(pick,()=>true);
  const selection={view,group:{bodies:[],curves:[pick]}};
  const execute=vi.fn(async()=>({kind:"published",revision:2}));
  const owner={controller:{canSave:()=>true,execute}};
  const interactiveSessionRef={current:null as InteractiveSessionState|null};
  const executeParsedBody=vi.fn();
  const ports={
    documentStore:{getKernelReadProjectionV2:()=>view},
    rhinoOptionsRef:{current:{units:"m"}},interactiveSessionRef,cplaneRef:{current:plane},
    log:vi.fn(),exactV2:{active:()=>owner,current:()=>lease,locked:()=>true},viewV2,
    exactPicks:{get:()=>selection},exactEligible:()=>false,readPane:()=>pane,
    primitiveGate:{reset:()=>{}},featurePicker:{cancel:()=>{}},
    exactCurveEdit:{retireOrdered:()=>false,cancel:()=>{}},exactSurface:{cancel:()=>{}},solidTool:{cancel:()=>{}},
    setArraySession:(s:InteractiveSessionState)=>{interactiveSessionRef.current=s;},executeParsedBody,
  } as unknown as RunParsedCommandV2Ports;
  await runParsedCommandV2(ports,resolveCommandInput("Array",undefined,{authority:"exactV2"})!);
  let s=interactiveSessionRef.current!;
  for(const token of ["2","2","1","XSpacing=600mm","YSpacing=-450mm"])
    s=applyInteractiveTextInput(s,token,[0,0,0],"Default",[]).session!;
  applyExactArrayOutcomeV2(s.exactArray!,finishInteractiveSession(s,"Default"));
  expect(executeParsedBody).not.toHaveBeenCalled();
  expect(execute).toHaveBeenCalledOnce();
  expect(execute).toHaveBeenCalledWith(lease,expect.objectContaining({type:"array_batch",
    pattern:{kind:"rectangular",counts:[2,2,1],world_steps:[...expected,xyz(0,0,0)]},
    outputs:Array.from({length:3},()=>expect.objectContaining({kind:"entity",entity_id:expect.any(String)})),
  }));
});
