import { expect,it } from "vitest";
import * as THREE from "three";
import { DEFAULT_AIDS } from "../app/constants";
import { findOsnapHit,type SnapSegment } from "./osnap";

function locate(camera:THREE.PerspectiveCamera|THREE.OrthographicCamera,seg:SnapSegment, expected:[number,number,number]) {
  camera.updateMatrixWorld();
  camera.updateProjectionMatrix();
  const p=new THREE.Vector3(...expected).project(camera);
  return findOsnapHit((p.x+1)*500,(1-p.y)*500,camera instanceof THREE.OrthographicCamera?"top":"perspective",{
    aids:{...DEFAULT_AIDS,osnap:true,osnapFilters:{end:false,near:true,point:false,mid:false,cen:false,int:false,perp:false,tan:false,quad:false,grid:false}},
    panes: new Map([[camera instanceof THREE.OrthographicCamera?"top":"perspective",{camera,target:new THREE.Vector3(...expected)}]]),
    canvasWrapEl:{getBoundingClientRect:()=>({left:0,top:0,width:1000,height:1000})} as HTMLDivElement,
    layout:"single",options:undefined,snapCandidates:[],snapSegments:[seg],
  });
}
function close(actual:number[]|undefined,expected:number[]) {
  expect(actual).toBeDefined();
  actual!.forEach((n,i)=>expect(n).toBeCloseTo(expected[i]!,9));
}
const segment=(a:SnapSegment["a"],b:SnapSegment["b"]):SnapSegment=>({a,b,closedCurve:false});
it("Near lands on the visible height and a perspective-correct fraction of a sloped edge",()=>{
  const c=new THREE.PerspectiveCamera(50,1,.1,100);
  c.position.set(8,-12,10);c.lookAt(1,0,4);
  const end:[number,number,number]=[1,0,4];
  close(locate(c,segment([-5,0,4],[5,0,4]),end)?.point,end);
  const sloped:[number,number,number]=[1,1,4];
  close(locate(c,segment([-3,-2,0],[5,4,8]),sloped)?.point,sloped);
});
it("orthographic and near-plane clipped segments use actual source coordinates",()=>{
  const ortho=new THREE.OrthographicCamera(-5,5,5,-5,.1,100);
  ortho.position.set(0,0,15);
  close(locate(ortho,segment([-1,-2,1],[3,2,9]),[1,0,5])?.point,[1,0,5]);
  const c=new THREE.PerspectiveCamera(55,1,1,100);
  c.position.set(0,0,0);
  const p:[number,number,number]=[.6,0,-3];
  close(locate(c,segment([1,0,1],[0,0,-9]),p)?.point,p);
  expect(locate(c,segment([.6,0,1],[.6,0,3]),p)).toBeNull();
});
