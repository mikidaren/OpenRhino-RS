import {expect,it,vi} from "vitest";
import {makeBox} from "../../core/geometry/meshBuilders";
import {createExactRequests,type ExactScope} from "./exactRequest";
import type {CanonicalBody} from "../../api/canonicalKernel";
import type {CurveData} from "../../types/blueprint";

vi.mock("../../api/canonicalKernel",()=>({isCanonicalKernelEnabled:()=>true}));

const pair="ExactExtrude .2 Pair";
const rect=(id:string,x:number,y=0,w=3):CurveData=>({id,kind:"Polyline",closed:true,layer:"Walls",
  points:[[x,y],[x+w,y],[x+w,y+1],[x,y+1]].map(([u,v])=>({x:u!,y:v!,z:0}))});

function fixture(){
  const state:ExactScope={session:{},revision:0,mode:"extend",registry:null,
    meshes:[],curves:[rect("a",0),rect("b",5)],selection:[],curveSelection:["b","a"],face:null,
    layers:[{name:"Walls",color:[0,0,0]}],activeLayer:"Walls",
    hidden:[],locked:[],deleted:[],hiddenCurves:[],lockedCurves:[],busy:false,mixed:false,extras:false};
  const host={read:()=>state,commit:vi.fn(),log:vi.fn()};
  const solve=vi.fn(async (_cmd:string,layer:string,id:string)=>{
    const mesh={...makeBox(3,1,.2,{x:0,y:0,z:0}),layer,id};
    const body={format:"tomo.brep/1",shell:{id},placement:{origin:{x:0,y:0,z:0}}} as CanonicalBody;
    const owner={shellId:id,volume:.6,triangleFaceIds:Array(12).fill("side"),archive:{version:"canonical" as const,body}};
    return {mesh,owner,message:"solid"};
  });
  const request=createExactRequests(()=>{},async()=>solve);
  return {host,state,solve,request};
}

it("creates two separate canonical siblings in one patch, never publishing the first alone",async()=>{
  const {host,solve,request}=fixture();
  await request.dispatch(pair,host);
  expect(solve).toHaveBeenCalledTimes(2);
  expect(host.commit).toHaveBeenCalledTimes(1);
  const patch=host.commit.mock.calls[0]![0];
  expect(patch.sceneCurves).toEqual([]);
  expect(patch.selectedCurveIds).toEqual([]);
  expect(patch.exactRegistry.size).toBe(2);
  expect(patch.sceneMeshes.map((m:{id:string})=>m.id)).toEqual(solve.mock.calls.map(c=>c[2]));
});

it.each(["hidden","locked","mixed","layer","partial","same-id","duplicate-pick","extra","touch","overlap","nested","display-touch","z"] as const)(
  "refuses %s before either solve",async reason=>{
    const {host,state:s,request,solve}=fixture();
    if(reason==="locked") s.lockedCurves=["b"];
    if(reason==="hidden") s.hiddenCurves=["b"];
    if(reason==="layer") s.curves[1]!.layer="Other";
    if(reason==="mixed") s.mixed=true;
    if(reason==="partial") s.curveSelection=["b"];
    if(reason==="same-id") s.curves[1]!.id="a";
    if(reason==="duplicate-pick") s.curveSelection=["b","b"];
    if(reason==="extra") s.curves.push(rect("c",12));
    if(reason==="touch") s.curves[1]=rect("b",3);
    if(reason==="overlap") s.curves[1]=rect("b",2);
    if(reason==="nested") s.curves[1]!.points=s.curves[0]!.points.map(({x,y,z})=>({x:x*.5+.2,y:y*.5+.2,z}));
    if(reason==="display-touch") s.curves[1]=rect("b",3+1e-9);
    if(reason==="z") s.curves[1]!.points[0]!.z=1e-8;
    await request.dispatch(pair,host);
    expect(solve).not.toHaveBeenCalled();
    expect(host.commit).not.toHaveBeenCalled();
    expect(host.log).toHaveBeenCalledWith("error",expect.stringContaining("Pair"));
  });

it.each(["error","cancel","session","revision","locked","selection"] as const)(
  "discards both after second solve: %s",async reason=>{
    const {host,state:s,request,solve}=fixture();
    const run=solve.getMockImplementation()!;
    solve.mockImplementationOnce(run).mockImplementationOnce(async(...args)=>{
      if(reason==="error") throw Error("second rejected");
      if(reason==="cancel") request.cancel();
      if(reason==="session") s.session={};
      if(reason==="revision") s.revision++;
      if(reason==="locked") s.lockedCurves=["a"];
      if(reason==="selection") s.curveSelection=[];
      return run(...args);
    });
    await request.dispatch(pair,host);
    expect(solve).toHaveBeenCalledTimes(2);
    expect(host.commit).not.toHaveBeenCalled();
    expect(host.log).toHaveBeenCalledTimes(reason==="error"?1:0);
  });
