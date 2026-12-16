import {expect,it,vi} from "vitest";
import {makeBox} from "../../core/geometry/meshBuilders";
import type {CanonicalBody} from "../../api/canonicalKernel";
import type {SubObjectSelection} from "../../types/blueprint";
import type {ExactScope,Host} from "./exactRequest";
import {armSketchExactBoxPull,sketchExactBoxTarget} from "./sketchExactBoxPull";

function seed(){
  const source={...makeBox(4,3,2,{x:0,y:0,z:1}),id:"box",layer:"Default"};
  const ids=["z+","z-","y+","y-","x+","x-"].map(x=>"box/face/"+x);
  const graph={
    format:"tomo.brep/1",shell:{id:"box",faces:ids,topFace:ids[0]!},
    placement:{normal:{x:0,y:0,z:1}},
    vertices:[-2,2].flatMap(x=>[-1.5,1.5].flatMap(y=>[0,2].map(z=>({point:[x,y,z]})))),
    edges:Array(12).fill({}),faces:ids.map(id=>({id,loops:[id+"/loop"]})),loops:ids.map(()=>({inner:false})),
  } as unknown as CanonicalBody;
  // UI authority fixture. Real topology/geometry is checked in the full
  // model and existing canonical worker; never trust a mock as geometry.
  const owner={shellId:"box",archive:{version:"canonical",body:graph},triangleFaceIds:ids.flatMap(id=>[id,id])};
  const registry={size:1,get:(id:string)=>id===source.id?owner:undefined};
  const face={meshId:"box",kind:"face",normal:[0,0,1],triangleIndices:[0,1]} as SubObjectSelection;
  let view=true,session={};
  const scope={registry,meshes:[source],layers:[{name:"Default",color:[30,30,30]}],face,pick:{current:()=>true},
    curves:[],selection:[],curveSelection:[],hidden:[],locked:[],deleted:[],extras:false,busy:false,mixed:false,
    session,revision:0,mode:"extrude"} as unknown as ExactScope;
  const log=vi.fn(),commit=vi.fn();
  const host={read:()=>scope,log,commit} as Host;
  return {source,face,graph,scope,host,view:()=>view,changeView:()=>{view=false;}};
}
it("requires one live Box top identity; rejects a side, mixed receipt, non-box profile and hidden or replaced targets",()=>{
  const s=seed(),{scope,face,source}=s;
  expect(sketchExactBoxTarget(scope,face,source)?.faceId).toBe("box/face/z+");
  for(const pick of [{...face,triangleIndices:[0,2]},{...face,triangleIndices:[2,3]},{...face,normal:[1,0,0] as [number,number,number]}])
    expect(sketchExactBoxTarget(scope,pick,source)).toBeUndefined();
  expect(sketchExactBoxTarget({...scope,hidden:["box"]},face,source)).toBeUndefined();
  expect(sketchExactBoxTarget(scope,face,{...source})).toBeUndefined();
  s.graph.loops[0]!.inner=true;
  expect(sketchExactBoxTarget(scope,face,source)).toBeUndefined();
});

it("commits once only for the exact current and actually painted receipt",async()=>{
  const s=seed(),{host,face,source,view}=s;
  const session={preview:vi.fn(async()=>({patch:{sceneMeshes:[source]}})),confirm:vi.fn(async()=>{}),close:vi.fn()};
  const arm=armSketchExactBoxPull(host,face,source,view,async()=>({start:vi.fn(()=>session) as never,dispose:vi.fn()}))!;
  const stale=await arm.preview(.2);
  const next=await arm.preview(.25);
  expect(next?.distance).toBe(.25);
  expect(arm.markRendered(stale!)).toBe(false);
  expect(await arm.confirm(next!)).toBe(false);
  expect(arm.markRendered(next!)).toBe(true);
  expect(await Promise.all([arm.confirm(next!),arm.confirm(next!)])).toEqual([true,false]);
  expect(session.confirm).toHaveBeenCalledTimes(1);
});

it("drops a late worker response after a view change or a newer sample", async ()=>{
  const s=seed(),{host,face,source,view}=s;
  let release!:()=>void;
  const first=new Promise<void>(resolve=>{release=resolve;});
  const preview=vi.fn(async(distance:number)=>{if(distance===.2)await first;return {patch:{sceneMeshes:[source]}};});
  const session={preview,confirm:vi.fn(async()=>{}),close:vi.fn()};
  const arm=armSketchExactBoxPull(host,face,source,view,async()=>({start:vi.fn(()=>session) as never,dispose:vi.fn()}))!;
  const pending=arm.preview(.2);
  await Promise.resolve();await Promise.resolve();await Promise.resolve();
  expect(preview).toHaveBeenCalledWith(.2);
  const newest=arm.preview(.3);release();
  expect(await pending).toBeUndefined();
  const receipt=await newest;
  expect(receipt?.distance).toBe(.3);
  expect(arm.markRendered(receipt!)).toBe(true);
  s.changeView();
  expect(await arm.confirm(receipt!)).toBe(false);
  expect(session.confirm).not.toHaveBeenCalled();
});
