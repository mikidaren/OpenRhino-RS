import {expect,it} from "vitest";
import {OrthographicCamera, PerspectiveCamera, Raycaster, Vector2, Vector3} from "three";
import {pencilGuideInRange,inferSketchPencilAxis,pencilAxisGridPoint} from "./sketchPencilAxis";
import type {Pt} from "../core/geometry/math";

const size={width:940,height:690};
const base:Pt=[2,-1,0];
function cameraFor(p:Pt,ortho=false){
  const c=ortho ? new OrthographicCamera(-10,10,10,-10,.1,100) :
    new PerspectiveCamera(55,size.width/size.height,.1,100);
  c.position.set(...p);c.lookAt(...base);
  c.updateProjectionMatrix();c.updateMatrixWorld();
  return c;
}
function resolve(c:ReturnType<typeof cameraFor>,point:Pt,px=0,py=0){
  const {x,y}=new Vector3(...point).project(c);
  const cursor=new Vector2(x+2*px/size.width,y-2*py/size.height);
  const ray=new Raycaster();ray.setFromCamera(cursor,c);
  return inferSketchPencilAxis(base,cursor,ray.ray,c,size);
}

it("infers actual red, green and out-of-ground blue only along their screen projections",()=>{
  const c=cameraFor([12,-11,8]);
  for(const [axis,end] of ([[0,[7,-1,0]],[1,[2,4,0]],[2,[2,-1,5]],[2,[2,-1,-5]]] as [0|1|2,Pt][])){
    const result=resolve(c,end,1,1)!;
    expect(result.axis).toBe(axis);
    expect(result.point.every((v,i)=>i===axis || v===base[i])).toBe(true);
    expect(Math.abs(result.point[axis]-end[axis])).toBeLessThan(.08);
    expect(resolve(c,end)?.point[axis]).toBeCloseTo(end[axis],10);
  }
  expect(resolve(c,[8,6,0])).toBeNull();
  expect(resolve(c,base,1,1)).toBeNull();
});

it("does not draw blue when Top looks right down it, or guess among overlapping projected axes",()=>{
  const top=cameraFor([2,-1,12],true);
  expect(resolve(top,[7,-1,0])?.axis).toBe(0);
  expect(resolve(top,base)).toBeNull();
  const align=cameraFor([12,9,0],true);
  expect(resolve(align,[7,-1,0])).toBeNull(); // Red and green collapse to the same screen axis.
});

it("quantizes signed axis length only, keeping a non-grid anchor unchanged",()=>{
  const anchor:Pt=[2.15,-1.17,0.21];
  expect(pencilAxisGridPoint(anchor,2,[2.15,-1.17,.93],.5)).toEqual([2.15,-1.17,.71]);
  const negative=pencilAxisGridPoint(anchor,2,[2.15,-1.17,-.51],.5)!;
  expect(negative.slice(0,2)).toEqual(anchor.slice(0,2));
  expect(negative[2]-anchor[2]).toBeCloseTo(-.5,14);
  expect(pencilAxisGridPoint(anchor,2,[2.15,-1.17,.25],.5)).toEqual(anchor);
  expect(pencilAxisGridPoint(anchor,2,[2.15,-1.17,6],0)).toEqual([2.15,-1.17,6]);
});

it.each([true,false])("bounds pencil polar tracking in CSS pixels (orthographic %s)",ortho=>{
  const c=cameraFor([2,-1,40],ortho);
  for(const zoom of [.5,4]){
    c.zoom=zoom;c.updateProjectionMatrix();
    const p=new Vector3(...base).project(c);
    expect(pencilGuideInRange(base,new Vector2(p.x+10/size.width,p.y),c,size)).toBe(true);
    expect(pencilGuideInRange(base,new Vector2(p.x+18/size.width,p.y-18/size.height),c,size)).toBe(false);
  }
});
