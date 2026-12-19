import {expect,it} from "vitest";
import {prepareExactCurveV2 as prepare} from "./exactCurveV2";

const v=(x:number,y:number,z:number)=>({x,y,z});
const frame={origin:v(4,5,6),x_axis:v(0,1,0),y_axis:v(-1,0,0),normal:v(0,0,1)};
const go=(name:string,raw:string,id="typed-1")=>prepare(name,raw,"cm",id,frame);
it("passes real model lengths and the active plane axes to native analytic commands",()=>{
  expect(go("Rectangle"," Origin = 10, 20, 30 Width=200mm Height=3m ")).toEqual({
    type:"rectangle",id:"typed-1",placement:{...frame,origin:v(.1,.2,.3)},width:.2,height:3,
  });
  expect(go("Circle","Radius=250")).toEqual({type:"circle",id:"typed-1",placement:frame,radius:2.5});
  expect(go("Arc","Radius=2m End=90 Center=1m,2m,3m Start=0")).toEqual({
    type:"arc",id:"typed-1",placement:{...frame,origin:v(1,2,3)},radius:2,angles:{min:0,max:Math.PI/2},
  });
});
it("serializes authored polyline points and rational controls without reshaping them",()=>{
  expect(go("Polyline","Points=0,0,0 | 100,0,0 | 100,100,0 Closed=true")).toEqual({
    type:"polyline",id:"typed-1",points:[v(0,0,0),v(1,0,0),v(1,1,0)],closed:true,
  });
  expect(go("NurbsCurve","Degree=2 Knots=0,0,0,1,1,1 Controls=0,0,0,1|100,100,0,0.5|200,0,0,1")).toEqual({
    type:"nurbs_curve",id:"typed-1",degree:2,knots:[0,0,0,1,1,1],controls:[[0,0,0,1],[1,1,0,.5],[2,0,0,1]],closed:false,
  });
});
it.each([
  ["Circle","Radius=1m radius=2m"],["Circle","Radius=NaN"],["Circle","Diameter=1m"],
  ["Arc","Radius=1m Start=270 End=90"],["Arc","Radius=1m Start=0 End=360"],
  ["Circle","Radius=1m Center=0,0"],["Rectangle","Width=2 Height=0"],
  ["Polyline","Points=0,0,0|0,0,0"],["Polyline","Points=0,0,0|1,1,1 Closed=maybe"],
  ["NurbsCurve","Degree=2 Knots=0,0,0,1,1,1 Controls=0,0,0,1|1,1,0,0|2,0,0,1"],
  ["NurbsCurve","Degree=2 Knots=0,1,0,1,1,1 Controls=0,0,0,1|1,1,0,1|2,0,0,1"],
  ["NurbsCurve","Degree=2 Knots=0,0,0,1 Controls=0,0,0,1|1,1,0,1|2,0,0,1"],
])("rejects malformed %s arguments (%s)",(name,raw)=>expect(go(name,raw)).toBeUndefined());
it("does not mint IDs and refuses an invalid placement",()=>{
  expect(go("Circle","Radius=1m","\u0000")).toBeUndefined();
  expect(prepare("Circle","Radius=1m","m","id",{...frame,normal:v(0,0,-1)})).toBeUndefined();
});
