import {it,expect} from "vitest";
import {createSubDPlaneCage,subdivideOnce,type SubDCage} from "../core/geometry/subd";
import {seamCurves} from "../core/geometry/subdSeams";
function resolve(c:SubDCage) { return subdivideOnce(subdivideOnce(c,new Map()),new Map()); }
it("pins a three-way crease independently of edge entry order",()=>{
  const c=createSubDPlaneCage(6,6,2,2);
  c.vertices[4][2]=2;
  c.creases=[[4,1],[4,3],[4,5]];
  const a=resolve(c);
  c.creases.reverse();
  expect(a.vertices).toEqual(resolve(c).vertices);
  expect(a.vertices[4]).toEqual(c.vertices[4]);
});
it("pins a crease terminating at a closed opening, without double-counting tagged naked edges",()=>{
  const c=createSubDPlaneCage(6,6,3,3);
  c.faces.splice(4,1);
  const original=resolve(c);
  expect(original.vertices[5]).not.toEqual(c.vertices[5]);
  c.creases=[[5,6],[6,10],[10,9],[9,5]];
  expect(resolve(c).vertices).toEqual(original.vertices);
  c.creases=[[5,1]];
  expect(resolve(c).vertices[5]).toEqual(c.vertices[5]);
  const junction=seamCurves(c,[[5,6]]);
  c.creases.push([5,6],[9,5]);
  expect(seamCurves(c,[[5,6]])).toEqual(junction);
});
it("retains the two-neighbour crease stencil and ordinary single interior dart",()=>{
  const c=createSubDPlaneCage(6,6,2,2);
  c.vertices[4][2]=2;
  c.creases=[[4,1],[4,3]];
  expect(subdivideOnce(c,new Map()).vertices[4][2]).toBe(1.5);
  c.creases=[[4,1]];
  const dart=subdivideOnce(c,new Map()).vertices[4];
  delete c.creases;
  expect(subdivideOnce(c,new Map()).vertices[4]).toEqual(dart);
});
