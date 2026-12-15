import { expect, it } from "vitest";
import type { CurveData, Vec3 } from "../../types/blueprint";
import { planPencilClosure } from "./pencilStroke";

const point=(x:number,y:number,z=0):Vec3=>({x,y,z});
const A=point(0,0),B=point(4,0),C=point(1,3);
const line=(id:string,from:Vec3,to:Vec3):CurveData=>({id,kind:"Line",closed:false,points:[from,to],layer:"Default"});
const a=line("a",A,B), b=line("b",B,C), close=line("c",C,A);
it("uses only this stroke's exact immutable owners even when another edge touches the stroke",()=>{
  const neighbor=line("neighbor",A,point(-3,-2));
  const plan=planPencilClosure([a,b],close,[a,b,neighbor])!;
  expect(plan.face?.positions).toEqual([[0,0,0],[4,0,0],[1,3,0]]);
  expect(plan.consumed).toEqual(new Set([a,b]));
  expect(plan.consumed.has(neighbor)).toBe(false);
});
it("refuses stale ownership, partial closure, and nonplanar regions",()=>{
  expect(planPencilClosure([a,b],close,[{...a},b])?.face).toBeNull();
  expect(planPencilClosure([a,b],line("c",C,point(0.0001,0)),[a,b])).toBeUndefined();
  const d=point(0,3,1), cd=line("cd",C,d);
  expect(planPencilClosure([a,b,cd],line("da",d,A),[a,b,cd])?.face).toBeNull();
});
