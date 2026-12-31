import {makeBox} from "../core/geometry/meshBuilders";
import {expect,it,vi} from "vitest";
import {routeBlockInstances,type BlockInstancesPorts,type BlockInstancesInput} from "./commands/dispatch/blockCommands";
import {applyInteractivePoint,applyInteractiveTextInput,startInteractiveSession} from "../rhino/interactive";
import type {CurveData} from "../types/blueprint";
import type {DocSnapshot} from "./types";
import {curveTransform} from "./curveAffine";
import {applyGroupCommand} from "./commands/workspaceMetadataCommands";

const ref=<T,>(current:T)=>({current});
const line=(id:string):CurveData=>({kind:"Line",closed:false,id,name:id,layer:"Default",points:[{x:2,y:2,z:0},{x:3,y:2,z:0}]});
it("completes Block at the picked base while Insert retains name, placement, scale and rotation",()=>{
  const begin=startInteractiveSession("Block",{Name:"Lobby door"},["a","b"]);
  const text=(session:typeof begin,raw:string)=>applyInteractiveTextInput(session,raw,[0,0,0],"Default",[]);
  const point=(session:typeof begin)=>applyInteractivePoint(session,[2,3,4],"Default",[]);
  const pick=point(begin);
  expect(pick.status).toBe("commit");
  expect(pick.blockAction).toMatchObject({name:"Block",point:[2,3,4],ids:["a","b"],options:{Name:"Lobby door"}});
  const post=startInteractiveSession("Block",{},[]);
  expect(point(post).session?.pickedPoints).toEqual([]);
  const selected={...post,selectedTargetIds:["a","b"]};
  expect(point(text(selected,"").session!).blockAction).toMatchObject({name:"Block",point:[2,3,4],ids:["a","b"]});
  const insert=startInteractiveSession("Insert",{},[]);
  expect(point(insert).session?.pickedPoints).toEqual([]);
  const place=point(text(insert,"Lobby door").session!);
  const scaled=text(place.session!,"2.5");
  expect(scaled.status).toBe("continue");
  expect(text(scaled.session!,"90").blockAction).toMatchObject({name:"Insert",point:[2,3,4],options:{Name:"Lobby door",Scale:"2.5",Angle:"90"}});
});
it("defines and inserts ordered individual slots; BlockEdit activates an existing instance without writing",()=>{
  const commit=vi.fn((_patch:Partial<DocSnapshot>)=>true), enterBlockEdit=vi.fn();
  const a=line("a"),b=line("b");
  const ports:BlockInstancesPorts={
    enterBlockEdit,groupEditCtxRef:ref(null),sceneMeshesRef:ref([]),sceneCurvesRef:ref([a,b]),
    selectedMeshIdsRef:ref([]),selectedCurveIdsRef:ref(["a","b"]),activeLayerRef:ref("Default"),
    blocksRef:ref([]),blockInstancesRef:ref([]),blockObjectMapRef:ref(new Map()),
    log:vi.fn(),pushHistory:vi.fn(),commit,refuseRectangleLegacyEdit:()=>false,allMeshesNow:()=>[],
    resolveSelected:()=>[],resolveSelectedCurves:()=>[a,b],curveTransform,uniqueMeshName:n=>n,
  };
  const execute=(name:string,input:Partial<BlockInstancesInput>={})=>routeBlockInstances(ports,{
    name,options:{Name:"LobbyDoor"},num:(_names,fallback)=>fallback,vec:()=>[1,2,0],applySelection:vi.fn(),...input,
  });
  execute("Block");
  expect(commit).toHaveBeenCalledOnce();
  expect(ports.pushHistory).not.toHaveBeenCalled();
  const created=commit.mock.calls[0]![0];
  expect(created.blocks?.[0]?.curves.map(c=>c.id)).toEqual(["a","b"]);
  expect(created.blockInstances?.[0]?.objectIds).toEqual(["a","b"]);
  ports.blocksRef.current=created.blocks!;
  ports.blockInstancesRef.current=created.blockInstances!;
  const owner=created.blockInstances![0]!;
  ports.blockObjectMapRef.current=new Map([["a",owner.id],["b",owner.id]]);
  execute("BlockEdit");
  expect(enterBlockEdit.mock.calls).toEqual([[owner.id]]);
  expect(commit).toHaveBeenCalledOnce();
  execute("Insert",{vec:()=>[10,20,0],num:([name],fallback)=>name==="Scale"?2:name==="Angle"?90:fallback});
  const inserted=commit.mock.calls[1]![0];
  expect(inserted.blockInstances?.[1]?.objectIds).toEqual(inserted.selectedCurveIds);
  expect(inserted.selectedCurveIds?.length).toBe(2);
  const first=inserted.sceneCurves?.[2]?.points[0];
  expect(first?.x).toBeCloseTo(10);expect(first?.y).toBeCloseTo(22);
});
it("refuses a duplicate ID or lone object as a new Group",()=>{
  const setGroupsLive=vi.fn(),host={groups:[],meshSelection:["a","a"],curveSelection:[],lang:"en-US" as const,
    visibleMeshes:()=>[{...makeBox(1,1,1,{x:0,y:0,z:0}),id:"a"}],visibleCurves:()=>[line("b")],applySelection:vi.fn(),setGroupsLive,refuseRectangleLegacyEdit:()=>false,log:vi.fn()};
  expect(applyGroupCommand("Group",{},host)).toBe(true);
  expect(setGroupsLive).not.toHaveBeenCalled();
  expect(applyGroupCommand("Group",{}, {...host,curveSelection:["retired"]})).toBe(true);
  expect(setGroupsLive).not.toHaveBeenCalled();
  expect(applyGroupCommand("Group",{Name:"Assembly"},{...host,curveSelection:["b"]})).toBe(true);
  expect(setGroupsLive.mock.calls).toEqual([[[{name:"Assembly",ids:["a","b"]}]]]);
});

it("inserts a default linked instance from a one-mesh definition in one history frame",()=>{
  const source={...makeBox(2,2,2,{x:0,y:0,z:0}),id:"one"};
  const commit=vi.fn((_patch:Partial<DocSnapshot>)=>true);
  const ports:BlockInstancesPorts={
    enterBlockEdit:vi.fn(),groupEditCtxRef:ref(null),sceneMeshesRef:ref([source]),sceneCurvesRef:ref([]),
    selectedMeshIdsRef:ref(["one"]),selectedCurveIdsRef:ref([]),activeLayerRef:ref("Default"),
    blocksRef:ref([]),blockInstancesRef:ref([]),blockObjectMapRef:ref(new Map()),log:vi.fn(),pushHistory:vi.fn(),commit,
    refuseRectangleLegacyEdit:()=>false,allMeshesNow:()=>[source],resolveSelected:()=>[source],
    resolveSelectedCurves:()=>[],curveTransform,uniqueMeshName:n=>n,
  };
  const request={options:{Name:"Pier"},vec:()=>[5,0,0] as [number,number,number],
    num:(_names:string[],fallback:number)=>fallback,applySelection:vi.fn()};
  routeBlockInstances(ports,{...request,name:"Block",vec:()=>[0,0,0]});
  ports.blocksRef.current=commit.mock.calls[0]![0].blocks!;
  ports.blockInstancesRef.current=commit.mock.calls[0]![0].blockInstances!;
  routeBlockInstances(ports,{...request,name:"Insert"});
  expect(commit).toHaveBeenCalledTimes(2);
  const added=commit.mock.calls[1]![0],owner=added.blockInstances?.[1],mesh=added.sceneMeshes?.[1];
  expect(owner).toMatchObject({blockName:"Pier",objectIds:[mesh?.id],insertion:[5,0,0]});
  expect(mesh?.positions[0]?.[0]).toBeCloseTo(source.positions[0]![0]+5);
  expect(ports.pushHistory).not.toHaveBeenCalled();
});
