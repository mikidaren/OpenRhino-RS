import {expect,it} from "vitest";
import {OrthographicCamera,Vector3} from "three";
import {DEFAULT_AIDS} from "../app/constants";
import {startInteractiveSession,applyInteractivePoint} from "../rhino/interactive";
import {stagedCopySnaps,stagedCopySnapQuery} from "./stagedCopySnaps";
import {queryViewportOsnap} from "./viewportOsnapQuery";
import type {KernelReadProjectionV2} from "../app/kernelReadProjectionV2";
const xyz={x:0,y:0,z:0},pose={origin:xyz,x_axis:{...xyz,x:1},y_axis:{...xyz,y:1},normal:{...xyz,z:1}};
const curve={entityId:"line",representation:"line" as const,placement:pose,positions:[[0,0,0],[2,0,0]] as const};
const view:KernelReadProjectionV2={documentId:"doc",revision:1,undoDepth:1,redoDepth:0,caches:[],curveCaches:[curve],unavailable:[]};
function setup(){
  const camera=new OrthographicCamera(-10,10,10,-10,.01,100);camera.position.set(0,0,15);camera.updateMatrixWorld();
  const context={aids:{...DEFAULT_AIDS,osnap:true,osnapFilters:{...DEFAULT_AIDS.osnapFilters,point:false,vertex:false}},
    layout:"single" as const,options:undefined,panes:new Map([["top" as const,{camera,target:new Vector3()}]]),
    canvasWrapEl:{getBoundingClientRect:()=>({left:0,top:0,width:1000,height:1000})} as HTMLDivElement,candidates:[],segments:[]};
  let session={...startInteractiveSession("Copy",{},["line"]),exactCopySnapSource:{view,selection:{targets:[{kind:"entity" as const,id:"line"}],bodies:[],curves:[curve]}}};
  const land=(point:[number,number,number])=>{session=applyInteractivePoint(session,point,"Default",[],"m").session as typeof session;};
  const pick=(x:number,y:number)=>queryViewportOsnap(500+50*x,500-50*y,"top",{...context,commandName:session.commandName,pickedPoints:session.pickedPoints,copySession:session});
  return {land,pick,context,get session(){return session;},undo(){session={...session,pickedPoints:session.pickedPoints.slice(0,-1)};},cancel(){session={...session,commandName:"Line"};}};
}
it("snaps translated real curve End, Mid and Near only at staged destinations; undo and cancellation remove them",()=>{
  const f=setup();f.land([0,0,0]);
  expect(f.pick(6,1)).toBeNull();
  f.land([4,1,0]);
  expect(f.pick(6.04,1)).toMatchObject({kind:"End",point:[6,1,0]});
  expect(f.pick(5.04,1)).toMatchObject({kind:"Mid",point:[5,1,0]});
  expect(f.pick(4.5,1.04)).toMatchObject({kind:"Near",point:[4.5,1,0]});
  f.land(f.pick(6.04,1)!.point);
  expect(f.pick(8.04,1)).toMatchObject({kind:"End",point:[8,1,0]});
  f.undo();
  expect(f.pick(8,1)).toBeNull();
  expect(f.pick(6,1)).toMatchObject({kind:"End",point:[6,1,0]});
  f.context.aids.osnap=false;
  expect(f.pick(6,1)).toBeNull();
  f.context.aids.osnap=true;
  f.cancel();
  expect(f.pick(6,1)).toBeNull();
});


it("uses true topology vertices and midpoint rather than sampled tessellation vertices, including transformed visible occurrences",()=>{
  const body={bodyId:"b",placement:{...pose,origin:{x:10,y:2,z:1}},positions:[],normals:[],indices:[],triangleFaceIds:[],
    edges:[[0,0,0],[1,1,0],[1,1,0],[2,0,0]] as const,edgeSegmentIds:["e","e"],
    topologyVertices:[{id:"v1",position:[0,0,0] as const},{id:"v2",position:[2,0,0] as const}],
    topologyEdgeSnaps:[{id:"e",start:"v1",end:"v2",midpoint:[1,2,0] as const}]};
  const source={view,selection:{targets:[{kind:"instance" as const,id:"occ"}],bodies:[],curves:[],instances:["occ"]}};
  const session={...startInteractiveSession("Copy",{},["occ"]),exactCopySnapSource:source,pickedPoints:[[0,0,0],[0,3,0],[2,3,0]] as [number,number,number][]};
  const rows=stagedCopySnaps(session,(_view,id)=>id==="occ"?{...view,caches:[body],curveCaches:[]}:undefined)!;
  expect(rows.points.filter(p=>p.kind==="End").map(p=>p.point)).toEqual([[10,5,1],[12,5,1],[14,5,1]]);
  expect(rows.points.filter(p=>p.kind==="Mid").map(p=>p.point)).toEqual([[11,7,1],[13,7,1]]);
  expect(rows.points.some(p=>p.point.every((v,i)=>v===[11,6,1][i]))).toBe(false);
  expect(stagedCopySnaps(session)).toBe(rows);
});

it("retains mixed batches' actual translated point/segment identities when adding and undoing many stations",()=>{
  const lineRows=Array.from({length:120},(_,i)=>({...curve,entityId:"line-"+i,placement:{...pose,origin:{x:i*4,y:0,z:0}}}));
  const bodies=Array.from({length:60},(_,i)=>({bodyId:"body-"+i,openShell:i%2===0,placement:{...pose,origin:{x:i*6,y:10,z:0}},
    positions:[[0,0,0],[2,0,0],[0,2,0]] as const,normals:[],indices:[],triangleFaceIds:[],edges:[[0,0,0],[2,0,0],[2,0,0],[0,2,0],[0,2,0],[0,0,0]] as const,
    edgeSegmentIds:["e0","e1","e2"],topologyVertices:[{id:"v1",position:[0,0,0] as const},{id:"v2",position:[2,0,0] as const},{id:"v3",position:[0,2,0] as const}],
    topologyEdgeSnaps:[{id:"e0",start:"v1",end:"v2",midpoint:[1,0,0] as const},{id:"e1",start:"v2",end:"v3",midpoint:[1,1,0] as const},{id:"e2",start:"v3",end:"v1",midpoint:[0,1,0] as const}]}));
  const pts=Array.from({length:20},(_,i)=>({entityId:"p"+i,point:{x:i*3,y:20,z:1}}));
  const targets=[...lineRows.map(c=>({kind:"entity" as const,id:c.entityId})),...bodies.map(b=>({kind:"entity" as const,id:b.bodyId})),
    ...pts.map(p=>({kind:"entity" as const,id:p.entityId})),{kind:"instance" as const,id:"occ"}];
  const source={view,selection:{targets,bodies,curves:lineRows,points:pts,instances:["occ"]}};
  let occurrenceCalls=0;
  const occurrence=()=>{occurrenceCalls++;return {...view,caches:[],curveCaches:[{...curve,placement:{...pose,origin:{x:1,y:25,z:3}}}]};};
  const make=(n:number)=>({...startInteractiveSession("Copy",{},targets.map(t=>t.id)),exactCopySnapSource:source,
    pickedPoints:[[0,0,0],...Array.from({length:n},(_,i)=>[0,(i+1)*100,0] as [number,number,number])] as [number,number,number][]});
  const first=stagedCopySnaps(make(6),occurrence)!;
  const nextSession=make(7),next=stagedCopySnaps(nextSession,occurrence)!;
  expect(occurrenceCalls).toBe(1);
  expect(next.points.length).toBe(first.points.length*7/6);
  expect(next.segments.length).toBe(first.segments.length*7/6);
  expect(next.points.slice(0,first.points.length).every((p,i)=>p===first.points[i])).toBe(true);
  expect(next.segments.slice(0,first.segments.length).every((p,i)=>p===first.segments[i])).toBe(true);
  expect(next.points).toContainEqual({kind:"End",point:[3,725,3]});
  const start=performance.now();
  for(let i=0;i<1000;i++)expect(stagedCopySnaps(nextSession,occurrence)).toBe(next);
  console.log("native staged snap cache: 1000 repeated immutable reads ms",performance.now()-start,"points",next.points.length,"segments",next.segments.length);
  const undo=stagedCopySnaps(make(6),occurrence)!;
  expect(undo.points.every((p,i)=>p===first.points[i])).toBe(true);
  expect(undo.segments.every((p,i)=>p===first.segments[i])).toBe(true);
  expect(undo.points.some(p=>p.point[1]>=700)).toBe(false);
});

it("streams >200k potential native snap rows through one source index and only the actual translated viewport aperture",()=>{
  const curves=Array.from({length:1000},(_,i)=>({...curve,entityId:"line-"+i,placement:{...pose,origin:{x:i*4,y:0,z:0}}}));
  const source={view,selection:{targets:curves.map(c=>({kind:"entity" as const,id:c.entityId})),bodies:[],curves}};
  const targets=Array.from({length:40},(_,i)=>[0,(i+1)*100,0] as [number,number,number]);
  const session={...startInteractiveSession("Copy",{},curves.map(c=>c.entityId)),exactCopySnapSource:source,
    pickedPoints:[[0,0,0],...targets] as [number,number,number][]};
  const camera=new OrthographicCamera(-5,5,5,-5,.01,100);camera.position.set(100,4000,15);camera.updateMatrixWorld();
  const context={aids:{...DEFAULT_AIDS,osnap:true,osnapFilters:{...DEFAULT_AIDS.osnapFilters,point:false,vertex:false}},
    layout:"single" as const,options:undefined,panes:new Map([["top" as const,{camera,target:new Vector3()}]]),
    canvasWrapEl:{getBoundingClientRect:()=>({left:0,top:0,width:1000,height:1000})} as HTMLDivElement,candidates:[],segments:[],
    commandName:"Copy",pickedPoints:session.pickedPoints,copySession:session};
  const query=stagedCopySnapQuery(session)!;
  expect(query.points).toBeUndefined();expect(query.segments).toBeUndefined();
  expect(query).toBe(stagedCopySnapQuery(session));
  let visited=0;query.visitPoints!(camera,{left:0,top:0,width:1000,height:1000},504,503,10,()=>visited++);
  expect(visited).toBeLessThan(100);
  const end=queryViewportOsnap(504,503,"top",context);
  expect(end).toMatchObject({kind:"End",point:[100,4000,0]});
  expect(queryViewportOsnap(604,503,"top",context)).toMatchObject({kind:"Mid",point:[101,4000,0]});
  expect(queryViewportOsnap(550,503,"top",context)).toMatchObject({kind:"Near",point:[100.5,4000,0]});
  expect(queryViewportOsnap(504,503,"top",{...context,copySession:{...session,pickedPoints:session.pickedPoints.slice(0,-1)}})).toBeNull();
  const start=performance.now();
  for(let i=0;i<100;i++)expect(queryViewportOsnap(504,503,"top",context)?.point).toEqual([100,4000,0]);
  console.log("streaming 240k potential snap rows / 100 aperture picks ms",performance.now()-start,"point leaf visits",visited);
});
