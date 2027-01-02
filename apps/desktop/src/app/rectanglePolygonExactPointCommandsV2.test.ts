import { expect, it, vi } from "vitest";
import { PerspectiveCamera, Vector2, Vector3 } from "three";
import type { InteractiveSessionState } from "../types/blueprint";
import { computeInteractivePoint } from "../viewport/osnap";
import { DEFAULT_AIDS } from "./constants";
import { rectanglePolygonExactPointCommandsV2 as commands } from "./rectanglePolygonExactPointCommandsV2";
import { cplaneFromPoints, cplanePointToWorld, cplaneZAxis, WORLD_FRONT_CPLANE, WORLD_TOP_CPLANE, type CPlanePt } from "../viewport/cplane";
import { startExactPointCommandV2, type ExactPointDefinitionV2 } from "./exactPointCommandV2";

const ctx={id:"curve-proof",plane:WORLD_TOP_CPLANE,units:"m" as const};
const phase=(result: ReturnType<ExactPointDefinitionV2["start"]> | ReturnType<NonNullable<ReturnType<ExactPointDefinitionV2["start"]>>["step"]>)=>{
  if(!result||!("step" in result))throw Error(JSON.stringify(result));
  return result;
};
const pick=(d:ReturnType<typeof phase>,point:[number,number,number])=>d.step({kind:"point",point});
const text=(d:ReturnType<typeof phase>,text:string)=>d.step({kind:"text",text});
const file=(result: ReturnType<ReturnType<typeof phase>["step"]>)=>{
  if(!("command" in result))throw Error(JSON.stringify(result));
  return result.command;
};
const points=(...p:number[][])=>p.map(([x,y,z])=>({x,y,z}));
it("uses opposite corners, shows the same closed preview and projects Shift to a square", ()=>{
  const first=phase(commands.Rectangle.start("",ctx)),draft=phase(pick(first,[3,4,0]));
  const corner=draft.constrainPoint!([7,6,0],true);
  expect(corner).toEqual([7,8,0]);
  const expected=points([3,4,0],[7,4,0],[7,8,0],[3,8,0]);
  expect(draft.preview!(corner)?.curves[0]?.points).toEqual(expected);
  expect(file(pick(draft,corner))).toEqual({type:"polyline",id:"curve-proof",closed:true,points:expected});
});
it("uses Center and signs on a non-XY CPlane", ()=>{
  const first=phase(commands.Rectangle.start("_Center",{...ctx,plane:WORLD_FRONT_CPLANE}));
  const draft=phase(pick(first,[4,12,5]));
  expect(file(pick(draft,[2,12,8])).points).toEqual(points([2,12,2],[6,12,2],[6,12,8],[2,12,8]));
});
it("requires the third point and derives width perpendicular to the first edge", ()=>{
  const first=phase(commands.Rectangle.start("_3Point",ctx));
  const second=phase(pick(first,[2,2,0])), third=phase(pick(second,[4,4,0]));
  expect(second.preview!([4,4,0])?.guideLines).toHaveLength(1);
  expect(pick(third,[5,5,0])).toHaveProperty("error");
  const result = file(pick(third,[2,6,0]));
  expect(result.points).toEqual(points([2,2,0],[4,4,0],[2,6,0],[0,4,0]));
});
it("honors document units and two numeric dimensions after picking the anchor", ()=>{
  const first=phase(commands.Rectangle.start("",{...ctx,units:"mm"}));
  const draft=phase(pick(first,[2,4,0]));
  expect(file(text(draft,"Width=1000 Height=2m")).points).toEqual(points([2,4,0],[3,4,0],[3,6,0],[2,6,0]));
  expect(text(draft,"Width=0 Height=2m")).toHaveProperty("error");
});
it("takes two typed lengths with spaced units without turning comma coordinates into dimensions",()=>{
  const front={...ctx,plane:WORLD_FRONT_CPLANE,units:"mm" as const};
  const draft=phase(pick(phase(commands.Rectangle.start("",front)),[2,5,3]));
  const cursor:CPlanePt=[1,5,5],expected=points([2,5,3],[1,5,3],[1,5,5],[2,5,5]);
  expect(draft.preview!(cursor)?.curves[0]?.points).toEqual(expected);
  expect(file(draft.step({kind:"text",text:"1 m 2000 mm",cursor}))).toEqual({
    type:"polyline",id:ctx.id,closed:true,points:expected,
  });
  expect(file(text(draft,"1 m, 2 m")).points).toEqual(points([2,5,3],[1,5,3],[1,5,2],[2,5,2]));
});
it("prompts for Polygon sides before center, and authors the picked-phase radius", ()=>{
  const sides=phase(commands.Polygon.start("",ctx));
  expect(pick(sides,[0,0,0])).toHaveProperty("error");
  expect(text(sides,"4.5")).toHaveProperty("error");
  const center=phase(text(sides,"4")), vertex=phase(pick(center,[1,2,0]));
  const result=file(text(vertex,"Radius=2m"));
  const corners=result.points as {x:number;y:number;z:number}[];
  expect(corners).toHaveLength(4);
  expect(corners[0]).toEqual({x:3,y:2,z:0});
  corners.forEach(v=>expect(Math.hypot(v.x-1,v.y-2)).toBeCloseTo(2));
  expect(vertex.preview!([1,4,0])?.curves[0]?.points[0]).toEqual({x:1,y:4,z:0});
  expect(file(vertex.step({kind:"text",text:"Radius=3m",cursor:[1,4,0]})).points).toMatchObject([
    {x:1,y:5,z:0},{x:-2,y:expect.closeTo(2),z:0},{x:expect.closeTo(1),y:-1,z:0},{x:4,y:expect.closeTo(2),z:0},
  ]);
  const preselected=phase(commands.Polygon.start("_NumSides=4",ctx));
  expect(preselected.prompt).toContain("Center");
  expect(file(pick(phase(pick(preselected,[0,0,0])),[2,0,0])).points).toHaveLength(4);
});
it("does not make unsupported commands or concatenate macros", ()=>{
  expect(commands.Rectangle.start("_Center; Delete",ctx)).toBeUndefined();
  expect(commands.Polygon.start("_NumSides=4 _Edge; Delete",ctx)).toBeUndefined();
  expect(commands.Rectangle.start("Width=3 Height=4",ctx)).toBeUndefined();
});

it("uses local CPlane and relative coordinates for corners rather than treating all triples as world coordinates",()=>{
  const front={...ctx,plane:WORLD_FRONT_CPLANE};
  const first=phase(text(phase(commands.Rectangle.start("",front)),"1,2"));
  expect(first.points).toEqual([[1,0,2]]);
  expect(file(text(first,"r3,4")).points).toEqual(points([1,0,2],[4,0,2],[4,0,6],[1,0,6]));
  const poly=phase(commands.Polygon.start("_NumSides=4",front));
  const center=phase(text(poly,"w1,3,5"));
  expect(center.points).toEqual([[1,3,5]]);
  expect(file(text(center,"r2,0")).points).toMatchObject([{x:3,y:3,z:5},expect.anything(),expect.anything(),expect.anything()]);
});


it("keeps the aimed quadrant for numeric corners while signed dimensions explicitly choose axes",()=>{
  const anchor=phase(pick(phase(commands.Rectangle.start("",ctx)),[4,5,6]));
  const cursor:[number,number,number]=[1,2,6], expected=points([4,5,6],[1,5,6],[1,2,6],[4,2,6]);
  expect(anchor.preview!(cursor)?.curves[0]?.points).toEqual(expected);
  expect(file(anchor.step({kind:"text",text:"3 3",cursor})).points).toEqual(expected);
  expect(file(anchor.step({kind:"text",text:"Width=+3 Height=-2",cursor})).points)
    .toEqual(points([4,5,6],[7,5,6],[7,3,6],[4,3,6]));
  const width=phase(text(anchor,"4")), undone=phase(text(width,"_Undo"));
  expect(undone.points).toEqual([[4,5,6]]);
  expect(undone.preview!(cursor)?.curves[0]?.points).toEqual(expected);
  expect(phase(text(undone,"U")).points).toEqual([]);
});

it("uses the actual 3D perpendicular from the preview for an unsigned height",()=>{
  const anchor=phase(pick(phase(commands.Rectangle.start("_3Point",ctx)),[2,3,5]));
  const draft=phase(pick(anchor,[2,3,7])),cursor:[number,number,number]=[2,0,11];
  const expected=points([2,3,5],[2,3,7],[2,0,7],[2,0,5]);
  expect(draft.preview!(cursor)?.curves[0]?.points).toEqual(expected);
  expect(file(draft.step({kind:"text",text:"3",cursor})).points).toEqual(expected);
  expect(file(draft.step({kind:"text",text:"Height=+3",cursor})).points)
    .toEqual(points([2,3,5],[2,3,7],[2,6,7],[2,6,5]));
  expect(phase(text(draft,"U")).points).toEqual([[2,3,5]]);
});

it("Circumscribed treats the picked/typed radius as the midpoint of an actual edge in the CPlane",()=>{
  const front={...ctx,plane:WORLD_FRONT_CPLANE},midpoint:CPlanePt=[1,8,5];
  const first=phase(commands.Polygon.start("_NumSides=4 _Circumscribed",front));
  const draft=phase(pick(first,[1,8,2]));
  expect(draft.prompt).toContain("midpoint");
  const expected=points([4,8,5],[-2,8,5],[-2,8,-1],[4,8,-1]);
  const command=file(draft.step({kind:"text",text:"Apothem=3m",cursor:midpoint}));
  expect(command).toMatchObject({type:"polyline",closed:true});
  const approximate=expected.map(({x,y,z})=>({x:expect.closeTo(x),y,z:expect.closeTo(z)}));
  expect(command.points).toEqual(approximate);
  expect(draft.preview!(midpoint)?.curves[0]?.points).toEqual(command.points);
});
it.each(["_Inscribed","_Mode = Inscribed"])("switches with %s without dropping the center or numbered sides",input=>{
  const front={...ctx,plane:WORLD_FRONT_CPLANE},center:CPlanePt=[1,8,2],corner:CPlanePt=[1,8,5];
  const draft=phase(pick(phase(commands.Polygon.start("_NumSides=4 _Circumscribed",front)),center));
  const inscribed=phase(text(draft,input));
  expect(inscribed.points).toEqual([center]);
  expect(inscribed.options?.NumSides).toBe("4");
  const result=file(inscribed.step({kind:"text",text:"Radius=3 m",cursor:corner}));
  expect(result).toMatchObject({type:"polyline",id:ctx.id,closed:true});
  expect(result.points).toEqual(inscribed.preview!(corner)?.curves[0]?.points);
  expect(result.points).toMatchObject(points([1,8,5],[-2,8,2],[1,8,-1],[4,8,2]).map(
    ({x,y,z})=>({x:expect.closeTo(x),y,z:expect.closeTo(z)})));
});
it("accepts the named Polygon mode inline with the side count",()=>{
  const first=phase(commands.Polygon.start("_Mode = _Circumscribed _NumSides=5",ctx));
  const draft=phase(pick(first,[0,0,0]));
  expect(draft.prompt).toContain("apothem");
  expect(file(text(draft,"Apothem=2")).points).toHaveLength(5);
});

it("Edge authors the exact first side, directs typed length along cursor, and flips the preview",()=>{
  const first=phase(commands.Polygon.start("_Edge _NumSides=4",ctx));
  const draft=phase(pick(first,[2,3,5]));
  const flipped=phase(text(draft,"_Flip"));
  expect(pick(flipped,[2,3,5])).toHaveProperty("error");
  const cursor:CPlanePt=[4,3,5];
  const command=file(flipped.step({kind:"text",text:"Length=2",cursor}));
  expect(command).toMatchObject({type:"polyline",closed:true});
  expect(command.points).toEqual(points([2,3,5],[4,3,5],[4,1,5],[2,1,5]).map(
    ({x,y,z})=>({x:expect.closeTo(x),y:expect.closeTo(y),z})));
  expect(flipped.preview!(cursor)?.curves[0]?.points).toEqual(command.points);
  expect(draft.preview!(cursor)?.curves[0]?.points[2]?.y).toBeCloseTo(5);
});

it("picks Vertical rectangle height via the viewport along a tilted normal and publishes the same native outline",async()=>{
  const plane=cplaneFromPoints([2,3,5],[5,4,5],[2,5,7])!;
  const a=cplanePointToWorld(plane,1,2), b=cplanePointToWorld(plane,4,6);
  const up=cplaneZAxis(plane);
  const camera=new PerspectiveCamera(45,1,.1,100);
  camera.position.set(14,-10,18);camera.lookAt(...a);camera.updateProjectionMatrix();camera.updateMatrixWorld();
  let session:InteractiveSessionState|null=null;
  const execute=vi.fn().mockResolvedValue({kind:"published"});
  const owner={controller:{execute}},lease={documentId:"native",revision:1};
  startExactPointCommandV2(commands.Rectangle,{name:"Rectangle",raw:"_Vertical",context:{...ctx,plane},operation:{
    current:()=>lease,active:()=>owner,
  } as never,eligible:()=>true,current:()=>true,session:()=>session,setSession:s=>{session=s;},log:vi.fn()});
  const current=()=>session!;const capture=()=>current().exactCurveConstruction!;
  capture().point(a);capture().point(b);
  expect(current().pickConstraint).toMatchObject({kind:"surface-distance",axis:up});
  const target=new Vector3(...b).addScaledVector(new Vector3(...up),-4);
  const screen=target.clone().project(camera);
  const hit=computeInteractivePoint(0,0,"perspective",false,{
    session:current(),panes:new Map([["perspective",{camera,target:new Vector3(...a)}]]),layout:"single",cplane:plane,
    aids:{...DEFAULT_AIDS,gridSnap:false,osnap:false},options:undefined,canvasWrapEl:null,
    ndcForClient:()=>new Vector2(screen.x,screen.y),findOsnapHit:()=>null,
  })!;
  expect(new Vector3(...hit.point).distanceTo(target)).toBeLessThan(1e-9);
  const display=capture().preview(hit.point)?.curves[0];
  capture().point(hit.point);
  await Promise.resolve();
  expect(execute).toHaveBeenCalledTimes(1);
  expect(execute).toHaveBeenCalledWith(lease,{type:"polyline",id:ctx.id,closed:true,points:display?.points});
  expect(current()).toBeNull();
});

it("lets an end-on view type a Vertical height and retains Vertical when undoing its picks",()=>{
  const first=phase(commands.Rectangle.start("_Vertical",{...ctx,plane:WORLD_FRONT_CPLANE}));
  const second=phase(pick(first,[1,5,1])),third=phase(pick(second,[4,5,5]));
  const cursor:CPlanePt=[4,8,5];
  expect(file(third.step({kind:"text",text:"2",cursor})).points).toEqual(points([1,5,1],[4,5,5],[4,7,5],[1,7,1]));
  expect(file(third.step({kind:"text",text:"+2",cursor})).points).toEqual(points([1,5,1],[4,5,5],[4,3,5],[1,3,1]));
  expect(file(text(third,"Height=-2")).points).toEqual(points([1,5,1],[4,5,5],[4,7,5],[1,7,1]));
  const undone=phase(text(third,"Undo"));
  expect(undone.points).toEqual([[1,5,1]]);
  expect(phase(text(undone,"U")).options?.Vertical).toBe("Yes");
});

it("emits a valid closed degree-2 rational NURBS curve for Rectangle _Rounded with clamping and default Enter radius",()=>{
  const d0=phase(commands.Rectangle.start("_Rounded",ctx));
  expect(d0.options?.Rounded).toBe("Yes");
  const d1=phase(pick(d0,[0,0,0]));
  expect(d1.preview!([10,6,0])?.curves[0]).toMatchObject({kind:"Rectangle",closed:true});
  const d2=phase(pick(d1,[10,6,0]));
  expect(d2.canFinish).toBe(true);
  expect(d2.preview!([1,0,0])?.curves[0]).toMatchObject({kind:"Rectangle",closed:true});

  // Default on Enter = min(w,h) * 0.15 = 0.9
  const def=file(d2.step({kind:"finish"})) as {type:string;degree:number;knots:number[];controls:[number,number,number,number][]};
  expect(def).toMatchObject({
    type:"nurbs_curve",id:ctx.id,degree:2,closed:true,
    knots:[0,0,0,1,1,2,2,3,3,4,4,5,5,6,6,7,7,8,8,8],
  });
  if(def.type!=="nurbs_curve")throw Error("Expected nurbs_curve");
  expect(def.controls).toHaveLength(17);
  expect(def.knots).toHaveLength(def.controls.length+def.degree+1);
  // Arc corners have weight SQRT1_2, tangent joins have weight 1
  expect(def.controls[0]![3]).toBe(1);
  expect(def.controls[3]![3]).toBeCloseTo(Math.SQRT1_2,12);
  expect(def.controls[7]![3]).toBeCloseTo(Math.SQRT1_2,12);
  expect(def.controls[11]![3]).toBeCloseTo(Math.SQRT1_2,12);
  expect(def.controls[15]![3]).toBeCloseTo(Math.SQRT1_2,12);
  expect(def.controls[0]).toEqual(def.controls[16]);
  // Check bottom-left tangent X coordinate = 0.9
  expect(def.controls[0]![0]).toBeCloseTo(0.9,9);

  // Oversized radius clamps smoothly to min(w,h) * 0.499 = 2.994 without error
  const clamped=file(text(d2,"100m")) as {type:string;controls:[number,number,number,number][]};
  if(clamped.type!=="nurbs_curve")throw Error("Expected nurbs_curve");
  expect(clamped.controls[0]![0]).toBeCloseTo(6*0.499,9);
  expect(text(d2,"0")).toHaveProperty("error");

  // Picking corner point clamps smoothly too
  const picked=file(pick(d2,[5,3,0])) as {type:string;controls:[number,number,number,number][]};
  if(picked.type!=="nurbs_curve")throw Error("Expected nurbs_curve");
  expect(picked.controls[0]![0]).toBeCloseTo(6*0.499,9);
});

it("emits a closed 2*N vertex polyline for Polygon _Star with default inner radius on Enter and NumSides option",()=>{
  const d0=phase(commands.Polygon.start("_Star",ctx));
  expect(d0.options?.Star).toBe("Yes");
  expect(d0.options?.NumSides).toBe("5");
  const d1=phase(pick(d0,[0,0,0]));
  expect(d1.preview!([10,0,0])?.curves[0]?.points).toHaveLength(10);
  const d2=phase(pick(d1,[10,0,0]));
  expect(d2.canFinish).toBe(true);
  // Enter uses default 0.5 * outerRadius = 5
  const def=file(d2.step({kind:"finish"})) as {type:string;points:{x:number;y:number;z:number}[]};
  expect(def).toMatchObject({type:"polyline",id:ctx.id,closed:true});
  if(def.type!=="polyline")throw Error("Expected polyline");
  expect(def.points).toHaveLength(10);
  def.points.forEach((pt,i)=>{
    const r=Math.hypot(pt.x,pt.y);
    expect(r).toBeCloseTo(i%2===0?10:5,9);
  });
  // Explicit inner radius via text
  const custom=file(text(d2,"3m")) as {type:string;points:{x:number;y:number;z:number}[]};
  if(custom.type!=="polyline")throw Error("Expected polyline");
  expect(Math.hypot(custom.points[1]!.x,custom.points[1]!.y)).toBeCloseTo(3,9);
  // Custom NumSides=6
  const s6=phase(commands.Polygon.start("_Star _NumSides=6",ctx));
  const res6=file(pick(phase(pick(phase(pick(s6,[0,0,0])),[8,0,0])),[4,0,0])) as {type:string;points:{x:number;y:number;z:number}[]};
  if(res6.type!=="polyline")throw Error("Expected polyline");
  expect(res6.points).toHaveLength(12);
  expect(Math.hypot(res6.points[0]!.x,res6.points[0]!.y)).toBeCloseTo(8,9);
  expect(Math.hypot(res6.points[1]!.x,res6.points[1]!.y)).toBeCloseTo(4,9);
});

it.each(["NumSides=7","7s"])("retains the picked star axis and radius while editing %s",input=>{
  const center:CPlanePt=[0,0,0],outer:CPlanePt=[6,0,0],inner:CPlanePt=[0,3,0];
  const star=phase(commands.Polygon.start("_Star",ctx));
  const draft=phase(pick(phase(pick(star,center)),outer));
  const edited=phase(text(draft,input));
  expect(edited.points).toEqual([center,outer]);
  expect(edited.canFinish).toBe(true);
  const corners=edited.preview!(inner)!.curves[0]!.points;
  expect(corners).toHaveLength(14);
  expect(corners[0]).toEqual({x:6,y:0,z:0});
  expect(file(pick(edited,inner)).points).toEqual(corners);
  expect(file(edited.step({kind:"finish"})).points).toEqual(corners);
  const reverted=phase(text(edited,"Undo"));
  expect(reverted.points).toEqual([center]);
  expect(reverted.options?.NumSides).toBe("7");
});

it("accepts SketchUp Ns sides shorthand on exact Polygon and unit W,D pairs on exact Rectangle",()=>{
  const p0=phase(commands.Polygon.start("8s",ctx));
  expect(p0.options?.NumSides).toBe("8");
  const p1=phase(pick(p0,[0,0,0]));
  const p24=phase(text(p1,"24s"));
  expect(p24.options?.NumSides).toBe("24");
  const poly=file(text(p24,"500mm")) as {type:string;points:{x:number;y:number;z:number}[]};
  expect(poly.points).toHaveLength(24);
  expect(Math.hypot(poly.points[0]!.x,poly.points[0]!.y)).toBeCloseTo(0.5,9);
  expect(text(p0,"2s")).toHaveProperty("error");

  const r0=phase(commands.Rectangle.start("",ctx));
  const r1=phase(pick(r0,[0,0,0]));
  const rectMm=file(text(r1,"3000mm, 2000mm")) as {type:string;points:{x:number;y:number;z:number}[]};
  const xs=rectMm.points.map(p=>p.x),ys=rectMm.points.map(p=>p.y);
  expect(Math.max(...xs)-Math.min(...xs)).toBeCloseTo(3,9);
  expect(Math.max(...ys)-Math.min(...ys)).toBeCloseTo(2,9);

  const rectM=file(text(r1,"4m, 3m")) as {type:string;points:{x:number;y:number;z:number}[]};
  const xsM=rectM.points.map(p=>p.x),ysM=rectM.points.map(p=>p.y);
  expect(Math.max(...xsM)-Math.min(...xsM)).toBeCloseTo(4,9);
  expect(Math.max(...ysM)-Math.min(...ysM)).toBeCloseTo(3,9);
});
