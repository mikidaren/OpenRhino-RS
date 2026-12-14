import {expect,it,vi} from "vitest";
import type {CanonicalBody} from "../../api/canonicalKernel";
import {makeBox} from "../../core/geometry/meshBuilders";
import {ExactDocumentRegistry} from "./exactDocument";
import {createExactRequests,type Display,type ExactScope} from "./exactRequest";

vi.mock("../../api/canonicalKernel",()=>({isCanonicalKernelEnabled:()=>true}));

const command="ExactExtrude 3 Rect 6,0 10,0.25 Preview";
function fixture(){
  // Rotated 90°, with local X pointing north. World bounds are [2,4]×[0,1].
  const shape=(id:string)=>{
    const placement={origin:{x:4,y:0,z:0},x_axis:{x:0,y:1,z:0},y_axis:{x:-1,y:0,z:0},normal:{x:0,y:0,z:1}};
    const vertices=[[0,0,0],[1,0,0],[1,2,0],[0,2,0]].map(point=>({point}));
    const body={format:"tomo.brep/1",shell:{id},placement,vertices} as CanonicalBody;
    const owner={archive:{version:"canonical" as const,body},shellId:id,volume:3,triangleFaceIds:Array(12).fill("side")};
    const mesh={...makeBox(1,2,1.5,{x:3,y:.5,z:.75}),id,layer:"Walls"};
    return {mesh,owner,message:"created"};
  };
  const first=shape("one");
  const state:ExactScope={registry:ExactDocumentRegistry.from([first.owner]),meshes:[first.mesh],curves:[],
    session:{},revision:3,mode:"extend",layers:[{name:"Walls",color:[0,0,0]}],activeLayer:"Walls",
    face:null,selection:[],curveSelection:[],hidden:[],locked:[],deleted:[],hiddenCurves:[],lockedCurves:[],
    busy:false,mixed:false,extras:false,archPropsMap:{}};
  const host={read:()=>state,commit:vi.fn(),log:vi.fn()};
  const solve=vi.fn(async(_cmd:string,_layer:string,id:string)=>shape(id));
  let display:Display=null;
  const request=createExactRequests(d=>{display=d},async()=>solve);
  return {request,state,host,solve,screen:():Display=>display};
}
it("appends only after confirmation and retains the original immutable owner and cache",async()=>{
  const {host,request,screen,state,solve}=fixture();
  await request.dispatch(command,host);
  const shot=screen()!;
  expect(solve).toHaveBeenCalledTimes(1);
  expect(host.commit).not.toHaveBeenCalled();
  for(const save of ["Save","SaveAs"])expect(request.dispatch(save,host)).toBeUndefined();
  expect(screen()).toBe(shot);
  request.confirm(shot.ticket);request.confirm(shot.ticket);
  expect(host.commit).toHaveBeenCalledTimes(1);
  const patch=host.commit.mock.calls[0]![0];
  expect(patch.sceneCurves).toBeUndefined();
  expect(patch.sceneMeshes[0]).toBe(state.meshes[0]);
  expect(patch.exactRegistry.get("one")).toBe(state.registry!.get("one"));
  expect(patch.exactRegistry.size).toBe(2);
});

it.each(["4,0 5,1","3,0 6,1","2.1,0.1 3,.9","4.00000001,0 6,1","6,0 6,1","6,0,1 8,1","6,0 9,NaN"])(
  "does not solve unsafe world bounds or malformed corners: %s",async corners=>{
    const {host,request,solve}=fixture();
    await request.dispatch("ExactExtrude 3 Rect "+corners+" Preview",host);
    expect(solve).not.toHaveBeenCalled();
    expect(host.log).toHaveBeenCalledWith("error",expect.stringContaining("Rect"));
  });

it.each(["layer","selection","curve","revision","session","hidden","locked","other","dispose"] as const)(
  "revokes even a ready rectangle: %s",async change=>{
    const {host,request,screen,state:s}=fixture();
    await request.dispatch(command,host);
    const receipt=screen()!.ticket;
    if(change==="layer") s.layers=s.layers.slice();
    if(change==="selection") s.selection=[];
    if(change==="curve") s.curveSelection=[];
    if(change==="hidden") s.hidden=["one"];
    if(change==="locked") s.locked=["one"];
    if(change==="session") s.session={};
    if(change==="revision") s.revision++;
    if(change==="other") request.dispatch("Volume",host);
    if(change==="dispose") request.dispose();
    request.confirm(receipt);
    expect(host.commit).not.toHaveBeenCalled();
  });

it.each(["no-preview","empty","third","busy","selected","face","hidden-layer","wrong-layer"] as const)(
  "guards the original owner before preview: %s",async change=>{
    const {host,request,state:s,solve}=fixture();
    if(change==="empty"){s.registry=null;s.meshes=[];}
    if(change==="third")s.meshes.push({...s.meshes[0]!,id:"stray"});
    if(change==="busy")s.busy=true;
    if(change==="selected")s.selection=["one"];
    if(change==="face")s.face={kind:"face"} as NonNullable<typeof s.face>;
    if(change==="hidden-layer")s.layers[0]!.layerHidden={meshIds:["one"],curveIds:[]};
    if(change==="wrong-layer")s.activeLayer="Other";
    await request.dispatch(change==="no-preview"?command.replace(" Preview",""):command,host);
    expect(solve).not.toHaveBeenCalled();
    expect(host.commit).not.toHaveBeenCalled();
  });
